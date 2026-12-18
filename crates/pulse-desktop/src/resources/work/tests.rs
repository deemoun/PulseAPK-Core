use super::*;
fn request(path: &Path, mode: Mode) -> Request {
    let lib = Arc::new(reader::run(path.to_owned(), Job::Load, Control::default()).unwrap());
    let Output::Library(l) = &*lib else { panic!() };
    Request {
        mode,
        path: path.to_owned(),
        lib: lib.clone(),
        p: String::new(),
        digest: l.digest.clone(),
        edits: Default::default(),
        find: "world".into(),
        value: "everyone".into(),
        external: Default::default(),
        source: String::new(),
        selected: Default::default(),
        stop: Default::default(),
    }
}
fn sample(dir: &Path) -> PathBuf {
    let path = dir.join("sample.apk");
    let mut z = zip::ZipWriter::new(File::create(&path).unwrap());
    let mut add = |p: &str, b: &[u8]| {
        z.start_file(p, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b).unwrap();
    };
    add("AndroidManifest.xml", &super::super::tests::manifest());
    add("assets/flutter_assets/assets/a.txt", b"hello world");
    add("assets/flutter_assets/assets/b.txt", b"hello world");
    add(
        "assets/flutter_assets/assets/app.arb",
        br#"{"title":"world","@title":{"note":"metadata"}}"#,
    );
    add(
        "assets/flutter_assets/assets/en.json",
        br#"{"title":"world","count":2}"#,
    );
    add(
        JSON,
        br#"{"icon.png":["icon.png","2.0x/icon.png","missing.png"]}"#,
    );
    for (name, side) in [("icon.png", 10), ("2.0x/icon.png", 20)] {
        let mut buf = std::io::Cursor::new(vec![]);
        ::image::RgbaImage::new(side, side)
            .write_to(&mut buf, ::image::ImageFormat::Png)
            .unwrap();
        add(&format!("{ROOT}{name}"), &buf.into_inner());
    }
    z.finish().unwrap();
    path
}
#[test]
fn batch_preview_export_duplicates_and_locales() {
    let d = tempfile::tempdir().unwrap();
    let path = sample(d.path());
    let r = request(&path, Replace).run(None).unwrap();
    let changes = r.changes.unwrap();
    assert_eq!(changes.len(), 4);
    let p = "assets/flutter_assets/assets/a.txt";
    assert_eq!(changes[p].as_slice(), b"hello everyone");
    assert_eq!(assets::read(&path, p).unwrap(), b"hello world");
    assert_eq!(request(&path, Locales).run(None).unwrap().rows.len(), 2);
    assert!(
        request(&path, Duplicates)
            .run(None)
            .unwrap()
            .rows
            .iter()
            .any(|v| v.0 == p)
    );
    assert!(
        request(&path, Unused)
            .run(None)
            .unwrap()
            .rows
            .iter()
            .any(|v| v.0 == p)
    );
    let out = d.path().join("saved.zip");
    export(
        &path,
        &changes,
        &[p.to_owned()].into(),
        &out,
        &Control::default(),
    )
    .unwrap();
    assert_eq!(assets::read(&out, p).unwrap(), b"hello everyone");
    assert!(
        export(
            &path,
            &changes,
            &["../x".to_owned()].into(),
            &d.path().join("bad.zip"),
            &Control::default()
        )
        .is_err()
    );
    let req = request(&path, Replace);
    req.stop.cancel();
    assert!(req.run(None).is_err());
    let mut req = request(&path, Replace);
    req.value = "\"".into();
    assert!(req.run(None).is_err());
}
#[test]
fn variants_and_compare_keep_dimensions() {
    let d = tempfile::tempdir().unwrap();
    let path = sample(d.path());
    let file = d.path().join("replacement.png");
    ::image::RgbaImage::from_pixel(12, 12, ::image::Rgba([10, 20, 30, 255]))
        .save(&file)
        .unwrap();
    let mut req = request(&path, Variants);
    req.p = format!("{ROOT}2.0x/icon.png");
    let changes = req.run(Some(file)).unwrap().changes.unwrap();
    assert_eq!(changes.len(), 2);
    for (p, b) in &changes {
        assert_eq!(
            assets::image(b).unwrap().width(),
            if p.contains("2.0x") { 20 } else { 10 }
        )
    }
    let mut req = request(&path, Compare);
    req.p = format!("{ROOT}icon.png");
    req.edits = changes;
    assert_eq!(req.run(None).unwrap().images.len(), 2);
    assert!(
        request(&path, Manifest)
            .run(None)
            .unwrap()
            .rows
            .iter()
            .any(|v| v.1.contains("missing.png"))
    );
}
#[test]
fn file_history_is_isolated_and_stale_jobs_are_ignored() {
    let mut s = State::default();
    let mut map = Changes::new();
    map.insert("a".into(), Arc::new(vec![1]));
    s.studio.commit(map.clone());
    map.insert("b".into(), Arc::new(vec![2]));
    s.studio.commit(map);
    assert_eq!(s.studio.versions("a").count(), 1);
    let mut app = App::new();
    app.resources = s;
    app.resources.work.mode = Some(History);
    let _ = app.resource_work_event(Cmd::Done(99, Err("stale".into())));
    assert!(app.resources.notice.is_empty());
}
#[test]
#[ignore = "requires PULSE_RESOURCE_APKS"]
fn flutter_reports_corpus() {
    let root = PathBuf::from(std::env::var_os("PULSE_RESOURCE_APKS").unwrap());
    for name in [
        "flutter.apk",
        "debug.apk",
        "LocalSend-1.17.0-android-arm64v8.apk",
        "large-flutter.apk",
    ] {
        let path = root.join(name);
        let t = std::time::Instant::now();
        let result = request(&path, Flutter).run(None).unwrap();
        println!(
            "{name}  {} MiB  {} rows  {:?}  partial={}",
            path.metadata().unwrap().len() >> 20,
            result.rows.len(),
            t.elapsed(),
            result.partial
        );
        assert!(!result.rows.is_empty());
        let manifest = request(&path, Manifest).run(None).unwrap();
        println!(
            "{} manifest rows {}",
            manifest.rows.len(),
            manifest.rows[0].1
        );
        assert!(
            manifest
                .rows
                .iter()
                .any(|r| r.0.ends_with(".otf") || r.0.ends_with(".png"))
        );
        if name.starts_with("LocalSend") {
            assert!(result.rows.iter().any(|r| r.1.contains("3.5.4")));
            assert!(
                result
                    .rows
                    .iter()
                    .any(|r| r.1.contains("connectivity_plus"))
            );
            assert!(manifest.rows.iter().any(|r| r.0.ends_with("logo-128.png")));
        }
    }
}

