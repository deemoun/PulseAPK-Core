use super::{Coverage, Finding, Report, read_limited};
use std::{fs, io, path::Path};

#[derive(Default, Clone)]
pub struct Search {
    pub query: String,
    pub extension: String,
    pub match_case: bool,
}

impl Search {
    pub fn run(
        &self,
        root: &Path,
        exclude: bool,
        mut cancelled: impl FnMut() -> bool,
    ) -> io::Result<Report> {
        const TEXT: &[&str] = &[
            "smali",
            "xml",
            "json",
            "txt",
            "properties",
            "java",
            "kt",
            "js",
            "yaml",
            "yml",
            "html",
            "css",
            "csv",
            "md",
            "cfg",
            "ini",
        ];
        if self.query.trim().is_empty()
            || !root.is_absolute()
            || !root.is_dir()
            || !(root.join("AndroidManifest.xml").is_file()
                || root.join("smali").is_dir()
                || root.join("apktool.yml").is_file()
                || pulse_platform::project::legacy(root))
        {
            return Err(io::Error::other(
                "Choose a decoded project folder and enter text.",
            ));
        }
        let extension = self
            .extension
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        let matcher = regex::RegexBuilder::new(&regex::escape(&self.query))
            .case_insensitive(!self.match_case)
            .build()
            .map_err(io::Error::other)?;
        let (paths, normalized) = super::project::libraries(exclude)?;
        let mut report = Report {
            project: root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            details: None,
            status: "Text search".into(),
            coverage: Coverage::default(),
            excluded_library_paths: paths,
            findings: vec![],
        };
        let mut dirs = vec![root.to_owned()];
        while let Some(dir) = dirs.pop() {
            if cancelled() {
                return Err(io::Error::other("Cancelled"));
            }
            let Ok(entries) = fs::read_dir(dir) else {
                report.coverage.inaccessible_directories += 1;
                continue;
            };
            for entry in entries {
                if cancelled() {
                    return Err(io::Error::other("Cancelled"));
                }
                let Ok(entry) = entry else {
                    report.coverage.unreadable += 1;
                    continue;
                };
                let Ok(kind) = entry.file_type() else {
                    report.coverage.unreadable += 1;
                    continue;
                };
                let path = entry.path();
                if kind.is_dir() {
                    if !entry.file_name().to_string_lossy().starts_with('.') {
                        dirs.push(path)
                    }
                    continue;
                }
                if !kind.is_file() {
                    continue;
                }
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if if extension.is_empty() {
                    !TEXT.contains(&ext.as_str())
                } else {
                    ext != extension
                } {
                    continue;
                }
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let Ok(src) = read_limited(&path, 16 * 1024 * 1024) else {
                    report.coverage.unreadable += 1;
                    continue;
                };
                if ext == "smali" && super::project::library(&relative, &src, &normalized) {
                    report.coverage.excluded += 1;
                    continue;
                }
                report.coverage.scanned += 1;
                for (i, line) in src.lines().enumerate() {
                    if i % 512 == 0 && cancelled() {
                        return Err(io::Error::other("Cancelled"));
                    }
                    if matcher.is_match(line) {
                        report.findings.push(Finding {
                            path: relative.clone(),
                            line: i as u64 + 1,
                            category: ext.clone(),
                            severity: "info".into(),
                            description: "Literal match".into(),
                            evidence: None,
                        });
                        if report.findings.len() >= 10000 {
                            report.status = "Search limit".into();
                            report.sort();
                            return Ok(report);
                        }
                    }
                }
            }
        }
        if report.coverage.unreadable + report.coverage.inaccessible_directories > 0 {
            report.status = "Partial search".into()
        }
        report.sort();
        Ok(report)
    }
}
