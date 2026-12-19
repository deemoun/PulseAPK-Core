use super::*;
fn request(path: &Path, mode: Mode) -> Request {
    let lib = Arc::new(reader::run(path.to_owned(), Job::Load, Control::default()).unwrap());
    let Output::Library(l) = &*lib else { panic!() };
    Request {
        page: 0,
        progress: Default::default(),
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
        &AtomicU64::default(),
    )
    .unwrap();
    assert_eq!(assets::read(&out, p).unwrap(), b"hello everyone");
    assert!(
        export(
            &path,
            &changes,
            &["../x".to_owned()].into(),
            &d.path().join("bad.zip"),
            &Control::default(),
            &AtomicU64::default()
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
    let original = app.resources.work.report.clone();
    for (width, height) in [(900, 620), (360, 510), (1120, 720)] {
        for i in 0..original.sections.len() + 8 {
            app.resources.work.mode = Some(Flutter);
            app.resources.work.report = original.clone();
            if i >= original.sections.len() {
                let name = format!("{ROOT}assets/img/logo-128.png");
                let mode = [
                    Gallery,
                    Families,
                    Transform,
                    Compatibility,
                    Manifest,
                    AssetTree,
                    Inventory,
                    Optimize,
                ][i - original.sections.len()];
                let mut req = request(&path, mode);
                req.p = name.clone();
                req.find.clear();
                req.value.clear();
                if mode == Families {
                    req.find = "PulseAPK Aa 123".into()
                }
                app.resources.work.mode = Some(mode);
                app.resources.work.report = Arc::new(req.run(None).unwrap());
            }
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
        external: Some(Arc::new(tmp.into_temp_path())),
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
    dispatch(
        &mut app,
        Event::Work(Cmd::Exclude("assets/flutter_assets/assets/a.txt".into())),
    )
    .await;
    dispatch(&mut app, Event::Work(Cmd::Apply)).await;
    assert_eq!(app.resources.studio.changes.len(), 3);
    assert!(
        !app.resources
            .studio
            .changes
            .contains_key("assets/flutter_assets/assets/a.txt")
    );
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

#[test]
fn translations_nested_escapes_and_metadata() {
    let json = r#"{"a/b":{"t~":[0,"hello"],"@hint":"skip"},"@note":{"a":"skip"}}"#;
    let mut cells = assets::fields("en.arb", json);
    assert_eq!(cells.len(), 1);
    let c = &mut cells[0];
    assert_eq!(c.name, "a~1b/t~0/1");
    c.text = "привет".into();
    let out: serde_json::Value =
        serde_json::from_str(&assets::update_field(json, c).unwrap()).unwrap();
    assert_eq!(out["a/b"]["t~"][1], "привет");
    assert_eq!(out["@note"]["a"], "skip");
}
#[test]
fn translation_transfer_and_compare() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    for ext in ["csv", "json"] {
        let file = root.path().join(format!("out.{ext}"));
        request(&apk, TranslationsOut)
            .run(Some(file.clone()))
            .unwrap();
        let raw = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, raw.replace("world", "bonjour")).unwrap();
        let edits = request(&apk, TranslationsIn)
            .run(Some(file.clone()))
            .unwrap()
            .changes
            .unwrap();
        assert_eq!(edits.len(), 2);
        assert!(
            edits
                .values()
                .all(|v| std::str::from_utf8(v).unwrap().contains("bonjour"))
        );
        std::fs::write(&file, raw.replace("title", "missing")).unwrap();
        assert!(request(&apk, TranslationsIn).run(Some(file)).is_err());
    }
    let mut req = request(&apk, TranslateTable);
    req.find.clear();
    req.value.clear();
    let table = req.run(None).unwrap().table;
    assert_eq!(table[1], ["title", "world", "world"]);
}
#[test]
fn raster_transform_and_gallery() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    let mut req = request(&apk, Transform);
    req.p = format!("{ROOT}icon.png");
    req.find = "8x5 90 ↔ ↕".into();
    req.value = "1,2,8,6".into();
    let result = req.run(None).unwrap();
    let img = assets::image(&result.changes.unwrap()[&format!("{ROOT}icon.png")]).unwrap();
    assert_eq!((img.width(), img.height()), (5, 8));
    let gallery = request(&apk, Gallery).run(None).unwrap();
    assert_eq!(gallery.thumbs.len(), 2);
    assert!(render::live("foo.svg", "<svg xmlns='http://www.w3.org/2000/svg'/>").is_some());
    assert!(render::live("foo.svg", "<svg><image href='file:///a'/></svg>").is_none());
    assert!(render::live("shape.xml", "<shape/>").is_some())
}
#[test]
fn differences_include_both_sides() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    let mut req = request(&apk, Diff);
    req.edits
        .insert(format!("{ROOT}assets/a.txt"), Arc::new(b"current".to_vec()));
    let diff = req.run(Some(apk)).unwrap();
    assert!(
        diff.rows
            .iter()
            .any(|(_, v)| v.starts_with('-') && v.contains("current"))
    );
    assert!(
        diff.rows
            .iter()
            .any(|(_, v)| v.starts_with('+') && v.contains("hello world"))
    );
}
#[test]
fn streamed_cross_boundary_match_and_cancel() {
    let mut buf = vec![0; 65535];
    buf.extend_from_slice("мир".as_bytes());
    let stop = Control::default();
    assert!(extra::contains(buf.as_slice(), "мир", &stop).unwrap());
    stop.cancel();
    assert!(extra::contains(buf.as_slice(), "мир", &stop).is_err());
}
#[test]
fn restored_history_is_bound_to_apk() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    let digest = pulse_platform::project::repack::fingerprint(&apk).unwrap();
    let key = format!("{ROOT}assets/a.txt");
    let mut edits = Changes::new();
    for text in ["first", "second"] {
        let job = Job::Modify(
            key.clone(),
            assets::Op::Text(text.into()),
            edits,
            digest.clone(),
            Some(root.path().to_owned()),
        );
        let Output::Changed(next) = reader::run(apk.clone(), job, Control::default()).unwrap()
        else {
            panic!()
        };
        edits = next;
    }
    let Output::Library(lib) =
        reader::run(apk, Job::Resume(root.path().to_owned()), Control::default()).unwrap()
    else {
        panic!()
    };
    assert_eq!(lib.restored[&key].as_slice(), b"second");
    assert_eq!(lib.revisions[0][&key].as_slice(), b"first");
    assert!(lib.revisions[1].is_empty());
}
#[test]
fn replace_over_512_members() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    let mut zip =
        zip::ZipWriter::new_append(File::options().read(true).write(true).open(&apk).unwrap())
            .unwrap();
    for n in 0..520 {
        zip.start_file(
            format!("assets/batch-{n}.txt"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"world").unwrap()
    }
    zip.finish().unwrap();
    let req = request(&apk, Replace);
    let progress = req.progress.clone();
    assert_eq!(req.run(None).unwrap().changes.unwrap().len(), 524);
    assert!(progress.load(Ordering::Relaxed) > 520)
}
#[test]
#[ignore = "requires PULSE_LOCALSEND_APK"]
fn real_flutter_editors() {
    let apk = PathBuf::from(std::env::var_os("PULSE_LOCALSEND_APK").unwrap());
    let mut req = request(&apk, Font);
    let Output::Library(l) = req.lib.as_ref() else {
        panic!()
    };
    req.p = l
        .files
        .iter()
        .find(|f| f.path.ends_with(".ttf"))
        .unwrap()
        .path
        .clone();
    let mut inspector = req.clone();
    inspector.mode = FontInfo;
    assert!(
        inspector
            .run(None)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.1.contains("Unicode"))
    );
    req.value = "44".into();
    assert_eq!(req.run(None).unwrap().images.len(), 1);
    let tmp = tempfile::tempdir().unwrap();
    let mut preview = request(&apk, Dropped);
    preview.p = format!("{ROOT}packages/yaru/assets/fonts/Ubuntu-R.ttf");
    let font = assets::read(
        &apk,
        &format!("{ROOT}packages/yaru/assets/fonts/Ubuntu-B.ttf"),
    )
    .unwrap();
    let replacement = tmp.path().join("font.ttf");
    std::fs::write(&replacement, &font).unwrap();
    let result = preview.run(Some(replacement)).unwrap();
    assert_eq!(result.images.len(), 2);
    assert_eq!(
        result.changes.unwrap().values().next().unwrap().as_ref(),
        &font
    );
    let runtime = request(&apk, Compatibility).run(None).unwrap();
    assert!(
        runtime
            .rows
            .iter()
            .any(|(_, v)| v.starts_with("ABI · arm64-v8a"))
    );
    assert!(
        runtime
            .rows
            .iter()
            .any(|(_, v)| v.contains("librhttp.so") && v.contains("4096"))
    );
    let info = request(&apk, Flutter).run(None).unwrap();
    assert!(info.rows.iter().any(|(_, v)| v.contains("NOTICES")));
    assert!(info.rows.iter().any(|(_, v)| v.contains("Ubuntu")));
    assert!(!request(&apk, Gallery).run(None).unwrap().thumbs.is_empty());
}
#[test]
#[ignore = "writes a temporary 513 MiB archive"]
fn streaming_large_archive() {
    let root = tempfile::tempdir().unwrap();
    let path = if let Some(p) = std::env::var_os("PULSE_STRESS_APK") {
        PathBuf::from(p)
    } else {
        let path = sample(root.path());
        let mut z =
            zip::ZipWriter::new_append(File::options().read(true).write(true).open(&path).unwrap())
                .unwrap();
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        z.start_file("assets/stress.bin", opts).unwrap();
        let buf = vec![42; 1 << 20];
        for _ in 0..513 {
            z.write_all(&buf).unwrap();
        }
        z.start_file("assets/after.txt", opts).unwrap();
        z.write_all(b"world").unwrap();
        z.finish().unwrap();
        path
    };
    let dest = root.path().join("out.zip");
    let mut req = request(&path, Export);
    req.selected.insert("assets/stress.bin".into());
    req.run(Some(dest.clone())).unwrap();
    let mut z = zip::ZipArchive::new(File::open(dest).unwrap()).unwrap();
    let mut f = z.by_name("assets/stress.bin").unwrap();
    assert!(std::io::copy(&mut f, &mut std::io::sink()).unwrap() > 512 << 20);
    let r = request(&path, Replace).run(None).unwrap();
    assert!(r.rows.iter().any(|(p, _)| p == "assets/after.txt"));
}

