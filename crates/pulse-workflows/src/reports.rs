pub mod project;
pub mod scanner;
pub mod search;
// Preserve the camelCase fields used by saved reports.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read, Write},
    path::Path,
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub project: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<project::ProjectInfo>,
    pub status: String,
    pub coverage: Coverage,
    pub excluded_library_paths: Vec<String>,
    pub findings: Vec<Finding>,
}

#[derive(Default, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub scanned: u64,
    pub excluded: u64,
    pub unreadable: u64,
    pub inaccessible_directories: u64,
    pub timed_out_patterns: u64,
    pub rule_warnings: u64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Finding {
    pub path: String,
    pub line: u64,
    pub category: String,
    pub severity: String,
    pub description: String,
    // Never retain source evidence from imported reports.
    #[serde(skip_deserializing)]
    evidence: Option<String>,
}

impl Finding {
    pub fn label(&self) -> String {
        let suffix = if self.line > 0 {
            format!(":{}", self.line)
        } else {
            String::new()
        };
        format!(
            "[{}] {}{suffix}  •  {}  •  {}",
            self.severity, self.path, self.category, self.description
        )
    }
}

fn read_limited(path: &Path, max: u64) -> io::Result<String> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other("Choose a regular file."));
    }
    let mut buf = String::new();
    fs::File::open(path)?
        .take(max + 1)
        .read_to_string(&mut buf)?;
    if buf.len() as u64 > max {
        return Err(io::Error::other("File exceeds the report size limit."));
    }
    Ok(buf)
}

impl Report {
    pub fn open(path: &Path) -> io::Result<Self> {
        let json = read_limited(path, 32 * 1024 * 1024)?;
        let mut report: Self = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
        for f in &mut report.findings {
            f.path = f.path.replace('\\', "/");
            if f.category.eq_ignore_ascii_case("hardcoded_creds") {
                f.evidence = Some("[masked]".into())
            }
        }
        report.sort();
        Ok(report)
    }

    fn sort(&mut self) {
        self.findings
            .sort_by(|a, b| (&a.path, a.line, &a.category).cmp(&(&b.path, b.line, &b.category)));
    }

    pub fn summary(&self) -> String {
        let c = &self.coverage;
        let mut text = format!(
            "{} • {} • {} findings\n{} scanned · {} excluded · {} unreadable · {} inaccessible folders · {} timeouts · {} rule warnings",
            self.project,
            self.status,
            self.findings.len(),
            c.scanned,
            c.excluded,
            c.unreadable,
            c.inaccessible_directories,
            c.timed_out_patterns,
            c.rule_warnings
        );
        if let Some(details) = &self.details {
            text.push('\n');
            text.push_str(&details.summary());
        }
        text
    }

    pub fn export(&self, path: &Path, plain: bool) -> io::Result<()> {
        self.export_with(path, plain, Self::summary, Finding::label)
    }

