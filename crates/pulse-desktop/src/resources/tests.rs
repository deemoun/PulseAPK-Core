use super::*;

#[test]
fn stale_search_cannot_replace_filtered_files() {
    let mut app = App::new();
    app.session = None;
    let stop = Control::default();
    app.resources.pending = Some((42, stop.clone()));
    app.resources.search_pending = true;
    let _ = app.resource_event(Event::Filter("assets".into()));
    assert!(!stop.running());
    let _ = app.resource_event(Event::Ready(
        42,
        Ok(Arc::new(Output::Matches(vec![], true))),
    ));
    assert!(!app.resources.deep);
    assert!(!app.resources.partial);
}

#[tokio::test]
async fn folders_filters_and_bookmarks() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tree.apk");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let manifest = manifest();
    for name in [
        "assets/Фон.PNG",
        "res/a.xml",
        "res/b.xml",
        "AndroidManifest.xml",
        "classes.dex",
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(if name == "AndroidManifest.xml" {
            &manifest
        } else {
            b"hello"
        })
        .unwrap();
    }
    zip.finish().unwrap();
    let mut s = State::default();
    s.lib = Some(Arc::new(
        reader::run(path.clone(), Job::Load, Control::default()).unwrap(),
    ));
    s.list();
    assert_eq!(
        s.rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["assets/", "res/", "AndroidManifest.xml", "classes.dex"]
    );
    let mut app = App::new();
    app.resources.lib = s.lib.clone();
    app.resources.list();
    use iced::keyboard::{Key, key::Named};
    let key = |k| Event::Keyboard(Key::Named(k));
    for k in [Named::Home, Named::ArrowRight, Named::ArrowDown] {
        let _ = app.resource_event(key(k));
    }
    assert_eq!(
        app.resources.rows[app.resources.cursor.unwrap()].0,
        "assets/Фон.PNG"
    );
    let _ = app.resource_event(key(Named::ArrowLeft));
    assert_eq!(app.resources.cursor, Some(0));
    let _ = app.resource_event(Event::ExpandTree(true));
    assert_eq!(app.resources.rows.len(), 7);
    let _ = app.resource_event(key(Named::End));
    assert_eq!(app.resources.cursor, Some(6));
    let _ = app.resource_event(Event::ExpandTree(false));
    assert_eq!(app.resources.rows.len(), 4);
    let _ = app.resources.reveal_path("res/a.xml", "");
    assert!(app.resources.rows.iter().any(|row| row.0 == "res/a.xml"));
    let _ = app.lab_event(lab::Action::OpenMenu("res/b.xml".into()));
    assert!(app.resources.selected.is_empty());
    s.folder = "res/".into();
    s.list();
    assert_eq!(s.rows.len(), 2);
    s.filter = "фон".into();
    s.group = 2;
    s.list();
    assert_eq!(s.rows[0].0, "assets/Фон.PNG");
    s.marks.insert("res/b.xml".into());
    s.filter.clear();
    s.group = 8;
    s.list();
    assert_eq!(s.rows.len(), 1);
    let dest = dir.path().join("copy.xml");
    let save = || {
        reader::run(
            path.clone(),
            Job::Save(s.rows[0].0.clone(), dest.clone(), None),
            Control::default(),
        )
    };
    save().unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), b"hello");
    assert!(save().is_err());
}

#[test]
#[ignore = "requires PULSE_RESOURCE_APKS pointing at the local APK corpus"]
fn resource_corpus() {
    use iced::{
        Pixels, Renderer, Size,
        advanced::{layout::Limits, widget::Tree},
    };
    let root = PathBuf::from(std::env::var_os("PULSE_RESOURCE_APKS").unwrap());
    let run = |name: &str, job| {
        reader::run(root.join(format!("{name}.apk")), job, Control::default())
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let renderer = Renderer::new(design::UI, Pixels(16.));
    let mut app = App::new();
    app.session = None;
    app.page = Page::Resources;
    for name in [
        "flutter", "debug", "unity", "ultra", "rn", "rn94", "brush", "brush1", "brushold", "old",
        "godot", "dotnet", "qt", "metro", "logseq",
    ] {
        app.apk = root.join(format!("{name}.apk")).display().to_string();
        app.resources = State::default();
        app.resources.lib = Some(Arc::new(run(name, Job::Load)));
        app.resources.list();
        let lib = app.resources.library().unwrap();
        println!("{name}: {} files {:?}", lib.files.len(), lib.tech);
        assert!(!app.resources.rows.is_empty());
        assert!(lib.files.windows(2).all(|w| w[0].path <= w[1].path));
        let mut paths = vec!["AndroidManifest.xml"];
        match name {
            "flutter" => paths.extend([
                "resources.arsc",
                "assets/flutter_assets/assets/img/logo-128.png",
                "lib/arm64-v8a/libapp.so",
            ]),
            "unity" => paths.extend([
                "assets/bin/Data/data.unity3d",
                "assets/bin/Data/data.unity3d!/level0",
            ]),
            "rn" => paths.push("assets/index.android.bundle"),
            _ => {}
        }
        for p in paths {
            println!("opening {p}");
            app.resources.selected = p.into();
            app.resources.pending = Some((1, Control::default()));
            let _ = app.resource_event(Event::Ready(
                1,
                Ok(Arc::new(run(name, Job::File(p.into(), None)))),
            ));
            let d = app.resources.detail().unwrap();
            if p.ends_with(".png") {
                assert!(d.png.is_some())
            } else if p.contains("unity3d") || p.ends_with(".bundle") {
                assert!(!d.doc.as_ref().unwrap().items.is_empty())
            } else {
                assert!(!d.text.is_empty())
            }
            for (w, h) in [(1024., 600.), (1600., 900.)] {
                let mut view = app.view();
                let mut tree = Tree::new(view.as_widget());
                let node = view.as_widget_mut().layout(
                    &mut tree,
                    &renderer,
                    &Limits::new(Size::ZERO, Size::new(w, h)),
                );
                assert_eq!(node.size(), Size::new(w, h));
            }
            if p == assets::TABLE {
                let _ = app.lab_event(lab::Action::Menu(3));
                assert!(app.lab_panel().is_some());
                let mut view = app.view();
                let mut tree = Tree::new(view.as_widget());
                let size = Size::new(1024., 600.);
                assert_eq!(
                    view.as_widget_mut()
                        .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size))
                        .size(),
                    size
                );
            }
            app.resources.reset_detail();
        }
    }
    for (name, job, ext) in [
        ("flutter", Job::Framework("flutter"), "json"),
        ("debug", Job::Framework("kernel"), "json"),
        (
            "unity",
            Job::Unity(
                "assets/bin/Data/unity default resources".into(),
                10200,
                "Mesh",
            ),
            "glb",
        ),
        (
            "ultra",
            Job::Unity(
                "assets/bin/Data/sharedassets14.assets".into(),
                2,
                "AudioClip",
            ),
            "audio",
        ),
    ] {
        let Output::Detail(d) = run(name, job) else {
            panic!()
        };
        let (kind, b) = d.export.unwrap();
        assert!(!b.is_empty());
        if ext == "audio" {
            assert!(matches!(kind, "wav" | "ogg"))
        } else {
            assert_eq!(kind, ext)
        }
        if ext == "glb" {
            assert!(b.starts_with(b"glTF"))
        }
    }
}
// Binary XML fixture from PulseInspect 1.0.0 tests/inspection.rs (GPL-3.0-only).
pub(crate) fn manifest() -> Vec<u8> {
    fn words(v: &mut Vec<u8>, values: &[u32]) {
        for w in values {
            v.extend(w.to_le_bytes());
        }
    }
    let mut strings = vec![];
    let mut offsets = vec![];
    for s in ["manifest", "package", "dev.pulse.demo"] {
        offsets.push(strings.len() as u32);
        strings.extend([s.len() as u8, s.len() as u8]);
        strings.extend(s.as_bytes());
        strings.push(0);
    }
    while strings.len() % 4 != 0 {
        strings.push(0)
    }
    let pool = 40 + strings.len() as u32;
    let mut bytes = vec![];
    let none = u32::MAX;
    words(
        &mut bytes,
        &[
            0x80003,
            8 + pool + 56 + 24,
            0x1c0001,
            pool,
            3,
            0,
            0x100,
            40,
            0,
        ],
    );
    words(&mut bytes, &offsets);
    bytes.extend(strings);
    words(
        &mut bytes,
        &[
            0x100102, 56, 1, none, none, 0, 0x140014, 1, 0, none, 1, 2, 0x03000008, 2,
        ],
    );
    words(&mut bytes, &[0x100103, 24, 1, none, none, 0]);
    bytes
}

