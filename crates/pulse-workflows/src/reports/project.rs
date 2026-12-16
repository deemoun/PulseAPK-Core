use super::scanner::{Scanner, Signal};
use super::{Coverage, Finding, Report, read_limited};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{fs, io, path::Path};

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DexInfo {
    pub classes: u64,
    pub methods: u64,
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectInfo {
    #[serde(skip)]
    pub apk_digest: Option<String>,
    pub dex: BTreeMap<String, DexInfo>,
    pub signals: Vec<Signal>,
    pub permissions: Vec<String>,
    pub raw_dex: u64,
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
        for (name, d) in &self.dex {
            summary.push_str(&format!(
                "\n{name} · {} classes · {} methods",
                d.classes, d.methods
            ));
        }
        if self.raw_dex > 0 {
            summary.push_str(&format!("\n{} undecoded DEX files", self.raw_dex));
        }
        for s in &self.signals {
            summary.push_str(&format!(
                "\n{} · {} · {} patterns · {} files · {} matching lines",
                s.category, s.priority, s.patterns, s.files, s.lines
            ));
        }
        for permission in &self.permissions {
            summary.push_str(&format!("\n{permission}"));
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
    info.permissions = root
        .children()
        .filter(|n| n.has_tag_name("uses-permission") || n.has_tag_name("uses-permission-sdk-23"))
        .filter_map(|n| n.attribute((NS, "name")))
        .map(str::to_owned)
        .collect();
    info.permissions.sort();
    info.permissions.dedup();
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
        cancelled: impl FnMut() -> bool,
    ) -> io::Result<Self> {
        Self::review(project, exclude, None, cancelled)
    }

    pub fn scan(
        project: &Path,
        exclude: bool,
        cancelled: impl FnMut() -> bool,
    ) -> io::Result<Self> {
        Self::review(project, exclude, Some(Scanner::bundled()?), cancelled)
    }

    fn review(
        project: &Path,
        exclude: bool,
        scanner: Option<&Scanner>,
        mut cancelled: impl FnMut() -> bool,
    ) -> io::Result<Self> {
        if !project.is_absolute() || !project.is_dir() {
            return Err(io::Error::other("Choose a decoded project folder."));
        }
        let (paths, normalized) = libraries(exclude)?;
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
        let mut info = ProjectInfo::default();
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
            } else if entry.file_type()?.is_file()
                && name
                    .strip_prefix("classes")
                    .and_then(|n| n.strip_suffix(".dex"))
                    .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
            {
                info.raw_dex += 1;
            }
        }
        let native_files = project.join("files");
        let files = if pulse_platform::project::legacy(project) {
            if !native_files.symlink_metadata()?.is_dir() {
                return Err(io::Error::other("Invalid PulseAPK project files"));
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
        if let Some(scanner) = scanner {
            info.signals = scanner.counters();
        }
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
                let Ok(source) = read_limited(&path, 16 * 1024 * 1024) else {
                    report.coverage.unreadable += 1;
                    continue;
                };
                if library(&relative, &source, &normalized) {
                    report.coverage.excluded += 1;
                    continue;
                }
                let suffix = relative
                    .split('/')
                    .next()
                    .unwrap_or_default()
                    .strip_prefix("smali_classes")
                    .unwrap_or("");
                let dex_name = format!("classes{suffix}.dex");
                if let Some(scanner) = scanner {
                    scanner.file(
                        &source,
                        &dex_name,
                        &relative,
                        &mut info.signals,
                        &mut cancelled,
                    )?;
                }
                let before = (info.classes, info.methods);
                info.source_files += 1;
                report.coverage.scanned += 1;
                if let Some(finding) = structure(&source, &relative, &mut info) {
                    report.findings.push(finding)
                }
                let dex = info.dex.entry(dex_name).or_default();
                dex.classes += info.classes - before.0;
                dex.methods += info.methods - before.1;
            }
        }
        if report.coverage.unreadable + report.coverage.inaccessible_directories > 0 {
            report.status = "Partial project structure".into()
        }
        if scanner.is_some() {
            if files
                .join("res")
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir())
                && files.join("res/values").is_dir()
            {
                match Self::resources(files, &mut cancelled) {
                    Ok(resources) => {
                        report.coverage.scanned += resources.coverage.scanned;
                        report.coverage.unreadable += resources.coverage.unreadable;
                        report.coverage.inaccessible_directories +=
                            resources.coverage.inaccessible_directories;
                        report.findings.extend(resources.findings);
                    }
                    Err(e) if e.to_string() == "Cancelled" => return Err(e),
                    Err(_) => report.coverage.inaccessible_directories += 1,
                }
            }
            if cancelled() {
                return Err(io::Error::other("Cancelled"));
            }
            report.status = if info.raw_dex > 0
                || info.source_files == 0
                || report.coverage.unreadable + report.coverage.inaccessible_directories > 0
            {
                "Partial scan"
            } else {
                "Scan"
            }
            .into();
        }
        for signal in &mut info.signals {
            signal
                .locations
                .sort_unstable_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        }
        report.details = Some(info);
        report.sort();
        Ok(report)
    }
}

pub(super) fn libraries(exclude: bool) -> io::Result<(Vec<String>, Vec<String>)> {
    #[derive(Deserialize)]
    struct Exclusions {
        library_paths: Vec<String>,
    }
    let paths = if exclude {
        serde_json::from_str::<Exclusions>(include_str!("../../../../smali_analysis_rules.json"))?
            .library_paths
    } else {
        vec![]
    };
    let normalized: Vec<_> = paths
        .iter()
        .map(|s| s.replace('\\', "/").to_ascii_lowercase())
        .collect();

    Ok((paths, normalized))
}

// Native disassembly can flatten package directories.
pub(super) fn library(relative: &str, src: &str, paths: &[String]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let lower = relative.to_ascii_lowercase();
    paths.iter().any(|p| lower.contains(p))
        || src
            .lines()
            .find_map(|l| l.trim_start().strip_prefix(".class "))
            .and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix('L')))
            .is_some_and(|name| {
                let name = format!("/{}", name.to_ascii_lowercase());
                paths.iter().any(|p| name.contains(p))
            })
}
