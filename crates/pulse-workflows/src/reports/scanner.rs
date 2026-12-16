// Keep navigation metadata local to a scan. No source text is retained.
use regex::{RegexSet, RegexSetBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io, sync::OnceLock};

#[derive(Debug, Serialize, Deserialize)]
pub struct Signal {
    pub category: String,
    pub priority: String,
    pub patterns: usize,
    pub files: u64,
    pub lines: u64,
    #[serde(skip)]
    pub breakdown: BTreeMap<String, DexMatches>,
    #[serde(skip)]
    pub locations: Vec<Location>,
}

#[derive(Debug, Default)]
pub struct DexMatches {
    pub files: u64,
    pub lines: u64,
}

#[derive(Debug, Clone)]
pub struct Location {
    digest: [u8; 32],
    pub path: std::sync::Arc<str>,
    pub line: usize,
}

impl Location {
    pub fn matches_source(&self, src: &str) -> bool {
        self.line > 0 && Sha256::digest(src.as_bytes()).as_slice() == self.digest
    }
}

impl Signal {
    pub fn has_line_details(&self) -> bool {
        matches!(self.category.as_str(), "sql_query" | "http_url")
    }
}

#[derive(Deserialize)]
struct Rule {
    category: String,
    severity: String,
    regex_patterns: Vec<String>,
}

pub(super) struct Scanner {
    rules: Vec<Rule>,
    set: RegexSet,
    categories: Vec<usize>,
}

impl Scanner {
    pub(super) fn bundled() -> io::Result<&'static Self> {
        #[derive(Deserialize)]
        struct Config {
            rules: Vec<Rule>,
        }
        static CACHE: OnceLock<io::Result<Scanner>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let Config { rules } =
                    serde_json::from_str(include_str!("../../../../smali_analysis_rules.json"))?;
                let set = RegexSetBuilder::new(rules.iter().flat_map(|r| &r.regex_patterns))
                    .case_insensitive(true)
                    .build()
                    .map_err(io::Error::other)?;
                let categories = rules
                    .iter()
                    .enumerate()
                    .flat_map(|(i, r)| std::iter::repeat_n(i, r.regex_patterns.len()))
                    .collect();
                Ok(Self {
                    rules,
                    set,
                    categories,
                })
            })
            .as_ref()
            .map_err(|e| io::Error::other(e.to_string()))
    }

    pub(super) fn counters(&self) -> Vec<Signal> {
        self.rules
            .iter()
            .map(|r| Signal {
                category: r.category.clone(),
                priority: r.severity.clone(),
                patterns: r.regex_patterns.len(),
                files: 0,
                lines: 0,
                breakdown: Default::default(),
                locations: vec![],
            })
            .collect()
    }

    pub(super) fn file(
        &self,
        src: &str,
        dex: &str,
        path: &str,
        counts: &mut [Signal],
        cancelled: &mut impl FnMut() -> bool,
    ) -> io::Result<()> {
        let mut hits = vec![0u64; counts.len()];
        let mut shared = None;
        let mut digest = None;
        const MAX_LOCATIONS: usize = 10_000;
        for (n, line) in src.lines().enumerate() {
            if n % 512 == 0 && cancelled() {
                return Err(io::Error::other("Cancelled"));
            }
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // RegexSet returns indices in order and rules are contiguous.
            let mut previous = None;
            for id in self.set.matches(line).iter() {
                let i = self.categories[id];
                if previous != Some(i) {
                    counts[i].lines += 1;
                    hits[i] += 1;
                    let signal = &mut counts[i];
                    if signal.has_line_details()
                        && signal.locations.len() < MAX_LOCATIONS
                        && path.len() <= 1024
                    {
                        signal.locations.push(Location {
                            path: std::sync::Arc::clone(shared.get_or_insert_with(|| path.into())),
                            line: n + 1,
                            digest: *digest
                                .get_or_insert_with(|| Sha256::digest(src.as_bytes()).into()),
                        });
                    }
                    previous = Some(i);
                }
            }
        }
        for (signal, lines) in counts.iter_mut().zip(hits) {
            if lines > 0 {
                signal.files += 1;
                let group = signal.breakdown.entry(dex.into()).or_default();
                group.files += 1;
                group.lines += lines;
            }
        }
        Ok(())
    }
}

#[test]
fn all_bundled_patterns_compile() {
    assert_eq!(Scanner::bundled().unwrap().set.len(), 104);
}

impl super::Report {
    pub async fn scan_apk(
        apk: std::path::PathBuf,
        exclude: bool,
        log: tokio::sync::mpsc::Sender<String>,
        mut cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<Self, String> {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = temp.path().join("decoded");
        let name = apk
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        // Decode exactly the bytes identified by the explorer link, even if the original is replaced.
        let snapshot = temp.path().join("input.apk");
        let (snapshot, digest) = tokio::task::spawn_blocking(move || -> io::Result<_> {
            std::fs::copy(apk, &snapshot)?;
            let mut hash = Sha256::new();
            io::copy(&mut std::fs::File::open(&snapshot)?, &mut hash)?;
            Ok((snapshot, format!("{:x}", hash.finalize())))
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        pulse_platform::project::run(
            snapshot,
            path.clone(),
            Some((true, true)),
            &log,
            &mut cancel,
        )
        .await?;
        tokio::task::spawn_blocking(move || {
            let _keep = temp;
            let mut report = Self::scan(&path, exclude, || {
                !matches!(
                    cancel.try_recv(),
                    Err(tokio::sync::oneshot::error::TryRecvError::Empty)
                )
            })
            .map_err(|e| e.to_string())?;
            report.project = name;
            if let Some(info) = report.details.as_mut() {
                info.apk_digest = Some(digest);
            }
            Ok(report)
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[test]
fn dex_counts_stay_local_and_sensitive_categories_never_store_paths() {
    let scanner = Scanner::bundled().unwrap();
    let mut counters = scanner.counters();
    for s in &mut counters {
        if s.category == "http_url" {
            s.category = "hardcoded_creds".into();
        }
    }
    let src = "  # ignored\nconst-string v0, \"http://redaction.example.com/never-export\"";
    for dex in ["classes.dex", "classes2.dex"] {
        scanner
            .file(src, dex, "test.smali", &mut counters, &mut || false)
            .unwrap();
    }
    let s = counters
        .iter()
        .find(|s| s.category == "hardcoded_creds" && s.lines == 2)
        .unwrap();
    assert_eq!(s.breakdown.len(), 2);
    assert!(s.locations.is_empty());
    let json = serde_json::to_string(s).unwrap();
    let reopened: Signal = serde_json::from_str(&json).unwrap();
    assert!(reopened.breakdown.is_empty() && reopened.locations.is_empty());
    assert_eq!(reopened.lines, 2);
}