#[test]
#[ignore = "requires PULSE_LOCALSEND_APK"]
fn dashboard_layout() {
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
    app.page = Page::Resources;
    app.session = None;
    app.apk = path.display().to_string();
    let req = request(&path, Flutter);
    app.resources.lib = Some(req.lib.clone());
    app.resources.work.mode = Some(Flutter);
    app.resources.work.report = Arc::new(req.run(None).unwrap());
    let mut renderer = Renderer::new(design::UI, Pixels(16.));
    let theme = design::theme(false);
    for (width, height) in [(900, 620), (360, 510)] {
        for i in 0..4 {
            app.resources.work.section = i;
            let mut ui = UserInterface::build(
                app.resource_view(),
                Size::new(width as f32, height as f32),
                Default::default(),
                &mut renderer,
            );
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
                renderer.screenshot(Size::new(width, height), 1., theme.palette().background);
            assert_eq!(pixels.len(), (width * height * 4) as usize);
            if let Some(root) = std::env::var_os("PULSE_UI_PREVIEW") {
                ::image::save_buffer(
                    PathBuf::from(root).join(format!("dashboard-{width}-{i}.png")),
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
fn external_and_drop_preview_keep_original_untouched() {
    let root = tempfile::tempdir().unwrap();
    let path = sample(root.path());
    let name = "assets/flutter_assets/assets/a.txt";
    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    tmp.write_all(b"edited").unwrap();
    let mut req = request(&path, Dropped);
    req.p = name.into();
    let preview = req.run(Some(tmp.path().to_owned())).unwrap();
    assert_eq!(preview.changes.unwrap()[name].as_slice(), b"edited");
    let mut req = request(&path, External);
    req.p = name.into();
    req.source = "hello world".into();
    req.external = Arc::new(Report {
        external: Some(tmp.into_temp_path()),
        ..Report::default()
    });
    let report = req.run(None).unwrap();
    assert_eq!(report.changes.unwrap()[name].as_slice(), b"edited");
    assert_eq!(assets::read(&path, name).unwrap(), b"hello world");
    let mut req = request(&path, Replace);
    req.digest.clear();
    assert!(req.run(None).is_err());
}
#[test]
fn invalid_flutter_manifest_blocks_build() {
    let root = tempfile::tempdir().unwrap();
    let path = sample(root.path());
    let mut edits = Changes::new();
    edits.insert(
        JSON.into(),
        Arc::new(br#"{"test":["not-present"]}"#.to_vec()),
    );
    assert!(
        inspect::validate_edits(&path, &edits)
            .unwrap_err()
            .contains("not-present")
    );
    edits.insert(
        JSON.into(),
        Arc::new(br#"{"icon.png":["icon.png"]}"#.to_vec()),
    );
    inspect::validate_edits(&path, &edits).unwrap();
}
#[tokio::test]
async fn workspace_preview_apply_then_undo() {
    use iced::futures::StreamExt;
    async fn dispatch(app: &mut App, event: Event) {
        let mut tasks = vec![app.resource_event(event)];
        while let Some(task) = tasks.pop() {
            if let Some(mut stream) = iced_runtime::task::into_stream(task) {
                while let Some(event) = stream.next().await {
                    if let iced_runtime::Action::Output(Msg::Resource(e)) = event {
                        tasks.push(app.resource_event(e))
                    }
                }
            }
        }
    }
    let root = tempfile::tempdir().unwrap();
    let path = sample(root.path());
    let mut app = App::new();
    app.session = None;
    app.page = Page::Resources;
    app.apk = path.display().to_string();
    app.resources.lib = Some(request(&path, Replace).lib);
    for c in [
        Cmd::Show(Replace),
        Cmd::Find("world".into()),
        Cmd::Value("there".into()),
        Cmd::Run,
    ] {
        dispatch(&mut app, Event::Work(c)).await;
    }
    assert!(!app.resources.changed());
    dispatch(&mut app, Event::Work(Cmd::Apply)).await;
    assert_eq!(app.resources.studio.changes.len(), 4);
    dispatch(&mut app, Event::Studio(Action::Undo)).await;
    assert!(!app.resources.changed());
    let name = "assets/flutter_assets/assets/en.json".to_string();
    dispatch(
        &mut app,
        Event::Work(Cmd::Translate(name.clone(), "title".into())),
    )
    .await;
    assert_eq!(app.resources.selected, name);
    assert_eq!(
        app.resources.studio.editor.as_ref().unwrap().text(),
        "world"
    );
}