#[test]
fn session_restores_location_without_preview_or_search_data() {
    let mut s = State::default();
    s.folder = "assets/".into();
    s.selected = "assets/a.txt".into();
    s.marks.insert(s.selected.clone());
    s.within = "private query".into();
    let json = serde_json::to_string(&s.snapshot()).unwrap();
    assert!(!json.contains("private query"));
    let mut next = State::default();
    next.restore(serde_json::from_str(&json).unwrap());
    assert_eq!(s.folder, next.folder);
    assert_eq!(s.selected, next.selected);
    assert_eq!(s.marks, next.marks);
}

#[test]
fn unicode_filter_preserves_line_boundaries() {
    let mut s = State::default();
    s.content = Some(Arc::new(Output::Detail(Detail {
        text: "a\r\nТест\n\nтест 2".into(),
        ..Default::default()
    })));
    s.index_detail();
    assert_eq!(s.lines.len(), 4);
    s.within = "ТЕСТ".into();
    s.index_detail();
    assert_eq!(s.lines.len(), 2);
    assert_eq!(&s.detail().unwrap().text[s.lines[1].clone()], "тест 2");
}

#[test]
fn changes_round_trip_and_combined_repack() {
    use pulse_platform::project::{explore::Index, repack};
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.apk");
    let mut zip = zip::ZipWriter::new(std::fs::File::create_new(&path).unwrap());
    let class = ".class public Ldemo/A;\n.super Ljava/lang/Object;\n.method public static f()V\n    .locals 1\n    const-string v0, \"before\"\n    return-void\n.end method\n";
    for (p,b) in [("AndroidManifest.xml",repack::compile(r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.pulse.demo"><uses-sdk android:minSdkVersion="24"/><application/></manifest>"#,None).unwrap()),("classes.dex",pulse_dex::assemble(&[class]).unwrap()),("assets/info.json",b"{}".to_vec()),("lib/arm64-v8a/libsample.so",vec![33;40]),("META-INF/OLD.SF",vec![1])]{
        let method=if p.ends_with(".so"){zip::CompressionMethod::Stored}else{zip::CompressionMethod::Deflated};
        zip.start_file(p,zip::write::SimpleFileOptions::default().compression_method(method)).unwrap();
        zip.write_all(&b).unwrap();
    }
    zip.finish().unwrap();
    let idx = Index::open(&path).unwrap();
    let apply = |v: &str| {
        assets::change(
            &path,
            "assets/info.json",
            Default::default(),
            assets::Op::Text(v.into()),
            &idx.digest,
        )
    };
    assert!(apply("{bad").is_err());
    let edits = apply(r#"{"title":"Демо"}"#).unwrap();
    let patch = dir.path().join("patch.zip");
    assets::save(&patch, &idx.digest, &edits, false).unwrap();
    assert!(assets::save(&patch, &idx.digest, &edits, false).is_err());
    assert!(assets::load(&path, &patch, "wrong").is_err());
    let mut restored = assets::load(&path, &patch, &idx.digest).unwrap();
    assert_eq!(restored, edits);
    restored.extend(
        idx.replacements(
            &[(0, class.replace("before", "after"))]
                .into_iter()
                .collect(),
        )
        .unwrap(),
    );
    let target = dir.path().join("new.apk");
    assert!(repack::write(&path, &target, "wrong", restored.clone(), || true).is_err());
    repack::write(&path, &target, &idx.digest, restored, || true).unwrap();
    assert!(
        Index::open(&target)
            .unwrap()
            .source(0)
            .unwrap()
            .contains("after")
    );
    assert_eq!(
        assets::read(&target, "assets/info.json").unwrap(),
        *edits["assets/info.json"]
    );
    assert!(assets::read(&target, "META-INF/OLD.SF").is_err());
    assert_eq!(idx.digest, repack::fingerprint(&path).unwrap());
    let signer = pulse_dex::ApkSigner::ephemeral().unwrap();
    let first = dir.path().join("first.apk");
    let second = dir.path().join("second.apk");
    signer.sign(&path, &first).unwrap();
    signer.sign(&target, &second).unwrap();
    assert!(repack::compatible(&first, &second).unwrap());
    let different = dir.path().join("another-key.apk");
    pulse_dex::ApkSigner::ephemeral()
        .unwrap()
        .sign(&target, &different)
        .unwrap();
    assert!(!repack::compatible(&first, &different).unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let adb = dir.path().join("adb");
        std::fs::write(
            &adb,
            r#"#!/bin/sh
case "$3" in
shell) echo "package:/data/app/dev.pulse.demo/base.apk" ;;
pull) cp "$(dirname "$0")/first.apk" "$5" ;;
*) exit 1 ;;
esac
"#,
        )
        .unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
        let settings = pulse_core::Settings {
            is_device_tools_enabled: true,
            adb_path: adb.display().to_string(),
            ..Default::default()
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            use pulse_platform::device::check_update;
            check_update(&settings, "device", &second).await.unwrap();
            assert_eq!(
                check_update(&settings, "device", &different)
                    .await
                    .unwrap_err(),
                "UpdateKeyMismatch"
            );
        });
    }
}