#[test]
fn range_selection_and_session_filters() {
    let mut app = App::new();
    app.resources.rows = ["a", "dir/", "b", "c"]
        .map(|p| (p.into(), p.into(), None))
        .to_vec();
    let _ = app.resource_work_event(Cmd::Select("a".into()));
    let _ = app.resource_work_event(Cmd::Range("c".into()));
    assert_eq!(
        app.resources.work.selected,
        ["a", "b", "c"].map(String::from).into()
    );
    app.resources
        .studio
        .changes
        .insert("b".into(), Arc::new(vec![1]));
    let _ = app.resource_work_event(Cmd::Filter(2));
    assert_eq!(app.resources.rows.len(), 1);
    assert_eq!(app.resources.rows[0].0, "b");
    assert!(
        render::live(
            "res/values/colors.xml",
            r#"<resources><color name="test">#123456</color></resources>"#
        )
        .is_some()
    );
}
#[test]
fn explicit_engine_metadata_and_font_map() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    let mut edits = Changes::new();
    let p = format!("{ROOT}FontManifest.json");
    edits.insert(
        p.clone(),
        Arc::new(
            br#"[{"family":"Example","fonts":[{"asset":"a.ttf","style":"italic","weight":700}]}]"#
                .to_vec(),
        ),
    );
    let mut out = Report::default();
    bundle::fonts(&apk, &edits, &[p].into(), &mut out).unwrap();
    assert!(out.rows.iter().any(|r| r.1.contains("⚠ 700 italic")));
    let mut zip =
        zip::ZipWriter::new_append(File::options().read(true).write(true).open(&apk).unwrap())
            .unwrap();
    zip.start_file(
        format!("{ROOT}flutter.version.json"),
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"{"engineRevision":"f6344b75dcf861d8bf1f1322780b8811f982e31a"}"#)
        .unwrap();
    zip.finish().unwrap();
    let info = request(&apk, Flutter).run(None).unwrap();
    assert!(info.rows.iter().any(|(_, label)| label.contains("3.22.0")));
}

