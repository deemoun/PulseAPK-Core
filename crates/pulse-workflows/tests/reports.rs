use pulse_workflows::reports::Report;
use std::fs;

#[test]
fn imports_legacy_json_masks_and_exports_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("legacy.json");
    let original = r#"{"project":"project","status":"partial","coverage":{"scanned":3,"excluded":1,"unreadable":2,"inaccessibleDirectories":4,"timedOutPatterns":5,"ruleWarnings":6},"excludedLibraryPaths":["lib"],"findings":[
    {"path":"z","line":5,"category":"test","severity":"low","description":"demo","evidence":"not retained"},
    {"path":"a\\b","line":3,"category":"hardcoded_creds","severity":"high","description":"example","evidence":"not retained"}]}"#;
    fs::write(&file, original).unwrap();
    let report = Report::open(&file).unwrap();
    assert_eq!(report.findings[0].path, "a/b");
    assert!(report.export(&file, false).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), original);
    for plain in [true, false] {
        let output = dir
            .path()
            .join(if plain { "report.txt" } else { "report.json" });
        report.export(&output, plain).unwrap();
        let data = fs::read_to_string(&output).unwrap();
        assert!(!data.contains("not retained"));
        if !plain {
            assert!(data.contains("[masked]"));
            assert_eq!(Report::open(&output).unwrap().coverage.rule_warnings, 6);
        }
    }
}

#[test]
fn checks_resource_keys_and_skips_untranslatable_strings() {
    let dir = tempfile::tempdir().unwrap();
    for locale in ["values", "values-es", "values-night", "values-fr"] {
        fs::create_dir_all(dir.path().join("res").join(locale)).unwrap();
    }
    fs::write(dir.path().join("res/values/base.xml"),r#"<resources><string name="app">A</string><string name="app">B</string><string name="skip" translatable="false">C</string></resources>"#).unwrap();
    fs::write(dir.path().join("res/values-es/main.xml"), "<resources/>").unwrap();
    fs::write(dir.path().join("res/values-fr/main.xml"), "<resources>").unwrap();
    let report = Report::resources(dir.path(), || false).unwrap();
    assert_eq!(report.coverage.scanned, 2);
    assert_eq!(report.coverage.unreadable, 1);
    assert!(report.status.starts_with("Partial"));
    assert_eq!(report.findings.len(), 3);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.description.starts_with("1 string") && f.description.ends_with("app"))
    );
    assert!(Report::resources(dir.path(), || true).is_err());
}