#[test]
#[ignore = "Requires local Flutter APK"]
fn real_resource_edit() {
    use pulse_platform::project::repack;
    let root = PathBuf::from(std::env::var_os("PULSE_RESOURCE_APKS").unwrap());
    let path = root.join("flutter.apk");
    let dir = tempfile::tempdir().unwrap();
    let hash = repack::fingerprint(&path).unwrap();
    let table = assets::read(&path, assets::TABLE).unwrap();
    let rows = assets::cells(&table).unwrap();
    let mut label = rows
        .iter()
        .find(|c| !c.color && c.qualifier == "default" && !c.text.is_empty())
        .unwrap()
        .clone();
    let mut color = rows.iter().find(|c| c.color).unwrap().clone();
    let cache = inspect::Cache::default();
    let original = repack::Changes::default();
    let catalog = inspect::catalog(&cache, &path, &original).unwrap();
    let name = &catalog.names[&label.id];
    assert_eq!(catalog.resolve(name), Some(label.id));
    assert!(std::ptr::eq(
        catalog,
        inspect::catalog(&cache, &path, &original).unwrap()
    ));
    for mode in [
        inspect::Mode::Resolve(name.clone()),
        inspect::Mode::Sizes,
        inspect::Mode::Validate,
        inspect::Mode::References(name.clone()),
    ] {
        assert!(
            inspect::run(&path, mode, &original, &cache, &Control::default())
                .unwrap()
                .report
                .is_some()
        )
    }
    label.text = "Pulse тест".into();
    let bulk = assets::change(
        &path,
        assets::TABLE,
        original,
        assets::Op::Bulk(vec![label.clone()]),
        &hash,
    )
    .unwrap();
    assert!(
        assets::cells(&bulk[assets::TABLE])
            .unwrap()
            .iter()
            .any(|c| c.id == label.id && c.text == label.text)
    );
    let preview = inspect::run(
        &path,
        inspect::Mode::Build(None, None, Default::default()),
        &bulk,
        &Default::default(),
        &Control::default(),
    )
    .unwrap();
    assert_eq!(preview.report.unwrap().rows.len(), 1);
    color.text = "#FF112233".into();
    let mut changes = repack::Changes::new();
    for cell in [label.clone(), color.clone()] {
        changes = assets::change(
            &path,
            assets::TABLE,
            changes,
            assets::Op::Value(cell),
            &hash,
        )
        .unwrap()
    }
    let p = "assets/flutter_assets/assets/img/logo-128.png";
    let replacement = dir.path().join("new.png");
    ::image::RgbaImage::new(32, 32).save(&replacement).unwrap();
    changes = assets::change(&path, p, changes, assets::Op::Replace(replacement), &hash).unwrap();
    let icons = repack::links(&path, &[], true).unwrap();
    let bitmap = icons.iter().find(|v| group(2, v)).expect("icon bitmap");
    changes = assets::change(
        &path,
        bitmap,
        changes,
        assets::Op::Icons(dir.path().join("new.png")),
        &hash,
    )
    .unwrap();
    assert!(changes.keys().filter(|p| icons.contains(p)).count() > 1);
    let xml = assets::decode(&assets::read(&path, "AndroidManifest.xml").unwrap()).unwrap();
    let changed = regex::Regex::new(r#"android:versionName="[^"]*""#)
        .unwrap()
        .replace(&xml, r#"android:versionName="9.9.9""#)
        .to_string();
    assert_ne!(xml, changed);
    changes = assets::change(
        &path,
        "AndroidManifest.xml",
        changes,
        assets::Op::Text(changed),
        &hash,
    )
    .unwrap();
    let target = dir.path().join("result.apk");
    repack::write(&path, &target, &hash, changes, || true).unwrap();
    let diff = inspect::run(
        &path,
        inspect::Mode::Diff(target.clone()),
        &Default::default(),
        &Default::default(),
        &Control::default(),
    )
    .unwrap()
    .report
    .unwrap();
    assert!(diff.rows.iter().any(|r| r.1.contains("Pulse тест")));
    let new = assets::cells(&assets::read(&target, assets::TABLE).unwrap()).unwrap();
    for cell in [label, color] {
        assert!(
            new.iter()
                .any(|r| r.id == cell.id && r.qualifier == cell.qualifier && r.text == cell.text)
        )
    }
    assert_eq!(
        assets::image(&assets::read(&target, p).unwrap())
            .unwrap()
            .width(),
        32
    );
    assert!(
        assets::decode(&assets::read(&target, "AndroidManifest.xml").unwrap())
            .unwrap()
            .contains("9.9.9")
    );
    let signer = pulse_dex::ApkSigner::ephemeral().unwrap();
    let signed = dir.path().join("signed.apk");
    signer.sign(&target, &signed).unwrap();
    assert_eq!(
        pulse_dex::verify_apk(&signed).unwrap(),
        signer.fingerprint()
    );
    assert_eq!(hash, repack::fingerprint(&path).unwrap());
}

#[test]
fn structured_manifest_and_arb_preserve_other_fields() {
    let xml = r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" android:versionCode="7"><application android:label="hello"/></manifest>"#;
    let mut fields = assets::fields("AndroidManifest.xml", xml);
    let label = fields.iter_mut().find(|c| c.name == "label").unwrap();
    label.text = "A & B".into();
    let changed = assets::update_field(xml, label).unwrap();
    assert!(changed.contains("A &amp; B"));
    assert!(changed.contains("versionCode=\"7\""));
    let arb = r#"{"hello":"Hi", "@hello":{"description":"Greeting"},"@@locale":"en"}"#;
    let mut fields = assets::fields("assets/flutter_assets/app.arb", arb);
    assert_eq!(fields.len(), 1);
    fields[0].text = "Привет".into();
    let obj: serde_json::Value =
        serde_json::from_str(&assets::update_field(arb, &fields[0]).unwrap()).unwrap();
    assert_eq!(obj["hello"], "Привет");
    assert_eq!(obj["@hello"]["description"], "Greeting");
}

#[tokio::test]
async fn resource_ui_operations_and_restart() {
    use iced::widget::text_editor::{Action as Input, Edit};
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("small.apk");
    let mut zip = zip::ZipWriter::new(std::fs::File::create_new(&path).unwrap());
    for (p, b) in [
        ("AndroidManifest.xml", manifest()),
        (
            "assets/flutter_assets/en.arb",
            br#"{"value":"old"}"#.to_vec(),
        ),
        ("assets/settings.json", b"{}".to_vec()),
    ] {
        zip.start_file(p, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&b).unwrap();
    }
    zip.finish().unwrap();
    let make = || {
        let mut app = App::new();
        app.apk = path.display().to_string();
        app.session = Some(root.path().into());
        app.page = Page::Resources;
        app
    };
    let mut app = make();
    let task = app.ensure_resources();
    send(&mut app, task).await;
    assert!(!app.resource_build_ready());
    let _ = app.update(lab::send(lab::Action::Menu(6)));
    assert!(app.resources.pending.is_none());
    let _ = app.resource_action(Action::Build(true, false));
    assert!(app.running.is_none());
    let _ = app.resource_event(Event::Toggle("assets/".into()));
    assert!(
        app.resources
            .rows
            .iter()
            .any(|r| r.0 == "assets/flutter_assets/")
    );
    let name = "assets/flutter_assets/en.arb";
    let task = app.resource_event(Event::Open(name.into(), None));
    send(&mut app, task).await;
    for event in [
        Action::Table,
        Action::Select(0),
        Action::Text(Input::SelectAll),
        Action::Text(Input::Edit(Edit::Paste(Arc::new("new".into())))),
        Action::Apply,
    ] {
        let task = app.resource_action(event);
        send(&mut app, task).await;
    }
    assert!(app.resources.changed(), "{}", app.resources.notice);
    assert!(app.resources.detail().unwrap().text.contains("new"));
    let task = app.resource_action(Action::Undo);
    send(&mut app, task).await;
    assert!(!app.resources.changed());
    let task = app.resource_action(Action::Redo);
    send(&mut app, task).await;
    assert!(app.resources.changed());
    let mut other = make();
    other.resources.restore(app.resources.snapshot());
    let task = other.ensure_resources();
    send(&mut other, task).await;
    assert_eq!(other.resources.studio.changes, app.resources.studio.changes);
    assert!(other.resources.detail().unwrap().text.contains("new"));
    assert!(app.resource_build_ready());
    let _ = app.update(chrome::open(chrome::Popup::Build));
    let task = app.update(lab::send(lab::Action::Menu(6)));
    assert!(!app.resource_build_ready());
    send(&mut app, task).await;
    assert!(app.resource_build_ready());
    assert!(app.resources.lab.popup.is_none());
    let preview = app.resources.detail().unwrap().report.as_ref().unwrap();
    assert_eq!(preview.kind, 6);
    assert!(preview.heading.contains('→'));
    assert!(preview.rows.iter().any(|row| row.0 == name));
    let _ = app.resource_area(760.);
    let task = other.resource_action(Action::Revert(name.into()));
    send(&mut other, task).await;
    assert!(!other.resources.changed());
    assert!(!other.resource_build_ready());
    assert!(other.resources.detail().unwrap().text.contains("old"));
    let task = other.resource_event(Event::Open("assets/settings.json".into(), None));
    send(&mut other, task).await;
    for a in [
        Action::Edit,
        Action::Text(Input::SelectAll),
        Action::Text(Input::Edit(Edit::Insert('{'))),
        Action::Apply,
    ] {
        let task = other.resource_action(a);
        send(&mut other, task).await;
    }
    assert!(!other.resources.changed());
    assert!(other.resources.locked());
    assert!(!other.resources.notice.is_empty());
    let pending = serde_json::to_string(&other.resources.snapshot()).unwrap();
    let mut resumed = make();
    resumed
        .resources
        .restore(serde_json::from_str(&pending).unwrap());
    let task = resumed.ensure_resources();
    send(&mut resumed, task).await;
    assert_eq!(
        resumed.resources.studio.editor.as_ref().unwrap().text(),
        "{"
    );
    assert!(!resumed.resources.changed());
}

#[test]
fn imported_changes_cannot_add_files_or_replace_code() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("fake.apk");
    let mut z = zip::ZipWriter::new(std::fs::File::create_new(&input).unwrap());
    z.start_file("classes.dex", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.finish().unwrap();
    for (i, name) in ["../a", "classes.dex", "assets/absent.json"]
        .iter()
        .enumerate()
    {
        let f = dir.path().join(format!("{i}.zip"));
        assets::save(
            &f,
            "abc",
            &[(name.to_string(), Arc::new(b"{}".to_vec()))]
                .into_iter()
                .collect(),
            false,
        )
        .unwrap();
        assert!(assets::load(&input, &f, "abc").is_err())
    }
}

/// Self-contained fixture. Run only against a disposable emulator without this package installed.
#[tokio::test]
#[ignore = "Requires PULSE_RESOURCE_EMULATOR and PULSE_RESOURCE_ADB"]
async fn resource_upgrade_emulator() {
    use pulse_platform::{
        device::{Action, Request, check_update},
        project::{explore::Index, repack},
    };
    use std::{io::Write, process::Command};
    let serial = std::env::var("PULSE_RESOURCE_EMULATOR").unwrap();
    assert!(
        serial
            .strip_prefix("emulator-")
            .and_then(|v| v.parse::<u16>().ok())
            .is_some()
    );
    let adb = std::env::var("PULSE_RESOURCE_ADB").unwrap();
    let shell = |args: &[&str]| {
        let out = Command::new(&adb)
            .args(["-s", &serial, "shell"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out);
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let pkg = "dev.pulse.explorerfixture";
    assert!(shell(&["pm", "list", "packages", pkg]).trim().is_empty());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.apk");
    let manifest = r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.pulse.explorerfixture" android:versionCode="1" android:versionName="1"><uses-sdk android:minSdkVersion="24" android:targetSdkVersion="35"/><application android:debuggable="true" android:label="Resource fixture"><activity android:name=".MainActivity" android:exported="true"/></application></manifest>"#;
    let src = r#".class public Ldev/pulse/explorerfixture/MainActivity;
.super Landroid/app/Activity;
.method public constructor <init>()V
    .locals 0
    invoke-direct {p0}, Landroid/app/Activity;-><init>()V
    return-void
.end method
.method protected onCreate(Landroid/os/Bundle;)V
    .locals 3
    invoke-super {p0, p1}, Landroid/app/Activity;->onCreate(Landroid/os/Bundle;)V
    invoke-virtual {p0}, Landroid/app/Activity;->getAssets()Landroid/content/res/AssetManager;
    move-result-object v0
    const-string v1, "message.txt"
    invoke-virtual {v0, v1}, Landroid/content/res/AssetManager;->open(Ljava/lang/String;)Ljava/io/InputStream;
    move-result-object v0
    invoke-virtual {v0}, Ljava/io/InputStream;->read()I
    move-result v1
    invoke-virtual {v0}, Ljava/io/InputStream;->close()V
    invoke-static {v1}, Ljava/lang/Integer;->toString(I)Ljava/lang/String;
    move-result-object v1
    const-string v2, "PulseBefore"
    invoke-static {v2, v1}, Landroid/util/Log;->i(Ljava/lang/String;Ljava/lang/String;)I
    return-void
.end method
"#;
    let mut z = zip::ZipWriter::new(std::fs::File::create_new(&path).unwrap());
    for (p, b) in [
        (
            "AndroidManifest.xml",
            repack::compile(manifest, None).unwrap(),
        ),
        ("classes.dex", pulse_dex::assemble(&[src]).unwrap()),
        ("assets/message.txt", b"A".to_vec()),
    ] {
        z.start_file(p, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(&b).unwrap()
    }
    z.finish().unwrap();
    let idx = Index::open(&path).unwrap();
    let mut changes = assets::change(
        &path,
        "assets/message.txt",
        Default::default(),
        assets::Op::Text("B".into()),
        &idx.digest,
    )
    .unwrap();
    changes = assets::change(
        &path,
        "AndroidManifest.xml",
        changes,
        assets::Op::Text(manifest.replace("versionCode=\"1\"", "versionCode=\"2\"")),
        &idx.digest,
    )
    .unwrap();
    changes.extend(
        idx.replacements(
            &[(
                0,
                idx.source(0).unwrap().replace("PulseBefore", "PulseAfter"),
            )]
            .into_iter()
            .collect(),
        )
        .unwrap(),
    );
    let rebuilt = dir.path().join("rebuilt.apk");
    repack::write(&path, &rebuilt, &idx.digest, changes, || true).unwrap();
    let signer = pulse_dex::ApkSigner::ephemeral().unwrap();
    let settings = pulse_core::Settings {
        is_device_tools_enabled: true,
        adb_path: adb.clone(),
        ..Default::default()
    };
    for (input, tag, expected) in [(&path, "PulseBefore", "65"), (&rebuilt, "PulseAfter", "66")] {
        let output = dir.path().join(format!("{tag}.apk"));
        signer.sign(input, &output).unwrap();
        check_update(&settings, &serial, &output).await.unwrap();
        let request = Request {
            serial: serial.clone(),
            action: Action::Install,
            apk: output,
            package: String::new(),
            activity: String::new(),
        };
        let (tx, mut log) = tokio::sync::mpsc::channel(100);
        let (_stop, cancel) = tokio::sync::oneshot::channel();
        if let Err(e) = request.run(settings.clone(), tx, cancel).await {
            while let Ok(s) = log.try_recv() {
                println!("{s}")
            }
            panic!("{e}")
        }
        shell(&[
            "am",
            "start",
            "-S",
            "-W",
            "-n",
            "dev.pulse.explorerfixture/.MainActivity",
        ]);
        // am start can return before the replacement process is visible to pidof.
        let mut pid = String::new();
        for _ in 0..25 {
            let out = Command::new(&adb)
                .args(["-s", &serial, "shell", "pidof", pkg])
                .output()
                .unwrap();
            if out.status.success() {
                pid = String::from_utf8(out.stdout).unwrap();
                if pid.trim().parse::<u32>().is_ok() {
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(pid.trim().parse::<u32>().is_ok(), "{tag} did not start");
        let mut found = false;
        for _ in 0..25 {
            let seen = shell(&[
                "logcat",
                "--pid",
                pid.trim(),
                "-d",
                "-v",
                "raw",
                "-s",
                &format!("{tag}:I"),
            ]);
            if seen.lines().any(|l| l.trim() == expected) {
                found = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(found, "{tag} expected {expected} in pid {pid}");
        println!("{tag} read {expected}");
        if tag == "PulseBefore" {
            shell(&["run-as", pkg, "touch", "persisted"]);
            let other = dir.path().join("wrong.apk");
            pulse_dex::ApkSigner::ephemeral()
                .unwrap()
                .sign(&rebuilt, &other)
                .unwrap();
            assert_eq!(
                check_update(&settings, &serial, &other).await.unwrap_err(),
                "UpdateKeyMismatch"
            );
        }
    }
    assert_eq!(
        shell(&["run-as", pkg, "ls", "persisted"]).trim(),
        "persisted"
    );
    assert!(shell(&["dumpsys", "package", pkg]).contains("versionCode=2 "));
    // The initial absence check guarantees this installation belongs to this test.
    assert_eq!(shell(&["pm", "uninstall", pkg]).trim(), "Success");
}

#[test]
fn replacement_validates_media_and_keeps_original_encoding() {
    use std::io::{Cursor, Write};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("media.apk");
    let mut z = zip::ZipWriter::new(std::fs::File::create_new(&path).unwrap());
    let source = ::image::RgbaImage::new(8, 8);
    let mut png = Cursor::new(Vec::new());
    source
        .write_to(&mut png, ::image::ImageFormat::Png)
        .unwrap();
    let wav=b"RIFF\x28\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x04\x00\x00\x00\x00\x00\x00\x00";
    for (p, b) in [
        ("res/drawable/demo.png", png.get_ref().as_slice()),
        ("assets/test.wav", wav.as_slice()),
    ] {
        z.start_file(p, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap();
    let f = dir.path().join("external.webp");
    ::image::RgbaImage::new(4, 4).save(&f).unwrap();
    let apply = |p| {
        assets::change(
            &path,
            p,
            Default::default(),
            assets::Op::Replace(f.clone()),
            "",
        )
    };
    let image = apply("res/drawable/demo.png").unwrap();
    assert!(image["res/drawable/demo.png"].starts_with(b"\x89PNG"));
    assert!(apply("assets/test.wav").is_err());
    let mut audio = wav.to_vec();
    audio[44] = 8;
    std::fs::write(&f, audio).unwrap();
    assert_eq!(apply("assets/test.wav").unwrap()["assets/test.wav"][44], 8);
    assert!(!assets::replaceable("res/drawable/a.9.png"));
}

#[test]
fn report_locations_diff_and_corrupt_zip() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.apk");
    let other = dir.path().join("two.apk");
    for (p, text) in [
        (&path, "<a>\n@string/app\n@string/app2</a>"),
        (&other, "<b/>"),
    ] {
        let mut z = zip::ZipWriter::new(std::fs::File::create(p).unwrap());
        z.start_file(
            "res/layout/test.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        z.write_all(text.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    let run = |mode| {
        inspect::run(
            &path,
            mode,
            &Default::default(),
            &Default::default(),
            &Control::default(),
        )
    };
    let r = run(inspect::Mode::References("@string/app".into()))
        .unwrap()
        .report
        .unwrap();
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.lines[&0], 1);
    assert_eq!(
        run(inspect::Mode::Diff(other))
            .unwrap()
            .report
            .unwrap()
            .rows
            .len(),
        1
    );
    std::fs::write(&path, b"PK").unwrap();
    assert!(run(inspect::Mode::Sizes).is_err());
}
#[test]
fn schematic_and_invalid_links() {
    let t = inspect::Catalog::default();
    for xml in [
        r##"<vector><path pathData="M0 0L2 2" fillColor="#fff"/></vector>"##,
        "<shape/>",
        "<selector><item><shape/></item></selector>",
        "<LinearLayout><Button text='A &amp; B'/></LinearLayout>",
    ] {
        let svg = render::preview("res/drawable/test.xml", xml, &t).unwrap();
        roxmltree::Document::parse(&svg).unwrap();
    }
    assert!(render::preview("test.xml", "<", &t).is_none());
    assert_eq!(inspect::check_links("<a id='@0x7f010001'/>", &t).len(), 1);
}
#[test]
fn resource_tabs_and_cache() {
    let mut app = App::new();
    app.session = None;
    app.resources.studio.tabs = vec!["a".into(), "b".into(), "c".into()];
    for action in [
        lab::Action::Pin("c".into()),
        lab::Action::Drag("a".into()),
        lab::Action::Drop("b".into()),
    ] {
        let _ = app.lab_event(action);
    }
    assert_eq!(app.resources.studio.tabs, ["c", "b", "a"]);
    let mut s = State::default();
    s.restore(app.resources.snapshot());
    assert!(s.lab.pins.contains("c"));
    for i in 0..13 {
        s.lab.loading = Some(i.to_string());
        s.lab.store(&Arc::new(Output::Detail(Default::default())));
    }
    assert!(s.lab.cached("0").is_none());
    assert!(s.lab.cached("1").is_some());
    s.lab.invalidate();
    assert!(s.lab.cached("1").is_none());
}

#[test]
fn all_resource_tools_have_labels_and_scroll_tracks_rows() {
    let mut app = App::new();
    app.session = None;
    for (code, _) in i18n::LANGUAGES {
        app.settings.selected_language = code.into();
        for k in [
            "ResTools",
            "ResResolve",
            "ResRefs",
            "ResMatrix",
            "ResSizes",
            "ResCompare",
            "ResBuild",
            "ResValidate",
            "ResBulkHint",
            "ResDraw",
            "ResDetails",
            "ResFit",
            "ResQuery",
        ] {
            assert!(!app.tr(k).is_empty())
        }
    }
    let _ = app.lab_event(lab::Action::Scroll(100. * ROW_HEIGHT));
    assert_eq!(app.resources.lab.offset, 100);
    let _ = app.lab_event(lab::Action::Resize(true));
    let _ = app.lab_event(lab::Action::Move(99));
    let _ = app.lab_event(lab::Action::Resize(false));
    assert_eq!(app.resources.studio.ratio, 56);
    let _ = app.lab_event(lab::Action::Move(25));
    assert_eq!(app.resources.studio.ratio, 56);
}

#[test]
fn responsive_resource_workspace() {
    use iced::{Pixels, Renderer, Size};
    use iced_runtime::{
        UserInterface,
        core::{
            mouse::Cursor,
            renderer::{Headless, Style},
        },
    };
    let mut renderer = Renderer::new(design::UI, Pixels(16.));
    let mut app = App::new();
    app.session = None;
    app.page = Page::Resources;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Example.apk");
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (p, b) in [
        ("AndroidManifest.xml", manifest()),
        ("assets/config.json", b"{}".to_vec()),
        (
            "res/layout/main.xml",
            br#"<LinearLayout><TextView text="Hello"/><Button text="OK"/></LinearLayout>"#.to_vec(),
        ),
    ] {
        z.start_file(p, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(&b).unwrap();
    }
    z.finish().unwrap();
    app.apk = path.display().to_string();
    app.resources.lib = Some(Arc::new(
        reader::run(path.clone(), Job::Load, Control::default()).unwrap(),
    ));
    app.resources.studio.ratio = 28;
    app.resources.list();
    let p = "res/layout/main.xml";
    for screen in 0..13 {
        if screen >= 10 {
            app.resources.lab.popup = None;
            app.resources.studio.grid = true;
            app.resources.group = 2;
            app.resources.work.zoom = [56, 88, 176][screen - 10];
            app.resources.content = None;
            app.resources.rows = (0..PAGE)
                .map(|i| {
                    let name = format!("icon_{i:02}.png");
                    let path = format!("assets/{name}");
                    if i % 5 != 4 {
                        let color = [64, 120 + (i as u8) * 2, 220, 255];
                        app.resources.studio.thumbnails.insert(
                            path.clone(),
                            iced::widget::image::Handle::from_rgba(64, 64, color.repeat(64 * 64)),
                        );
                    }
                    (path, name, None)
                })
                .collect();
        }
        if (8..=9).contains(&screen) {
            app.resources.lab.popup = Some(chrome::Popup::Build);
            if screen == 9 {
                app.resources.studio.changes.insert(
                    "assets/config.json".into(),
                    Arc::new(br#"{"updated":true}"#.to_vec()),
                );
            }
        }
        if screen == 1 {
            app.resources.studio.tabs = vec![
                "AndroidManifest.xml".into(),
                "assets/config.json".into(),
                p.into(),
            ];
            app.resources.selected = p.into();
            app.resources.pending = Some((11, Control::default()));
            let _ = app.resource_event(Event::Ready(
                11,
                Ok(Arc::new(
                    reader::run(path.clone(), Job::File(p.into(), None), Control::default())
                        .unwrap(),
                )),
            ));
            assert!(app.resources.lab.preview)
        }
        if screen == 2 {
            app.resources.lab.popup = Some(chrome::Popup::File)
        }
        if screen == 3 {
            app.resources.lab.popup = Some(chrome::Popup::Tools)
        }
        if screen == 4 {
            app.resources.lab.popup = None;
            app.resources.reset_detail();
            app.resources.selected = "assets/logo.png".into();
            app.resources.content = Some(Arc::new(Output::Detail(Detail {
                dimensions: Some((64, 64)),
                png: Some(iced::widget::image::Handle::from_rgba(
                    64,
                    64,
                    [0, 210, 255, 255].repeat(4096),
                )),
                ..Default::default()
            })))
        }
        if screen == 5 {
            app.resources.work.hover = true;
        }
        if screen == 6 {
            app.resources.work.hover = false;
            let _ = app.resource_work_event(work::Cmd::Show(work::Mode::Export));
        }
        if screen == 7 {
            app.resources.close_tool();
            app.resources.selected.clear();
            let mut report = inspect::Report {
                kind: 2,
                ..Default::default()
            };
            for p in [
                "res/layout/main.xml",
                "assets/flutter_assets/lang/en.json",
                "assets/settings.json",
                "",
            ] {
                report.rows.push((p.into(), format!("{p} · 0x7f010000"), 0));
            }
            report.hits.insert(3, (0, 5));
            app.resources.content = Some(Arc::new(Output::Detail(Detail {
                report: Some(Box::new(report)),
                ..Default::default()
            })));
        }
        for (width, height, lang) in [
            (560, 420, "de-DE"),
            (730, 512, "ru-RU"),
            (1280, 720, "en-US"),
            (1024, 576, "ru-RU"),
            (853, 480, "de-DE"),
            (1140, 740, "en-US"),
        ] {
            app.settings.selected_language = lang.into();
            if screen >= 10 {
                use iced::advanced::{
                    layout::{Limits, Node},
                    widget::Tree,
                };
                fn gallery(node: &Node) -> Option<&Node> {
                    if node.children().len() == PAGE {
                        Some(node)
                    } else {
                        node.children().iter().find_map(gallery)
                    }
                }
                let mut view = app.resource_area(width as f32);
                let mut tree = Tree::new(view.as_widget());
                let layout = view.as_widget_mut().layout(
                    &mut tree,
                    &renderer,
                    &Limits::new(Size::ZERO, Size::new(width as f32, height as f32)),
                );
                let grid = gallery(&layout).expect("gallery page");
                for tile in grid.children() {
                    assert!(
                        tile.bounds().height >= f32::from(app.resources.work.zoom) + 20.,
                        "collapsed tile: {:?}",
                        tile.bounds()
                    );
                }
                assert!(grid.bounds().height > height as f32);
            }
            let theme = design::theme(width == 560);
            let mut ui = UserInterface::build(
                app.resource_view(),
                Size::new(width as f32, height as f32),
                Default::default(),
                &mut renderer,
            );
            let cursor = if screen == 4 {
                Cursor::Available(iced::Point::new(width as f32 * 0.7, height as f32 / 2.))
            } else {
                Cursor::Unavailable
            };
            let mut messages = vec![];
            let mut clipboard = iced_runtime::core::clipboard::Null;
            let _ = ui.update(
                &[iced::Event::Window(iced::window::Event::RedrawRequested(
                    std::time::Instant::now(),
                ))],
                cursor,
                &mut renderer,
                &mut clipboard,
                &mut messages,
            );
            ui.draw(
                &mut renderer,
                &theme,
                &Style {
                    text_color: theme.palette().text,
                },
                cursor,
            );
            if width == 730 && (8..=9).contains(&screen) {
                use iced::mouse::{Button, Event as Mouse};
                // Empty menu has one hint. Edited menu has Clear and Review above the three commands.
                for action in 0..3 {
                    messages.clear();
                    let point = iced::Point::new(540., 61. + 32. * (action + screen - 7) as f32);
                    let _ = ui.update(
                        &[
                            iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
                            iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
                        ],
                        Cursor::Available(point),
                        &mut renderer,
                        &mut clipboard,
                        &mut messages,
                    );
                    if screen == 8 {
                        assert!(messages.is_empty(), "{action}: {messages:?}")
                    } else {
                        assert!(
                            messages.iter().any(|m| matches!(
                                (action, m),
                                (0, Msg::Resource(Event::Lab(lab::Action::Menu(6))))
                                    | (1, Msg::SignBuild(_))
                                    | (2, Msg::Resource(Event::Studio(Action::Build(_, false))))
                            )),
                            "{action}: {messages:?}"
                        )
                    }
                }
            }
            if width == 730 && (1..=3).contains(&screen) {
                use iced::mouse::{Button, Event as Mouse};
                let point = if screen == 1 {
                    iced::Point::new(85., 52.)
                } else if screen == 2 {
                    iced::Point::new(540., 131.)
                } else {
                    iced::Point::new(440., 61.)
                };
                let _ = ui.update(
                    &[
                        iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
                        iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
                    ],
                    Cursor::Available(point),
                    &mut renderer,
                    &mut clipboard,
                    &mut messages,
                );
                assert!(
                    messages.iter().any(|m| matches!(
                        (screen, m),
                        (1, Msg::Resource(Event::Lab(lab::Action::TabRelease(_))))
                            | (2, Msg::Resource(Event::CopyText))
                            | (3, Msg::Resource(Event::Lab(lab::Action::Menu(1))))
                    )),
                    "{screen} {messages:?}"
                );
            }
            let pixels =
                renderer.screenshot(Size::new(width, height), 1., theme.palette().background);
            assert_eq!(pixels.len(), (width * height * 4) as usize);
            if let Some(root) = std::env::var_os("PULSE_UI_PREVIEW") {
                ::image::save_buffer(
                    PathBuf::from(root).join(format!("ui{screen}-{width}.png")),
                    &pixels,
                    width,
                    height,
                    ::image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn tool_tabs_keep_results_and_cancel_stale_requests() {
    let mut app = App::new();
    app.session = None;
    app.page = Page::Resources;
    let saved = Arc::new(Output::Detail(Detail {
        report: Some(Box::new(inspect::Report {
            kind: 4,
            ..Default::default()
        })),
        ..Default::default()
    }));
    let s = &mut app.resources;
    s.lab.reports.insert(4, (saved.clone(), PAGE));
    let stop = Control::default();
    s.pending = Some((20, stop.clone()));
    let _ = app.resource_event(Event::Lab(lab::Action::ToolTab(4, false)));
    assert!(!stop.running());
    assert!(Arc::ptr_eq(&saved, app.resources.content.as_ref().unwrap()));
    assert_eq!(app.resources.lab.page, PAGE);
    let _ = app.resource_event(Event::Lab(lab::Action::Popup(Some(chrome::Popup::Tools))));
    app.resources.lab.full = true;
    app.resource_key(false);
    assert!(app.resources.lab.full && app.resources.lab.popup.is_none());
    app.resource_key(false);
    assert!(!app.resources.lab.full);
    app.resources.lab.invalidate();
    assert!(app.resources.lab.reports.is_empty())
}

#[test]
#[ignore = "Set PULSE_LOCALSEND_APK to LocalSend 1.17.0 Android arm64v8"]
fn localsend_arm64() {
    use std::path::Path;
    let path = PathBuf::from(std::env::var_os("PULSE_LOCALSEND_APK").unwrap());
    let run = |job| reader::run(path.clone(), job, Control::default()).unwrap();
    let mut app = App::new();
    app.page = Page::Resources;
    app.session = None;
    app.apk = path.display().to_string();
    app.resources.lib = Some(Arc::new(run(Job::Load)));
    let lib = app.resources.library().unwrap();
    println!("{} {:?} {:?}", lib.files.len(), lib.tech, lib.frameworks);
    assert!(lib.tech.iter().any(|t| t == "Flutter"));
    assert!(lib.frameworks.contains(&"flutter"));
    let Output::Detail(report) = run(Job::Framework("flutter")) else {
        panic!()
    };
    use iced::{Pixels, Renderer, Size};
    use iced_runtime::{
        UserInterface,
        core::{
            mouse::Cursor,
            renderer::{Headless, Style},
        },
    };
    use pulse_platform::project::repack;
    const LOGO: &str = "assets/flutter_assets/assets/img/logo-128.png";
    const JSON: &str = "assets/flutter_assets/AssetManifest.json";
    const BIN: &str = "assets/flutter_assets/AssetManifest.bin";
    const WEB: &str = "assets/flutter_assets/assets/web/index.html";
    let digest = lib.digest.clone();
    let overview = pulse_platform::project::overview::read(&path).unwrap();
    assert_eq!(overview.package, "org.localsend.localsend_app");
    assert_eq!(overview.label, "LocalSend");
    assert!(
        overview
            .certificate
            .as_ref()
            .or(overview.unverified_fingerprint.as_ref())
            .unwrap()
            .contains("3220c353a73cfbd0c2f3052471c445324cf452bcba26de1c473a52fe5c44e1d6")
    );
    assert!(overview.icon.is_some());
    assert_eq!(overview.flutter.as_ref().unwrap().assets, 29);
    assert_eq!(
        crate::overview_ui::dart_sdk(&path, &overview).as_deref(),
        Some("3.5.4")
    );
    assert_eq!(lib.files.len(), 1022);
    assert!(report.text.contains("3.5.4"));
    let mut renderer = Renderer::new(design::UI, Pixels(16.));
    app.resources.studio.ratio = 34;
    let _ = app.resource_event(Event::Group(11));
    assert!(!app.resources.rows.iter().any(|r| r.0 == LOGO));
    let _ = app.resource_event(Event::Group(9));
    let files: Vec<_> = app.resources.rows.iter().map(|v| v.0.clone()).collect();
    assert_eq!(files.len(), 31);
    assert_eq!(
        files
            .iter()
            .filter(|p| p.starts_with("assets/flutter_assets/"))
            .count(),
        29
    );
    for n in ["libapp.so", "libflutter.so"] {
        assert!(files.contains(&format!("lib/arm64-v8a/{n}")))
    }
    let mut fonts = 0;
    for p in files {
        let _ = app.resource_event(Event::Open(p.clone(), None));
        let id = app.resources.generation;
        let _ = app.resource_event(Event::Ready(
            id,
            Ok(Arc::new(run(Job::File(p.clone(), None)))),
        ));
        let d = app.resources.detail().unwrap();
        let name = Path::new(&p).file_name().unwrap().to_str().unwrap();
        match name {
            "AssetManifest.bin" => assert_eq!(d.doc.as_ref().unwrap().items.len(), 23),
            "AssetManifest.json" => assert_eq!(d.links.len(), 23),
            "FontManifest.json" => assert_eq!(d.links.len(), 10),
            "NOTICES.Z" => assert_eq!(d.doc.as_ref().unwrap().items.len(), 1114),
            "logo.ico" => assert_eq!(d.dimensions, Some((256, 256))),
            "libapp.so" | "libflutter.so" => assert!(d.text.contains(".text")),
            _ if group(4, &p) => {
                fonts += 1;
                assert!(d.png.is_some())
            }
            _ if group(2, &p) => assert!(d.png.is_some()),
            _ => assert!(!d.text.is_empty()),
        }
        println!("Opened {name}");
        let mut ui = UserInterface::build(
            app.resource_view(),
            Size::new(1100., 670.),
            Default::default(),
            &mut renderer,
        );
        let theme = design::theme(false);
        let _ = ui.update(
            &[iced::Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))],
            Cursor::Unavailable,
            &mut renderer,
            &mut iced_runtime::core::clipboard::Null,
            &mut vec![],
        );
        ui.draw(
            &mut renderer,
            &theme,
            &Style {
                text_color: theme.palette().text,
            },
            Cursor::Unavailable,
        );
        let pixels = renderer.screenshot(Size::new(1100, 670), 1., theme.palette().background);
        if matches!(name, "logo-128.png" | "logo.ico" | "AssetManifest.json")
            && let Some(root) = std::env::var_os("PULSE_UI_PREVIEW")
        {
            ::image::save_buffer(
                PathBuf::from(root).join(format!("localsend-{name}.png")),
                &pixels,
                1100,
                670,
                ::image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
    assert_eq!(fonts, 10);
    let Output::Matches(rows, _) = run(Job::Search("logo-128".into())) else {
        panic!()
    };
    assert_eq!(rows.len(), 3);
    for path in [JSON, BIN] {
        let hit = rows.iter().find(|r| r.0 == path).unwrap();
        let Output::Detail(d) = run(Job::File(path.into(), hit.2.clone())) else {
            panic!()
        };
        let item = &d.doc.as_ref().unwrap().items[d.selected.unwrap()];
        assert!(item.links.iter().any(|link| link == LOGO));
    }
    let refs = inspect::run(
        &path,
        inspect::Mode::References(LOGO.trim_start_matches("assets/").into()),
        &Default::default(),
        &Default::default(),
        &Control::default(),
    )
    .unwrap()
    .report
    .unwrap();
    for p in [BIN, JSON] {
        assert!(refs.rows.iter().any(|row| row.0 == p))
    }
    let temp = tempfile::tempdir().unwrap();
    let html = format!(
        "{}\n<!-- resource round trip -->",
        assets::decode(&assets::read(&path, WEB).unwrap()).unwrap()
    );
    let staged = assets::change(
        &path,
        WEB,
        Default::default(),
        assets::Op::Text(html.clone()),
        &digest,
    )
    .unwrap();
    let replacement = temp.path().join("replacement.png");
    ::image::RgbaImage::from_pixel(128, 128, ::image::Rgba([0, 199, 255, 255]))
        .save(&replacement)
        .unwrap();
    let staged = assets::change(
        &path,
        LOGO,
        staged,
        assets::Op::Replace(replacement),
        &digest,
    )
    .unwrap();
    let mut staged = staged;
    for side in [256, 512] {
        let name = format!("assets/flutter_assets/assets/img/logo-{side}.png");
        let replacement = temp.path().join(format!("{side}.png"));
        ::image::RgbaImage::from_fn(side, side, |x, y| {
            if x.abs_diff(side / 2) < side / 12 || y.abs_diff(side / 2) < side / 12 {
                ::image::Rgba([255, 255, 255, 255])
            } else {
                ::image::Rgba([0, 199, 255, 255])
            }
        })
        .save(&replacement)
        .unwrap();
        staged = assets::change(
            &path,
            &name,
            staged,
            assets::Op::Replace(replacement),
            &digest,
        )
        .unwrap();
    }
    const LOG: &str = "assets/flutter_assets/assets/CHANGELOG.md";
    let original = assets::decode(&assets::read(&path, LOG).unwrap()).unwrap();
    let edited = original.replacen("\n\n", "\n\n- PulseAPK 3.3.0 runtime check\n", 1);
    assert_ne!(original, edited);
    let staged = assets::change(
        &path,
        LOG,
        staged,
        assets::Op::Text(edited.clone()),
        &digest,
    )
    .unwrap();
    let target = temp.path().join("rebuilt.apk");
    repack::write(&path, &target, &digest, staged, || true).unwrap();
    assert_eq!(assets::read(&target, LOG).unwrap(), edited.as_bytes());
    if let Some(dir) = std::env::var_os("PULSE_LOCALSEND_OUTPUT") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir(&dir).unwrap();
        let signer = pulse_dex::ApkSigner::ephemeral().unwrap();
        let baseline = temp.path().join("baseline.apk");
        repack::write(&path, &baseline, &digest, Default::default(), || true).unwrap();
        signer.sign(&baseline, dir.join("original.apk")).unwrap();
        signer.sign(&target, dir.join("rebuilt.apk")).unwrap();
        assert!(repack::compatible(&dir.join("original.apk"), &dir.join("rebuilt.apk")).unwrap());
    }
    assert_eq!(assets::read(&target, WEB).unwrap(), html.as_bytes());
    assert_eq!(
        assets::image(&assets::read(&target, LOGO).unwrap())
            .unwrap()
            .to_rgba8()
            .get_pixel(0, 0)
            .0,
        [0, 199, 255, 255]
    );
    for p in [
        JSON,
        BIN,
        "lib/arm64-v8a/libapp.so",
        "lib/arm64-v8a/libflutter.so",
    ] {
        assert_eq!(
            assets::read(&target, p).unwrap(),
            assets::read(&path, p).unwrap()
        )
    }
    assert_eq!(digest, repack::fingerprint(&path).unwrap());
}

#[test]
fn flutter_filter_and_manifest_hits() {
    assert!(group(9, "lib/arm64-v8a/libflutter.so"));
    assert!(group(9, "lib/x86_64/libapp.so"));
    assert!(!group(9, "lib/x86_64/some/libapp.so"));
    assert!(!group(9, "lib/arm64-v8a/libother.so"));
    assert!(group(2, "assets/logo.ICO"));
    assert!(!assets::replaceable("assets/logo.ico"));
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("manifest.apk");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let manifest_path = "assets/flutter_assets/AssetManifest.json";
    let asset = "assets/flutter_assets/assets/hello.txt";
    for (p, b) in [
        ("AndroidManifest.xml", manifest()),
        (asset, b"hello".to_vec()),
        (
            manifest_path,
            br#"{"assets/hello.txt":["assets/hello.txt"]}"#.to_vec(),
        ),
    ] {
        z.start_file(p, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(&b).unwrap();
    }
    z.finish().unwrap();
    let key = Key::Record {
        kind: "asset".into(),
        path: manifest_path.into(),
        id: 0,
    };
    let Output::Detail(d) = reader::run(
        path.clone(),
        Job::File(manifest_path.into(), Some(key)),
        Control::default(),
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(d.selected, Some(0));
    assert_eq!(d.doc.unwrap().items[0].links, [asset]);
    let edited = Arc::new(br#"{"name":["assets/hello.txt"]}"#.to_vec());
    let Output::Detail(d) = reader::run(
        path.clone(),
        Job::Edited(manifest_path.into(), edited),
        Control::default(),
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(d.links, [asset]);
    let report = inspect::run(
        &path,
        inspect::Mode::References(asset.into()),
        &Default::default(),
        &Default::default(),
        &Control::default(),
    )
    .unwrap()
    .report
    .unwrap();
    assert_eq!(report.rows[0].0, manifest_path);
}

#[test]
#[ignore = "PULSE_FLUTTER_RUNTIME with base.apk, demo.ttf asset and new.ttf"]
fn flutter_runtime_assets() {
    use pulse_platform::project::repack;
    let dir = PathBuf::from(std::env::var_os("PULSE_FLUTTER_RUNTIME").unwrap());
    let path = dir.join("base.apk");
    let digest = repack::fingerprint(&path).unwrap();
    let png = dir.join("new.png");
    ::image::RgbaImage::from_pixel(128, 128, ::image::Rgba([0, 188, 222, 255]))
        .save(&png)
        .unwrap();
    let mut edits = Default::default();
    for (p, op) in [
        ("logo.png", assets::Op::Replace(png)),
        ("demo.ttf", assets::Op::Replace(dir.join("new.ttf"))),
        (
            "en.json",
            assets::Op::Text(r#"{"title":"Обновлено"}"#.into()),
        ),
    ] {
        edits = assets::change(
            &path,
            &format!("assets/flutter_assets/{p}"),
            edits,
            op,
            &digest,
        )
        .unwrap();
    }
    let temp = tempfile::tempdir().unwrap();
    let signer = pulse_dex::ApkSigner::ephemeral().unwrap();
    for (name, changes) in [("original.apk", Default::default()), ("rebuilt.apk", edits)] {
        let out = temp.path().join(name);
        repack::write(&path, &out, &digest, changes, || true).unwrap();
        signer.sign(&out, dir.join(name)).unwrap();
    }
    assert!(repack::compatible(&dir.join("original.apk"), &dir.join("rebuilt.apk")).unwrap());
}

pub(crate) async fn send(app: &mut App, task: Task<Msg>) {
    use iced::futures::StreamExt;
    let mut queue = vec![task];
    while let Some(task) = queue.pop() {
        if let Some(mut stream) = iced_runtime::task::into_stream(task) {
            while let Some(v) = stream.next().await {
                if let iced_runtime::Action::Output(m) = v {
                    queue.push(app.update(m))
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires LocalSend 1.17.0 ARM64 in PULSE_LOCALSEND_APK"]
async fn release_explorer_frames() {
    use iced::{Pixels, Renderer, Size};
    use iced_runtime::{
        UserInterface,
        core::{
            mouse::Cursor,
            renderer::{Headless, Style},
        },
    };
    let path = PathBuf::from(std::env::var_os("PULSE_LOCALSEND_APK").unwrap());
    let mut app = App::new();
    app.session = None;
    app.settings.selected_language = "en-US".into();
    let _ = app.update(Msg::Dropped(path));
    let mut renderer = Renderer::new(design::UI, Pixels(16.));
    let theme = design::theme(false);
    for page in [Page::Explore, Page::Resources] {
        let task = app.update(Msg::Page(page));
        send(&mut app, task).await;
        let name = if page == Page::Resources {
            app.resources.studio.ratio = 38;
            app.resources.work.zoom = 96;
            let task = app.resource_event(Event::Filter("assets/flutter_assets/".into()));
            send(&mut app, task).await;
            let task = app.resource_work_event(work::Cmd::Layout(2));
            send(&mut app, task).await;
            assert!(app.resources.studio.thumbnails.len() >= 6);
            let task = app.resource_event(Event::Open(
                "assets/flutter_assets/assets/img/logo-512.png".into(),
                None,
            ));
            send(&mut app, task).await;
            assert!(app.resources.detail().unwrap().png.is_some());
            "gallery"
        } else {
            assert!(app.explorer.resource_inputs().is_some());
            "class-tree"
        };
        for (width, height, percent) in [(1360, 840, 100), (1440, 900, 125), (1536, 960, 150)] {
            let scale = percent as f32 / 100.;
            let size = Size::new(width as f32 / scale, height as f32 / scale);
            let _ = app.update(Msg::WindowWidth(size.width));
            // A fresh headless widget tree has no stored scroll position.
            // Replay the same reveal operation used by the Packages tab.
            use crate::explorer::browser::{Action, Tab};
            use iced::futures::StreamExt;
            let reveal = (page == Page::Explore).then(|| app.browse(Action::Tab(Tab::Packages)));
            let mut ui = UserInterface::build(app.view(), size, Default::default(), &mut renderer);
            if let Some(mut stream) = reveal.and_then(iced_runtime::task::into_stream) {
                while let Some(action) = stream.next().await {
                    if let iced_runtime::Action::Widget(mut op) = action {
                        ui.operate(&renderer, op.as_mut());
                    }
                }
            }
            let _ = ui.update(
                &[iced::Event::Window(iced::window::Event::RedrawRequested(
                    std::time::Instant::now(),
                ))],
                Cursor::Unavailable,
                &mut renderer,
                &mut iced_runtime::core::clipboard::Null,
                &mut vec![],
            );
            ui.draw(
                &mut renderer,
                &theme,
                &Style {
                    text_color: theme.palette().text,
                },
                Cursor::Unavailable,
            );
            let pixels =
                renderer.screenshot(Size::new(width, height), scale, theme.palette().background);
            assert_eq!(pixels.len(), (width * height * 4) as usize);
            if let Some(dir) = std::env::var_os("PULSE_UI_PREVIEW") {
                ::image::save_buffer(
                    PathBuf::from(dir).join(format!("{name}-{percent}.png")),
                    &pixels,
                    width,
                    height,
                    ::image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn fdroid_metadata_is_a_zip_key() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    for (i, name) in [
        "META-INF/org.fdroid.fdroid.libs:download.kotlin_module",
        "META-INF/../a:b.kotlin_module",
        "assets/a:stream",
        "C:/test",
    ]
    .iter()
    .enumerate()
    {
        let path = dir.path().join(format!("test{i}.apk"));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (key, data) in [("AndroidManifest.xml", manifest()), (*name, vec![1, 2, 3])] {
            z.start_file(key, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(&data).unwrap();
        }
        z.finish().unwrap();
        let result = reader::run(path, Job::Load, Control::default());
        if i == 0 {
            result.unwrap();
        } else {
            assert!(result.is_err(), "{name}");
        }
    }
}

#[test]
#[ignore = "PULSE_FDROID_APK points to F-Droid 2.0.3"]
fn fdroid_explorer_and_sign() {
    use pulse_platform::project::repack;
    let path = PathBuf::from(std::env::var_os("PULSE_FDROID_APK").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("copy.apk");
    let signed = dir.path().join("signed.apk");
    reader::run(path.clone(), Job::Load, Control::default()).unwrap();
    repack::write(
        &path,
        &output,
        &repack::fingerprint(&path).unwrap(),
        Default::default(),
        || true,
    )
    .unwrap();
    pulse_dex::ApkSigner::ephemeral()
        .unwrap()
        .sign(&output, &signed)
        .unwrap();
    reader::run(signed.clone(), Job::Load, Control::default()).unwrap();
    for suffix in ["download", "index"] {
        let name = format!("META-INF/org.fdroid.fdroid.libs:{suffix}.kotlin_module");
        reader::run(
            path.clone(),
            Job::File(name.clone(), None),
            Control::default(),
        )
        .unwrap();
        assert_eq!(
            assets::read(&path, &name).unwrap(),
            assets::read(&signed, &name).unwrap()
        );
    }
}

#[test]
fn broken_apk_has_readable_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.apk");
    std::fs::write(&path, b"not a zip").unwrap();
    let Err(e) = reader::run(path, Job::Load, Control::default()) else {
        panic!("accepted invalid APK")
    };
    assert_eq!(
        crate::i18n::archive_error(0, &e).as_deref(),
        Some(crate::i18n::label(0, "ZipDamaged")),
        "{e}"
    );
}
