use pulse_workflows::reports::Report;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Table {
    pub levels: Vec<String>,
    pub categories: Vec<String>,
    pub level: Option<String>,
    pub category: Option<String>,
    pub query: String,
    pub rows: Vec<usize>,
    pub offset: usize,
    pub signal: Option<usize>,
    pub signal_offset: usize,
}

impl Table {
    pub fn toggle_signal(&mut self, index: usize) {
        self.signal_offset = 0;
        self.signal = (self.signal != Some(index)).then_some(index);
    }

    pub fn new(report: &Report) -> Self {
        let mut levels = BTreeSet::new();
        let mut categories = BTreeSet::new();
        for finding in &report.findings {
            levels.insert(finding.severity.as_str());
            categories.insert(finding.category.as_str());
        }
        Self {
            levels: levels.into_iter().map(str::to_owned).collect(),
            categories: categories.into_iter().map(str::to_owned).collect(),
            rows: (0..report.findings.len()).collect(),
            ..Default::default()
        }
    }
    pub fn filter(&mut self, report: &Report, language: usize) {
        self.offset = 0;
        self.rows.clear();
        let query = self.query.to_lowercase();
        for (idx, f) in report.findings.iter().enumerate() {
            if self.level.as_ref().is_some_and(|v| v != &f.severity)
                || self.category.as_ref().is_some_and(|v| v != &f.category)
            {
                continue;
            }
            if query.is_empty()
                || super::i18n::finding(language, f)
                    .to_lowercase()
                    .contains(&query)
            {
                self.rows.push(idx)
            }
        }
    }
}

#[test]
fn filters_combine_and_reset_the_page() {
    let root = std::env::temp_dir().join(format!("pulse-table-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("test.json");
    std::fs::write(&path,r#"{"project":"x","status":"complete","coverage":{"scanned":1,"excluded":0,"unreadable":0,"inaccessibleDirectories":0,"timedOutPatterns":0,"ruleWarnings":0},"excludedLibraryPaths":[],"findings":[{"category":"demo","severity":"error","line":2,"path":"other","description":"example"},{"category":"demo","severity":"info","line":1,"path":"source","description":"example"}]}"#).unwrap();
    let report = Report::open(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
    let mut table = Table::new(&report);
    table.offset = 40;
    table.query = "EXAMPLE".into();
    table.category = Some("demo".into());
    table.level = Some("info".into());
    table.filter(&report, 0);
    assert_eq!(table.rows, vec![1]);
    assert_eq!(table.offset, 0);
    table.query = "other".into();
    table.filter(&report, 0);
    assert!(table.rows.is_empty());
}

#[test]
fn signal_rows_expand_switch_and_collapse() {
    let mut table = Table::default();
    table.toggle_signal(2);
    assert_eq!(table.signal, Some(2));
    table.signal_offset = 6;
    table.toggle_signal(0);
    assert_eq!(table.signal_offset, 0);
    assert_eq!(table.signal, Some(0));
    table.toggle_signal(0);
    assert_eq!(table.signal, None);
}
