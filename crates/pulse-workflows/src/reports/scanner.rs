// Only aggregate signals leave the scanner. Never retain literals or source locations.
use regex::{RegexSet, RegexSetBuilder};
use serde::{Deserialize, Serialize};
use std::{io, sync::OnceLock};

#[derive(Debug, Serialize, Deserialize)]
pub struct Signal {
    pub category: String,
    pub priority: String,
    pub patterns: usize,
    pub files: u64,
    pub lines: u64,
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
            })
            .collect()
    }

    pub(super) fn file(
        &self,
        src: &str,
        counts: &mut [Signal],
        cancelled: &mut impl FnMut() -> bool,
    ) -> io::Result<()> {
        let mut seen = vec![false; counts.len()];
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
                    seen[i] = true;
                    previous = Some(i);
                }
            }
        }
        for (signal, hit) in counts.iter_mut().zip(seen) {
            signal.files += u64::from(hit)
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
        pulse_platform::project::run(apk, path.clone(), Some((true, true)), &log, &mut cancel)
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
            Ok(report)
        })
        .await
        .map_err(|e| e.to_string())?
    }
}