#[test]
#[ignore = "requires PULSE_STRESS_APK and PULSE_UNITY_STRESS"]
fn large_single_and_nested() {
    let path = PathBuf::from(std::env::var_os("PULSE_STRESS_APK").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("large.bin");
    reader::run(
        path,
        Job::Save("assets/stress.bin".into(), dest.clone(), None),
        Control::default(),
    )
    .unwrap();
    assert_eq!(dest.metadata().unwrap().len(), 513 << 20);
    let unity = PathBuf::from(std::env::var_os("PULSE_UNITY_STRESS").unwrap());
    let job = Job::File("assets/bin/Data/data.unity3d!/level0".into(), None);
    let Output::Detail(d) = reader::run(unity, job, Control::default()).unwrap() else {
        panic!()
    };
    assert!(d.doc.is_some() || !d.text.is_empty())
}

#[test]
fn filters_folder_and_archive_paths() {
    let dir = tempfile::tempdir().unwrap();
    let apk = sample(dir.path());
    assert!(finish::matches_filter(
        "path:flutter ext:png size:>1kb size:<3mb",
        "assets/flutter_assets/Icon.PNG",
        2048
    ));
    assert!(!finish::matches_filter("size:<10", "a", 10));
    let mut q = request(&apk, SaveTree);
    q.find = format!("{ROOT}assets/");
    q.edits
        .insert(format!("{ROOT}assets/a.txt"), Arc::new(b"edited".to_vec()));
    q.run(Some(dir.path().into())).unwrap();
    let folder = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .find(|v| v.path().is_dir())
        .unwrap();
    assert_eq!(
        std::fs::read(folder.path().join(format!("{ROOT}assets/a.txt"))).unwrap(),
        b"edited"
    );
    let mut q = request(&apk, SaveTree);
    q.selected.insert("../outside".into());
    assert!(q.run(Some(dir.path().into())).is_err());
}
#[test]
fn hex_stream_and_drag_crop() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    let mut q = request(&apk, ByteSearch);
    let mut data = vec![0; 65535];
    data.extend_from_slice(b"hello");
    q.p = format!("{ROOT}assets/a.txt");
    q.edits.insert(q.p.clone(), Arc::new(data));
    q.find = "68 65 6C 6C".into();
    let result = q.run(None).unwrap();
    assert_eq!(result.rows.len(), 1);
    assert!(result.rows[0].1.contains("0000FFFF"));
    let mut app = App::new();
    app.resources.work.mode = Some(Transform);
    app.resources.work.report = Arc::new(Report {
        dims: (200, 100),
        ..Default::default()
    });
    for c in [
        Cmd::Pointer(iced::Point::new(0.75, 0.75)),
        Cmd::Drag(true),
        Cmd::Pointer(iced::Point::new(0.25, 0.25)),
        Cmd::Drag(false),
    ] {
        let _ = app.resource_work_event(c);
    }
    assert_eq!(app.resources.work.replacement, "50,25,100,50")
}
#[test]
fn review_does_not_remove_excluded_files() {
    let mut app = App::new();
    app.resources
        .studio
        .changes
        .insert("a".into(), Arc::new(vec![1]));
    app.resources
        .studio
        .changes
        .insert("b".into(), Arc::new(vec![2]));
    let _ = app.resource_work_event(Cmd::Show(Review));
    assert_eq!(app.resources.work.report.rows.len(), 2);
    let _ = app.resource_work_event(Cmd::Exclude("a".into()));
    app.resources
        .set_build_exclusions(app.resources.work.excluded.clone());
    app.resources
        .build_summary(Path::new("in.apk"), Path::new("out.apk"), false, 0);
    assert_eq!(app.resources.studio.changes.len(), 2);
    assert!(app.resources.work.report.rows.iter().all(|(p, _)| p != "a"))
}
#[test]
fn locale_matrix_and_config_exclusion() {
    let root = tempfile::tempdir().unwrap();
    let apk = sample(root.path());
    let mut zip =
        zip::ZipWriter::new_append(File::options().read(true).write(true).open(&apk).unwrap())
            .unwrap();
    for file in ["config.json", "fr.json", "de.json"] {
        zip.start_file(
            format!("{ROOT}assets/{file}"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(br#"{"title":"test","greeting":"Hi {name}"}"#)
            .unwrap();
    }
    zip.finish().unwrap();
    let mut q = request(&apk, TranslateTable);
    q.find.clear();
    q.value.clear();
    let result = q.run(None).unwrap();
    let target = format!("{ROOT}assets/en.json");
    let j = result.table[0].iter().position(|v| v == &target).unwrap();
    assert_eq!(result.coverage[j - 1], (1, 2));
    assert!(result.gaps.contains(&(1, j)));
    let fill = |s: &str| {
        assets::change(
            &apk,
            "",
            Default::default(),
            assets::Op::Translation {
                target: target.clone(),
                reference: format!("{ROOT}assets/fr.json"),
                key: "greeting".into(),
                value: s.into(),
            },
            "",
        )
    };
    assert!(fill("Hi").is_err());
    let changes = fill("Hello {name}").unwrap();
    let v: serde_json::Value = serde_json::from_slice(&changes[&target]).unwrap();
    assert_eq!(v["greeting"], "Hello {name}");
    assert_eq!(v["count"], 2);
    let mut work = Work {
        mode: Some(TranslateTable),
        report: Arc::new(result.clone()),
        filling: Some((1, j, "Hello {name}".into())),
        ..Default::default()
    };
    work.cell_saved();
    assert_eq!(work.report.coverage[j - 1], (2, 2));
    assert!(!work.report.gaps.contains(&(1, j)));
    assert_eq!(result.table[0].len(), 5);
    assert!(result.table[0].iter().all(|p| !p.contains("config")));
    assert!(result.table.iter().any(|r| r.iter().any(|v| v == "⚠ —")));
    assert!(
        assets::change(
            &apk,
            &format!("{ROOT}assets/fr.json"),
            Default::default(),
            assets::Op::Text(r#"{"greeting":"Hi {other}"}"#.into()),
            ""
        )
        .is_err()
    )
}

#[test]
fn nested_locales_and_non_string_conflicts() {
    use serde_json::json;
    let template = json!({"a/b":{"~x":"Hi %s"}});
    let mut empty = json!({});
    locales::fill(&mut empty, &template, "a~1b/~0x", "Hey %s").unwrap();
    assert_eq!(empty["a/b"]["~x"], "Hey %s");
    assert!(locales::fill(&mut empty, &template, "a~1b/~0x", "Overwrite %s").is_err());
    assert!(locales::fill(&mut json!({"a/b":42}), &template, "a~1b/~0x", "Hi %s").is_err());
    let mut blank = json!({"a/b":{"~x":" "}});
    locales::fill(&mut blank, &template, "a~1b/~0x", "Привет %s").unwrap();
}
#[test]
fn manifest_folding_and_reverse_usage() {
    let mut out = Report::default();
    let key = format!("{ROOT}img/logo.png");
    let variant = format!("{ROOT}img/2.0x/logo.png");
    let names = BTreeSet::from([key.clone(), variant.clone(), JSON.into()]);
    bundle::asset_tree(
        BTreeMap::from([(key.clone(), BTreeSet::from([variant.clone()]))]),
        &names,
        &Control::default(),
        &AtomicU64::default(),
        &mut out,
    )
    .unwrap();
    assert_eq!(out.visible(0, out.rows.len(), &BTreeSet::new()), [0, 1]);
    assert_eq!(
        out.visible(0, out.rows.len(), &BTreeSet::from([1, 2])),
        [0, 1, 2, 3]
    );
    assert_eq!(out.uses[&variant], [key]);
}
#[test]
fn layout_modes_keep_selection() {
    let mut app = App::new();
    app.session = None;
    app.resources.selected = "assets/image.png".into();
    for (idx, group) in [(2, 2), (1, 1), (0, 0)] {
        let _ = app.resource_work_event(Cmd::Layout(idx));
        assert_eq!(app.resources.group, group);
        assert_eq!(app.resources.studio.grid, idx == 2);
        assert_eq!(app.resources.selected, "assets/image.png");
    }
    let _ = app.resource_work_event(Cmd::Fold(2));
    assert_eq!(app.resources.work.collapsed, 2);
}

#[test]
fn export_matches_and_changes_tree() {
    let temp = tempfile::tempdir().unwrap();
    let apk = sample(temp.path());
    let mut app = App::new();
    app.session = None;
    app.resources.lib = Some(request(&apk, Export).lib);
    for cmd in [
        Cmd::Show(Export),
        Cmd::Bulk(2),
        Cmd::Find("ext:PNG path:2.0x size:>1b".into()),
        Cmd::MatchFiles,
    ] {
        let _ = app.resource_work_event(cmd);
    }
    assert_eq!(
        app.resources.work.selected,
        BTreeSet::from([format!("{ROOT}2.0x/icon.png")])
    );
    let mut req = request(&apk, Export);
    req.selected = app.resources.work.selected.clone();
    let dest = temp.path().join("out.zip");
    req.run(Some(dest.clone())).unwrap();
    assert_eq!(
        zip::ZipArchive::new(File::open(dest).unwrap())
            .unwrap()
            .len(),
        1
    );
    let s = &mut app.resources;
    s.close_tool();
    s.studio
        .changes
        .insert("assets/sub/a.txt".into(), Arc::new(vec![]));
    s.work.filter = 1;
    s.list();
    assert_eq!(s.rows[0].0, "assets/");
    s.studio
        .expanded
        .extend(["assets/".into(), "assets/sub/".into()]);
    s.list();
    assert_eq!(s.rows.len(), 3);
    assert_eq!(s.rows[2].0, "assets/sub/a.txt");
}
#[test]
fn preflight_reports_all_and_keeps_links() {
    let temp = tempfile::tempdir().unwrap();
    let apk = sample(temp.path());
    let edits = Changes::from([
        (
            JSON.into(),
            Arc::new(br#"{"a":["a.png","b.png"]}"#.to_vec()),
        ),
        ("assets/broken.xml".into(), Arc::new(b"<open>".to_vec())),
    ]);
    let issues = inspect::diagnostics(&apk, &edits).unwrap();
    assert_eq!(issues.len(), 3);
    let mut s = State::default();
    s.show_issues(&issues);
    assert_eq!(s.detail().unwrap().report.as_ref().unwrap().rows.len(), 3);
    assert!(s.rows.iter().any(|v| v.0 == JSON));
}
#[test]
fn compare_apks_images_and_drop_text() {
    let temp = tempfile::tempdir().unwrap();
    let apk = sample(temp.path());
    let mut compare = request(&apk, Compare);
    compare.p = format!("{ROOT}icon.png");
    compare.edits.insert(
        compare.p.clone(),
        Arc::new(assets::read(&apk, &format!("{ROOT}2.0x/icon.png")).unwrap()),
    );
    let report = compare.run(Some(apk.clone())).unwrap();
    assert_eq!(report.images.len(), 2);
    assert!(report.rows[0].1.starts_with("20 × 20"));
    assert!(report.rows[1].1.starts_with("10 × 10"));
    let mut req = request(&apk, Dropped);
    req.p = format!("{ROOT}assets/a.txt");
    let file = temp.path().join("change.txt");
    std::fs::write(&file, "replacement").unwrap();
    let report = req.run(Some(file)).unwrap();
    assert!(
        report
            .rows
            .iter()
            .any(|(_, v)| v.starts_with('+') && v.contains("replacement"))
    );
}
#[test]
fn recent_files_follow_successful_opens() {
    let mut app = App::new();
    app.session = None;
    for (id, path) in ["a", "b", "a"].into_iter().enumerate() {
        app.resources.selected = path.into();
        app.resources.pending = Some((id as u64, Control::default()));
        let _ = app.resource_event(Event::Ready(
            id as u64,
            Ok(Arc::new(Output::Detail(Detail::default()))),
        ));
    }
    let mut state = State::default();
    state.restore(app.resources.snapshot());
    state.work.filter = 4;
    state.list();
    assert_eq!(
        state.rows.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
}

#[test]
fn content_and_folder_preview_use_staged_files() {
    let tmp = tempfile::tempdir().unwrap();
    let apk = sample(tmp.path());
    let name = format!("{ROOT}assets/a.txt");
    let file = tmp.path().join(&name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "hello\nnew world").unwrap();
    let preview = request(&apk, FolderReplace)
        .run(Some(tmp.path().into()))
        .unwrap();
    assert_eq!(preview.rows.len(), 1);
    assert_eq!(assets::read(&apk, &name).unwrap(), b"hello world");
    let mut q = request(&apk, Content);
    q.edits = preview.changes.unwrap();
    q.find = "new world".into();
    let found = q.run(None).unwrap();
    assert_eq!(found.rows[0].0, name);
    assert_eq!(found.hits[&0], 1);
}
#[test]
fn flutter_densities_properties_and_integrity() {
    let tmp = tempfile::tempdir().unwrap();
    let apk = sample(tmp.path());
    let mut q = request(&apk, Densities);
    q.p = format!("{ROOT}2.0x/icon.png");
    assert_eq!(q.clone().run(None).unwrap().thumbs.len(), 2);
    q.mode = ImageInfo;
    assert!(
        q.run(None)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.1.contains("ZIP"))
    );
    let health = request(&apk, Compatibility).run(None).unwrap();
    assert!(health.rows.iter().any(|r| r.1.contains("missing.png")));
    assert!(health.rows.iter().any(|r| r.1.contains("≡")));
}
#[test]
fn workspace_timeline_and_view_round_trip() {
    let mut s = State::default();
    s.filter = "ext:png".into();
    s.lab.zoom = 175;
    s.lab.offset = 37;
    s.text_y = 167.;
    s.work.filter = 4;
    s.inspector = 277;
    s.work.pinned = true;
    let mut edits = Changes::default();
    edits.insert("a".into(), Arc::new(vec![1]));
    s.studio.commit(edits.clone());
    let mut next = edits.clone();
    next.insert("b".into(), Arc::new(vec![2]));
    s.studio.commit(next);
    assert_eq!(s.studio.at_step(0), Some(edits));
    assert!(s.studio.at_step(1).unwrap().is_empty());
    let mut restored = State::default();
    restored.restore(serde_json::from_slice(&serde_json::to_vec(&s.snapshot()).unwrap()).unwrap());
    assert_eq!(restored.filter, "ext:png");
    assert_eq!(restored.inspector, 277);
    assert_eq!(restored.text_y, 167.);
    assert_eq!(restored.work.filter, 4);
    assert!(restored.work.pinned);
    assert_eq!(restored.resume_view, Some((37, 175, 0)));
}
#[test]
fn flutter_fill_and_compare_only_missing_translations() {
    let tmp = tempfile::tempdir().unwrap();
    let apk = sample(tmp.path());
    let baseline = tmp.path().join("before.apk");
    std::fs::copy(&apk, &baseline).unwrap();
    let mut zip =
        zip::ZipWriter::new_append(File::options().read(true).write(true).open(&apk).unwrap())
            .unwrap();
    for name in ["fr.json", "config.json"] {
        zip.start_file(
            format!("{ROOT}assets/{name}"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(br#"{"other":"Bonjour","title":""}"#).unwrap();
    }
    zip.finish().unwrap();
    let mut q = request(&apk, FillMissing);
    q.p = format!("{ROOT}assets/en.json");
    let changes = q.run(None).unwrap().changes.unwrap();
    assert_eq!(changes.len(), 1);
    let fr = format!("{ROOT}assets/fr.json");
    let json: serde_json::Value = serde_json::from_slice(&changes[&fr]).unwrap();
    assert_eq!(json["title"], "world");
    assert_eq!(json["other"], "Bonjour");
    let mut diff = request(&apk, TranslationDiff);
    diff.edits = changes;
    assert!(
        diff.run(Some(apk.clone()))
            .unwrap()
            .rows
            .iter()
            .any(|r| r.1.starts_with('Δ') && r.1.contains("title"))
    );
    let mut manifest = request(&apk, AssetDiff);
    manifest
        .edits
        .insert(JSON.into(), Arc::new(br#"{"added":["added"]}"#.to_vec()));
    assert!(
        manifest
            .run(Some(baseline))
            .unwrap()
            .rows
            .iter()
            .any(|r| r.1.contains("added"))
    );
}

#[test]
fn arrows_bookmark_delete_and_sign_toggle() {
    use iced::keyboard::{Key, key::Named};
    let mut app = App::new();
    app.page = Page::Resources;
    app.resources.group = 8;
    for path in ["assets/a.txt", "assets/b.txt"] {
        app.resources.rows.push((path.into(), path.into(), None));
        app.resources.marks.insert(path.into());
    }
    let key = |k| Event::Keyboard(Key::Named(k));
    let _ = app.resource_event(key(Named::ArrowDown));
    assert_eq!(app.resources.cursor, Some(0));
    let _ = app.resource_event(key(Named::ArrowDown));
    assert_eq!(app.resources.cursor, Some(1));
    let _ = app.resource_event(key(Named::ArrowUp));
    let _ = app.resource_event(key(Named::Delete));
    assert!(app.resources.marks.contains("assets/b.txt"));
    assert!(!app.resources.marks.contains("assets/a.txt"));
    for sign in [false, true] {
        let _ = app.update(Msg::SignBuild(sign));
        assert_eq!(app.settings.sign_apk, sign);
    }
}

#[test]
#[ignore = "PULSE_RC_APKS contains localsend.apk, obtainium.apk and ente.apk"]
fn rc_flutter_roundtrip() {
    use pulse_platform::project::repack;
    let dir = PathBuf::from(std::env::var_os("PULSE_RC_APKS").unwrap());
    let signer = pulse_dex::ApkSigner::ephemeral().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    for (name, file) in [
        ("localsend", "img/logo-128.png"),
        ("obtainium", "graphics/icon.png"),
        ("ente", "2.0x/onboarding-1.png"),
    ] {
        let path = dir.join(format!("{name}.apk"));
        let asset = format!("{ROOT}assets/{file}");
        let old = assets::read(&path, &asset).unwrap();
        let mut image = assets::image(&old).unwrap();
        image.invert();
        let input = tmp.path().join("new.png");
        image.save(&input).unwrap();
        let mut q = request(&path, Variants);
        q.p = asset.clone();
        let changes = q.run(Some(input)).unwrap().changes.unwrap();
        assert_ne!(changes[&asset].as_slice(), old);
        let digest = repack::fingerprint(&path).unwrap();
        let output = tmp.path().join(format!("{name}.apk"));
        repack::write(&path, &output, &digest, changes.clone(), || true).unwrap();
        let signed = tmp.path().join(format!("{name}-signed.apk"));
        signer.sign(&output, &signed).unwrap();
        for (p, bytes) in &changes {
            assert_eq!(
                assets::read(&signed, p).unwrap().as_slice(),
                bytes.as_slice()
            );
        }
        assert_eq!(digest, repack::fingerprint(&path).unwrap());
        if let Some(dir) = std::env::var_os("PULSE_RC_OUTPUT") {
            let mut out =
                std::fs::File::create_new(PathBuf::from(dir).join(format!("{name}-signed.apk")))
                    .unwrap();
            std::io::copy(&mut std::fs::File::open(&signed).unwrap(), &mut out).unwrap();
        }
        println!("{name}: {} verified", changes.len());
    }
}

#[test]
fn rc_reports_and_regex_preview() {
    let tmp = tempfile::tempdir().unwrap();
    let apk = sample(tmp.path());
    for (value, delta) in [("hello world", 0), ("HELLO world", 1)] {
        let mut q = request(&apk, FlutterDelta);
        q.edits.insert(
            format!("{ROOT}assets/a.txt"),
            Arc::new(value.as_bytes().to_vec()),
        );
        let report = q.run(Some(apk.clone())).unwrap();
        assert_eq!(report.cards[0], format!("+ 0   Δ {delta}   − 0"));
    }
    for mode in [Inventory, AssetTree, Links, FlutterDelta, Optimize] {
        let mut q = request(&apk, mode);
        q.p = format!("{ROOT}icon.png");
        let report = q.run(Some(apk.clone())).unwrap();
        if mode == FlutterDelta {
            assert_eq!(report.cards[0], "+ 0   Δ 0   − 0")
        } else if mode != Links {
            assert!(!report.rows.is_empty(), "{mode:?}");
        }
        if mode == AssetTree {
            assert!(!report.branches.is_empty());
            assert!(report.rows.iter().any(|r| r.0.ends_with("/icon.png")))
        }
    }
    let mut q = request(&apk, Replace);
    q.source = "regex".into();
    q.find = r"(wo)rld".into();
    q.value = "$1!".into();
    let report = q.clone().run(None).unwrap();
    let file = format!("{ROOT}assets/a.txt");
    assert_eq!(report.changes.unwrap()[&file].as_slice(), b"hello wo!");
    assert!(report.previews[&file][0].contains("world → wo!"));
    q.find = "[".into();
    assert!(q.run(None).is_err());
}
#[test]
fn rc_search_streams_across_blocks_and_result_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let apk = sample(tmp.path());
    let mut q = request(&apk, Content);
    q.find = "Мир".into();
    q.edits.insert(
        format!("{ROOT}assets/a.txt"),
        Arc::new("Привет Мир".as_bytes().to_vec()),
    );
    assert_eq!(q.clone().run(None).unwrap().rows.len(), 1);
    q.find = "match".into();
    let mut source = ".".repeat(5 * 1024 * 1024 - 2);
    source.push_str(&"match\n".repeat(10037));
    q.edits
        .insert(format!("{ROOT}assets/a.txt"), Arc::new(source.into_bytes()));
    let page = q.clone().run(None).unwrap();
    assert_eq!(page.rows.len(), PAGE);
    assert!(page.more);
    assert_eq!(page.hits[&0], 0);
    q.page = 10000;
    let last = q.run(None).unwrap();
    assert_eq!(last.hits[&0], 10000);
    assert_eq!(last.rows.len(), 37);
    assert!(!last.more);
}
#[test]
fn rc_icu_each_branch_needs_its_own_other_and_xml_color_roundtrip() {
    let valid = "{n, plural, one {One} other {{gender, select, other {Many}}}}";
    locales::verify(valid, valid).unwrap();
    assert!(locales::verify(valid, "{n, plural, one {{gender, select, other {Many}}}}").is_err());
    let src =
        r##"<resources><color name="primary">#abc</color><item value="#00112233"/></resources>"##;
    let mut cells = assets::fields("res/values/colors.xml", src);
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[0].text, "#FFAABBCC");
    cells[0].text = "#FF001122".into();
    assert!(
        assets::update_field(src, &cells[0])
            .unwrap()
            .contains(">#FF001122</color>")
    );
}

#[test]
fn fdroid_exports_keep_zip_names_and_escape_disk_names() {
    let dir = tempfile::tempdir().unwrap();
    let apk = dir.path().join("sample.apk");
    let key = "META-INF/org.fdroid.fdroid.libs:index.kotlin_module";
    let mut zip = zip::ZipWriter::new(File::create(&apk).unwrap());
    for (p, b) in [
        ("AndroidManifest.xml", super::super::tests::manifest()),
        (key, b"module".to_vec()),
    ] {
        zip.start_file(p, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&b).unwrap();
    }
    zip.finish().unwrap();
    let mut q = request(&apk, SaveTree);
    q.selected.insert(key.to_string());
    let out = dir.path().join("export.zip");
    export(
        &apk,
        &q.edits,
        &q.selected,
        &out,
        &q.stop,
        &AtomicU64::default(),
    )
    .unwrap();
    assert_eq!(assets::read(&out, key).unwrap(), b"module");
    q.run(Some(dir.path().into())).unwrap();
    let root = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .find(|v| v.path().is_dir())
        .unwrap()
        .path();
    assert_eq!(
        std::fs::read(root.join(key.replace(':', "%3A"))).unwrap(),
        b"module"
    );
}
