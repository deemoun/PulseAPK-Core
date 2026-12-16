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

#[test]
fn scan_counts_categories_and_never_exports_matches() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("smali")).unwrap();
    fs::create_dir_all(root.join("res/values")).unwrap();
    fs::write(
        root.join("res/values/strings.xml"),
        "<resources><string name=\"a\">a</string><string name=\"a\">b</string></resources>",
    )
    .unwrap();
    fs::write(root.join("AndroidManifest.xml"),r#"<manifest package="demo" xmlns:android="http://schemas.android.com/apk/res/android"><uses-permission android:name="android.permission.INTERNET"/></manifest>"#).unwrap();
    let src = ".class public Ldemo/Example;\nconst-string v0, \"http://redaction.example.com/never-export\"\n# http://ignored.example.com";
    fs::write(root.join("smali/001.smali"), src).unwrap();
    fs::write(
        root.join("smali/002.smali"),
        src.replace("Ldemo/", "Landroidx/"),
    )
    .unwrap();
    for exclude in [true, false] {
        let report = Report::scan(root, exclude, || false).unwrap();
        assert_eq!(report.status, "Scan");
        let info = report.details.as_ref().unwrap();
        assert_eq!(info.permissions, ["android.permission.INTERNET"]);
        assert_eq!(info.signals.len(), 5);
        let http = info
            .signals
            .iter()
            .find(|s| s.category == "http_url")
            .unwrap();
        let n = if exclude { 1 } else { 2 };
        assert_eq!(http.breakdown["classes.dex"].files, n);
        assert_eq!(http.locations.len() as u64, n);
        assert_eq!(http.locations[0].path.as_ref(), "smali/001.smali");
        assert_eq!(http.locations[0].line, 2);
        assert_eq!(
            (http.files, http.lines, info.dex["classes.dex"].classes),
            (n, n, n)
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.category == "duplicate_string")
        );
        for plain in [true, false] {
            let path = root.join(format!("report-{exclude}-{plain}"));
            report.export(&path, plain).unwrap();
            let data = fs::read_to_string(&path).unwrap();
            assert!(!data.contains("never-export"));
            assert!(!data.contains("001.smali"));
            if !plain {
                assert_eq!(Report::open(&path).unwrap().summary(), report.summary());
            }
        }
    }
    fs::write(root.join("classes2.dex"), []).unwrap();
    assert_eq!(
        Report::scan(root, true, || false).unwrap().status,
        "Partial scan"
    );
    assert!(Report::scan(root, true, || true).is_err());
}

#[tokio::test]
#[ignore = "set PULSE_SCAN_APK and PULSE_DEX_TOOL to exercise an APK"]
async fn native_apk_scan() {
    let path = std::path::PathBuf::from(std::env::var_os("PULSE_SCAN_APK").unwrap());
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    let (_stop, cancel) = tokio::sync::oneshot::channel();
    let report = Report::scan_apk(path.clone(), false, tx, cancel)
        .await
        .unwrap();
    assert_eq!(report.project, path.file_name().unwrap().to_string_lossy());
    let info = report.details.unwrap();
    println!(
        "{} • {} • {} DEX • {} classes • {} methods • {} unreadable",
        report.project,
        report.status,
        info.dex.len(),
        info.classes,
        info.methods,
        report.coverage.unreadable
    );
    assert!(!info.package.is_empty());
    assert!(info.classes > 0 && info.methods > 0);
    assert_eq!(info.signals.len(), 5);
}

#[test]
fn folder_search_is_literal_case_optional_and_respects_file_types() {
    use pulse_workflows::reports::search::Search;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("smali")).unwrap();
    fs::write(root.join("smali/lib.smali"), ".class Landroidx/Test;\nA.B").unwrap();
    fs::write(root.join("a.xml"), "axb\na.b").unwrap();
    fs::write(root.join("a.custom"), "A.B").unwrap();
    let mut search = Search {
        query: "A.B".into(),
        ..Default::default()
    };
    let report = search.run(root, true, || false).unwrap();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].line, 2);
    assert_eq!(report.coverage.excluded, 1);
    assert!(!serde_json::to_string(&report).unwrap().contains("A.B"));
    search.match_case = true;
    assert!(
        search
            .run(root, true, || false)
            .unwrap()
            .findings
            .is_empty()
    );
    assert_eq!(search.run(root, false, || false).unwrap().findings.len(), 1);
    search.extension = ".custom".into();
    assert_eq!(search.run(root, true, || false).unwrap().findings.len(), 1);
    assert!(search.run(root, true, || true).is_err());
}
