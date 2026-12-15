// Structural checks only. Never persist source lines or string constants.
use super::{Coverage, Finding, Report, read_limited};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectInfo {
    pub package: String,
    pub version: String,
    pub min_sdk: String,
    pub target_sdk: String,
    pub classes: u64,
    pub methods: u64,
    pub source_files: u64,
}

impl ProjectInfo {
    pub fn summary(&self) -> String {
        let mut summary = format!(
            "{} Smali files · {} classes · {} methods",
            self.source_files, self.classes, self.methods
        );
        if !self.package.is_empty() {
            summary.push_str(&format!(
                "\n{}  {}  ·  min SDK {}  ·  target SDK {}",
                self.package, self.version, self.min_sdk, self.target_sdk
            ));
        }
        summary
    }
}

fn issue(path: &str, line: u64, description: &str) -> Finding {
    Finding {
        path: path.into(),
        line,
        category: "structure".into(),
        description: description.into(),
        severity: "warning".into(),
        evidence: None,
    }
}

fn manifest(project: &Path, info: &mut ProjectInfo, report: &mut Report) {
    const FILE: &str = "AndroidManifest.xml";
    const NS: &str = "http://schemas.android.com/apk/res/android";
    let path = project.join(FILE);
    if !path.exists() {
        report
            .findings
            .push(issue(FILE, 0, "No decoded manifest found"));
        return;
    }
    let Ok(source) = read_limited(&path, 8 * 1024 * 1024) else {
        report.coverage.unreadable += 1;
        report.findings.push(issue(FILE, 0, "Manifest unreadable"));
        return;
    };
    let Ok(doc) = roxmltree::Document::parse(&source) else {
        report.coverage.unreadable += 1;
        report
            .findings
            .push(issue(FILE, 0, "Expected a decoded XML manifest"));
        return;
    };
    report.coverage.scanned += 1;
    let root = doc.root_element();
    info.package = root.attribute("package").unwrap_or_default().into();
    info.version = root
        .attribute((NS, "versionName"))
        .unwrap_or_default()
        .into();
    let sdk = root.children().find(|n| n.has_tag_name("uses-sdk"));
    let attr = |name| {
        sdk.and_then(|node| node.attribute((NS, name)))
            .unwrap_or("—")
            .to_owned()
    };
    info.min_sdk = attr("minSdkVersion");
    info.target_sdk = attr("targetSdkVersion");
    if !root.has_tag_name("manifest") || info.package.is_empty() {
        report
            .findings
            .push(issue(FILE, 1, "Missing manifest root or package name"))
    }
}

fn structure(src: &str, path: &str, info: &mut ProjectInfo) -> Option<Finding> {
    let mut classes = 0;
    let mut start = None;
    let mut problem = None;
    let mut annotation = false;
    for (i, line) in src.lines().enumerate() {
        let line = line.trim_start();
        let n = i as u64 + 1;
        if line.starts_with(".annotation ") {
            annotation = true
        }
        if line.starts_with(".end annotation") {
            annotation = false
        }
        if annotation {
            continue;
        }
        if line.starts_with(".class ") {
            classes += 1
        }
        if line.starts_with(".method ") {
            info.methods += 1;
            if start.replace(n).is_some() {
                problem.get_or_insert_with(|| issue(path, n, "Nested method declaration"));
            }
        } else if line.starts_with(".end method") && start.take().is_none() {
            problem.get_or_insert_with(|| issue(path, n, "Unexpected method terminator"));
        }
    }
    info.classes += classes;
    if let Some(n) = start {
        problem.get_or_insert_with(|| issue(path, n, "Unclosed method declaration"));
    }
    if classes != 1 {
        problem.get_or_insert_with(|| issue(path, 1, "Expected one class declaration"));
    }
    problem
}

impl Report {
    pub fn project(
        project: &Path,
        exclude: bool,
        mut cancelled: impl FnMut() -> bool,
    ) -> io::Result<Self> {
        if !project.is_absolute() || !project.is_dir() {
            return Err(io::Error::other("Choose a decoded project folder."));
        }
        #[derive(Deserialize)]
        struct Exclusions {
            library_paths: Vec<String>,
        }
        let paths = if exclude {
            serde_json::from_str::<Exclusions>(include_str!(
                "../../../../smali_analysis_rules.json"
            ))?
            .library_paths
        } else {
            vec![]
        };
        let normalized: Vec<_> = paths
            .iter()
            .map(|s| s.replace('\\', "/").to_ascii_lowercase())
            .collect();
        let mut report = Self {
            project: project
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            status: "Project structure".into(),
            coverage: Coverage::default(),
            excluded_library_paths: paths,
            findings: vec![],
            details: None,
        };
        let mut dirs = vec![];
        for item in fs::read_dir(project)? {
            let entry = item?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.file_type()?.is_dir()
                && (name == "smali"
                    || name
                        .strip_prefix("smali_classes")
                        .is_some_and(|n| n.parse::<u32>().is_ok()))
            {
                dirs.push(entry.path())
            }
        }
        let native_files = project.join("files");
        let files = if project.join(pulse_platform::project::MARKER).is_file() {
            if !native_files.symlink_metadata()?.is_dir() {
                return Err(io::Error::other("Invalid native project files"));
            }
            native_files.as_path()
        } else {
            project
        };
        if dirs.is_empty()
            && !files.join("AndroidManifest.xml").is_file()
            && !project.join("apktool.yml").is_file()
        {
            return Err(io::Error::other(
                "No manifest, Apktool project or Smali folders found.",
            ));
        }
        let mut info = ProjectInfo::default();
        manifest(files, &mut info, &mut report);
        while let Some(dir) = dirs.pop() {
            if cancelled() {
                return Err(io::Error::other("Cancelled"));
            }
            let Ok(entries) = fs::read_dir(dir) else {
                report.coverage.inaccessible_directories += 1;
                continue;
            };
            for item in entries {
                if cancelled() {
                    return Err(io::Error::other("Cancelled"));
                }
                let Ok(entry) = item else {
                    report.coverage.unreadable += 1;
                    continue;
                };
                let Ok(kind) = entry.file_type() else {
                    report.coverage.unreadable += 1;
                    continue;
                };
                let path = entry.path();
                if kind.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if !kind.is_file() || !path.extension().is_some_and(|ext| ext == "smali") {
                    continue;
                }
                let relative = path
                    .strip_prefix(project)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let lower = relative.to_ascii_lowercase();
                if normalized.iter().any(|p| lower.contains(p)) {
                    report.coverage.excluded += 1;
                    continue;
                }
                let Ok(source) = read_limited(&path, 16 * 1024 * 1024) else {
                    report.coverage.unreadable += 1;
                    continue;
                };
                info.source_files += 1;
                report.coverage.scanned += 1;
                if let Some(finding) = structure(&source, &relative, &mut info) {
                    report.findings.push(finding)
                }
            }
        }
        if report.coverage.unreadable + report.coverage.inaccessible_directories > 0 {
            report.status = "Partial project structure".into()
        }
        report.details = Some(info);
        report.sort();
        Ok(report)
    }
}
