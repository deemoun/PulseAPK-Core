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

#[test]
fn multi_dex_review_counts_classes_skips_vendor_and_never_exports_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in [
        "smali/demo",
        "smali_classes2/demo",
        "smali_classes2/androidx",
    ] {
        fs::create_dir_all(root.join(path)).unwrap();
    }
    fs::write(root.join("AndroidManifest.xml"),r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="example.test" android:versionName="2.0"><uses-sdk android:minSdkVersion="24" android:targetSdkVersion="35"/></manifest>"#).unwrap();
    fs::write(
        root.join("smali/demo/Test.smali"),
        ".class Ldemo/Test;\n.method example()V\n# private comment\n.end method",
    )
    .unwrap();
    fs::write(
        root.join("smali_classes2/demo/Other.smali"),
        ".class Ldemo/Other;\n.method missing()V",
    )
    .unwrap();
    fs::write(
        root.join("smali_classes2/androidx/Lib.smali"),
        ".class Landroidx/Lib;",
    )
    .unwrap();
    let report = Report::project(root, true, || false).unwrap();
    let info = report.details.as_ref().unwrap();
    assert_eq!((info.classes, info.methods, info.source_files), (2, 2, 2));
    assert_eq!(info.package, "example.test");
    assert_eq!(info.min_sdk, "24");
    assert_eq!(info.target_sdk, "35");
    assert_eq!(report.coverage.excluded, 1);
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].line, 2);
    let file = root.join("report.json");
    report.export(&file, false).unwrap();
    assert_eq!(Report::open(&file).unwrap().summary(), report.summary());
    assert!(
        !fs::read_to_string(file)
            .unwrap()
            .contains("private comment")
    );
    assert_eq!(
        Report::project(root, false, || false)
            .unwrap()
            .details
            .unwrap()
            .classes,
        3
    );
    assert!(Report::project(root, false, || true).is_err());
}

#[cfg(unix)]
#[test]
fn structure_skips_links_and_counts_invalid_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let src = root.join("smali");
    fs::create_dir(&src).unwrap();
    std::os::unix::fs::symlink(root, src.join("cycle")).unwrap();
    fs::write(src.join("bad.smali"), [255]).unwrap();
    let report = Report::project(root, true, || false).unwrap();
    assert_eq!(report.coverage.unreadable, 1);
    assert!(report.status.starts_with("Partial"));
}
