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

#[test]
fn folders_filters_and_bookmarks() {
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
fn manifest() -> Vec<u8> {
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