    pub fn export_with(
        &self,
        path: &Path,
        plain: bool,
        summary: impl FnOnce(&Self) -> String,
        line: impl Fn(&Finding) -> String,
    ) -> io::Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(
            path.parent()
                .ok_or_else(|| io::Error::other("Choose a destination."))?,
        )?;
        if plain {
            writeln!(tmp, "{}", summary(self))?;
            for f in &self.findings {
                writeln!(tmp, "{}", line(f))?;
            }
        } else {
            serde_json::to_writer_pretty(&mut tmp, self)?
        }
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(path)?;
        Ok(())
    }

    // Compare Android string resources only. Skip qualifiers such as night or v31.
    pub fn resources(project: &Path, mut cancelled: impl FnMut() -> bool) -> io::Result<Self> {
        let res = project.join("res");
        if !res.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(io::Error::other("Choose a project containing res/."));
        }
        let mut report = Self {
            details: None,
            project: project
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            status: "Resource review".into(),
            coverage: Coverage::default(),
            excluded_library_paths: vec![],
            findings: vec![],
        };
        let mut locales = vec![];
        for entry in fs::read_dir(&res)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type()?.is_dir() {
                continue;
            }
            if name == "values"
                || name.strip_prefix("values-").is_some_and(|tag| {
                    let lang = tag.split('-').next().unwrap_or("");
                    ((2..=3).contains(&lang.len())
                        && lang.bytes().all(|c| c.is_ascii_lowercase())
                        && lang != "car")
                        || lang.starts_with("b+")
                })
            {
                locales.push(name)
            }
        }
        locales.sort();
        if locales.first().is_none_or(|s| s != "values") {
            return Err(io::Error::other("No default res/values directory."));
        }
        let mut base = BTreeSet::new();
        for dir in locales {
            let mut keys = BTreeSet::new();
            let mut complete = true;
            let entries = match fs::read_dir(res.join(&dir)) {
                Ok(entries) => entries,
                Err(e) if dir == "values" => return Err(e),
                Err(_) => {
                    report.coverage.inaccessible_directories += 1;
                    continue;
                }
            };
            for entry in entries {
                if cancelled() {
                    return Err(io::Error::other("Cancelled"));
                }
                let entry = entry?;
                let path = entry.path();
                if !path.extension().is_some_and(|ext| ext == "xml") {
                    continue;
                }
                let rel = format!("res/{dir}/{}", entry.file_name().to_string_lossy());
                let xml = match read_limited(&path, 8 * 1024 * 1024) {
                    Ok(xml) => xml,
                    Err(_) => {
                        report.coverage.unreadable += 1;
                        complete = false;
                        continue;
                    }
                };
                let doc = match roxmltree::Document::parse(&xml) {
                    Ok(doc) => doc,
                    Err(e) => {
                        report.coverage.unreadable += 1;
                        complete = false;
                        report.findings.push(Finding {
                            path: rel,
                            line: e.pos().row.into(),
                            category: "xml".into(),
                            severity: "error".into(),
                            description: "Invalid or unsupported resource XML".into(),
                            evidence: None,
                        });
                        continue;
                    }
                };
                report.coverage.scanned += 1;
                for node in doc
                    .root_element()
                    .children()
                    .filter(|n| n.has_tag_name("string"))
                {
                    if node.attribute("translatable") == Some("false") {
                        continue;
                    }
                    if let Some(key) = node.attribute("name")
                        && !keys.insert(key.to_owned())
                    {
                        report.findings.push(Finding {
                            path: rel.clone(),
                            line: doc.text_pos_at(node.range().start).row.into(),
                            category: "duplicate_string".into(),
                            severity: "warning".into(),
                            description: key.into(),
                            evidence: None,
                        });
                    }
                }
            }
            if dir == "values" {
                base = keys
            } else if complete {
                // Android falls back to the base resource. Summarize per locale to bound output.
                let mut missing = base.difference(&keys);
                if let Some(first) = missing.next() {
                    report.findings.push(Finding {
                        path: format!("res/{dir}"),
                        line: 0,
                        category: "translation_fallback".into(),
                        severity: "info".into(),
                        description: format!(
                            "{} missing in this configuration, including {first}",
                            match missing.count() {
                                0 => "1 string".into(),
                                n => format!("{} strings", n + 1),
                            }
                        ),
                        evidence: None,
                    })
                }
            }
        }
        if report.coverage.unreadable + report.coverage.inaccessible_directories > 0 {
            report.status = "Partial resource review".into()
        }
        report.sort();
        Ok(report)
    }
}

#[test]
fn concurrent_exports_never_overwrite_the_winning_report() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("report.json");
    let publish = |name: &str| {
        Report {
            project: name.into(),
            details: None,
            status: "complete".into(),
            coverage: Coverage::default(),
            excluded_library_paths: vec![],
            findings: vec![],
        }
        .export(&dest, false)
        .is_ok()
    };
    let first = std::thread::scope(|s| {
        let a = s.spawn(|| publish("a"));
        let b = publish("b");
        let a = a.join().unwrap();
        assert_ne!(a, b);
        a
    });
    assert!(!publish("overwrite"));
    assert_eq!(
        Report::open(&dest).unwrap().project,
        if first { "a" } else { "b" }
    );
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}
