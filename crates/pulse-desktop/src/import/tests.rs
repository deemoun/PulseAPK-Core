use super::*;
use crate::resources::tests::{manifest, send};
use std::{
    fs,
    io::{Cursor, Write},
};
fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        zip.start_file(
            *name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
#[test]
fn layouts_and_no_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let apk = pack(&[("AndroidManifest.xml", &manifest())]);
    let stop = AtomicBool::new(false);
    for name in ["test.APKX", "test.xapk", "test.apks", "test.apkm"] {
        let path = dir.join(name);
        assert!(bundle(&path));
        let bytes = pack(&[
            ("Android/obb/test/main.obb", b"skip"),
            ("config.en.apk", &apk),
            ("splits/base-master.apk", &apk),
            ("universal.APK", &apk),
            ("manifest.json", b"{}"),
        ]);
        fs::write(&path, &bytes).unwrap();
        let items = archive::scan(&path).unwrap();
        assert_eq!(
            items.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
            [
                "universal.APK",
                "splits/base-master.apk",
                "config.en.apk",
                "Android/obb/test/main.obb"
            ]
        );
        let out = archive::extract(&path, &items[1], dir, &stop).unwrap();
        assert_eq!(fs::read(&out).unwrap(), apk);
        fs::write(&out, b"keep").unwrap();
        let next = archive::extract(&path, &items[1], dir, &stop).unwrap();
        assert_ne!(next, out);
        assert_eq!(fs::read(&out).unwrap(), b"keep");
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(!dir.join("Android").exists());
    }
    assert!(!bundle(Path::new("main.apk")));
    assert!(!bundle(Path::new("unrelated.zip")));
    let path = dir.join("standalone.apKx");
    fs::write(&path, &apk).unwrap();
    let items = archive::scan(&path).unwrap();
    let out = archive::extract(&path, &items[0], dir, &stop).unwrap();
    assert_eq!(fs::read(out).unwrap(), apk);
}
#[test]
fn rejects_bad_archives_without_leaving_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("bundle.apks");
    for bytes in [
        vec![1],
        pack(&[("toc.pb", b"x")]),
        pack(&[("../test.apk", b"x")]),
        pack(&[("base.apk", b"x"), ("BASE.apk", b"y")]),
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(archive::scan(&path).is_err());
    }
    for bytes in [
        vec![1],
        pack(&[("classes.dex", b"invalid")]),
        pack(&[("AndroidManifest.xml", b"invalid")]),
    ] {
        fs::write(&path, pack(&[("base.apk", &bytes)])).unwrap();
        let item = archive::scan(&path).unwrap().remove(0);
        assert_eq!(
            archive::extract(&path, &item, dir, &AtomicBool::new(true)),
            Err("Cancelled")
        );
        assert_eq!(
            archive::extract(&path, &item, dir, &AtomicBool::new(false)),
            Err("BundleInvalid")
        );
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }
}
#[tokio::test]
async fn cancel_keeps_shared_selection_and_ignores_stale_messages() {
    let mut app = App::new();
    app.apk = "previous.apk".into();
    let task = app.update(Msg::Dropped("first.apkx".into()));
    let _ = app.update(Msg::Import(Event::Cancel));
    let newer = app.update(Msg::Edit(Field::Apk, "other.apkm".into()));
    send(&mut app, task).await;
    assert!(app.import.as_ref().unwrap().error.is_none());
    send(&mut app, newer).await;
    assert!(app.import.as_ref().unwrap().error.is_some());
    let _ = app.update(Msg::Import(Event::Cancel));
    assert_eq!(app.apk, "previous.apk");
}
#[tokio::test]
#[ignore = "PULSE_FDROID_APK points to F-Droid 2.0.3"]
async fn real_apkx_import_and_session() {
    let dir = tempfile::tempdir().unwrap();
    let apk = fs::read(std::env::var_os("PULSE_FDROID_APK").unwrap()).unwrap();
    let path = dir.path().join("F-Droid.apkx");
    fs::write(
        &path,
        pack(&[("base.apk", &apk), ("config.fr.apk", b"not selected")]),
    )
    .unwrap();
    let mut app = App::new();
    app.session = Some(dir.path().to_owned());
    let task = app.update(Msg::Dropped(path.clone()));
    send(&mut app, task).await;
    let _ = app.update(Msg::Import(Event::Filter("BASE".into())));
    for (locale, _) in i18n::LANGUAGES {
        app.settings.selected_language = locale.into();
        let mut view = app.view();
        let mut tree = iced::advanced::widget::Tree::new(view.as_widget());
        let bounds = iced::Size::new(960., 600.);
        let renderer = iced::Renderer::new(design::UI, iced::Pixels(16.));
        let layout = view.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &iced::advanced::layout::Limits::new(iced::Size::ZERO, bounds),
        );
        assert_eq!(layout.size(), bounds);
    }
    let state = app.import.as_ref().unwrap();
    let token = state.token.clone();
    let entry = &state.parts.as_ref().unwrap()[0];
    assert_eq!(entry.name, "base.apk");
    let output = archive::extract(&path, entry, dir.path(), &token).unwrap();
    assert_eq!(output.file_name().unwrap(), "APK-F-Droid-base.apk");
    assert_eq!(fs::read(&output).unwrap(), apk);
    let task = app.update(Msg::Import(Event::Done(token, Ok(Some(output.clone())))));
    send(&mut app, task).await;
    assert_eq!(
        app.overview
            .result
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .data
            .package,
        "org.fdroid.fdroid"
    );
    assert_eq!(app.apk, output.to_string_lossy());
    let task = app.update(Msg::Page(Page::Resources));
    send(&mut app, task).await;
    assert!(app.resources.import_loaded());
    app.checkpoint().unwrap();
    let mut next = App::new();
    let _ = next.restore(dir.path().to_owned());
    assert_eq!(next.apk, app.apk);
}

#[test]
fn jvm_and_dex_malformed_data() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("bad.jar");
    fs::write(&p, pack(&[("a.class", b"bad")])).unwrap();
    let entries = archive::scan(&p).unwrap();
    assert_eq!(catalog::preview(&p, &entries[0], false), Err("BadArchive"));
    let dex = tmp.path().join("bad.dex");
    fs::write(&dex, b"dex").unwrap();
    assert!(archive::scan(&dex).is_err());
}

#[test]
fn profile_matches_one_abi_and_nearest_density() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("app.apks");
    fs::write(
        &p,
        pack(&[
            ("splits/base-master.apk", b"base"),
            ("splits/base-xxhdpi.apk", b"a"),
            ("splits/base-ar.apk", b"ar"),
            ("splits/base-hdpi.apk", b"b"),
            ("splits/base-arm64_v8a.apk", b"c"),
            ("splits/base-en.apk", b"en"),
            ("splits/base-x86.apk", b"d"),
        ]),
    )
    .unwrap();
    let parts = archive::scan(&p).unwrap();
    let selected = operations::suggest(&parts, ("arm64-v8a,x86".into(), "en-US".into(), 492));
    assert_eq!(
        selected
            .into_iter()
            .map(|i| parts[i].name.as_str())
            .collect::<Vec<_>>(),
        [
            "splits/base-master.apk",
            "splits/base-arm64_v8a.apk",
            "splits/base-en.apk",
            "splits/base-xxhdpi.apk"
        ]
    );
}

#[tokio::test]
#[ignore = "PULSE_SPLIT_DIR with bundletool 1.18.3, Google AAB and APKS, AndroidX monitor and DEX"]
async fn real_formats() {
    let dir = PathBuf::from(std::env::var_os("PULSE_SPLIT_DIR").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let stop = AtomicBool::new(false);
    for aab in [
        "install-time-permanent-modules.aab",
        "watch-face-from-tool.aab",
    ] {
        let src = dir.join(aab);
        let entries = archive::scan(&src).unwrap();
        assert!(
            entries
                .iter()
                .any(|e| e.name == "base/manifest/AndroidManifest.xml")
        );
        let out = operations::universal(
            &src,
            &dir.join("bundletool.jar"),
            dir_java().to_str().unwrap(),
            tmp.path(),
            &stop,
        )
        .await
        .unwrap();
        assert!(
            !pulse_platform::project::splits::identity(&out)
                .unwrap()
                .package
                .is_empty()
        );
    }
    let aar = dir.join("monitor.aar");
    let rows = archive::scan(&aar).unwrap();
    let jar = catalog::export(
        &aar,
        rows.iter().find(|r| r.name == "classes.jar").unwrap(),
        tmp.path(),
        &stop,
        false,
    )
    .unwrap();
    assert_eq!(
        fs::read(&jar).unwrap(),
        fs::read(dir.join("monitor.jar")).unwrap()
    );
    let classes = archive::scan(&jar).unwrap();
    assert!(
        classes
            .iter()
            .filter(|e| e.name.ends_with(".class"))
            .all(|e| catalog::preview(&jar, e, false)
                .unwrap()
                .contains("Methods"))
    );
    let dex = dir.join("classes.dex");
    let classes = archive::scan(&dex).unwrap();
    assert!(!classes.is_empty());
    assert!(
        catalog::preview(&dex, &classes[0], false)
            .unwrap()
            .contains(".class")
    );
    assert!(
        !catalog::preview(&dex, &classes[0], true)
            .unwrap()
            .is_empty()
    );
    let src = dir.join("sample.apks");
    let entries = archive::scan(&src).unwrap();
    let (details, ids) = operations::inspect(
        &src,
        &entries,
        Some((("arm64-v8a".into(), "en-US".into(), 480), 35)),
        &stop,
    )
    .unwrap();
    println!("{details}");
    let selected = ids
        .into_iter()
        .map(|i| entries[i].clone())
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 3);
    let out = operations::merge(&src, &selected, tmp.path(), &stop).unwrap();
    assert!(pulse_platform::project::overview::read(&out).unwrap().dex > 0);
    assert!(operations::merge(&src, &selected, tmp.path(), &stop).is_err());
    if std::env::var_os("PULSE_TEST_MERGE_SIGN").is_some() {
        let result = jobs::merge_signed(
            src.clone(),
            selected.clone(),
            tmp.path().to_owned(),
            Settings {
                use_uber_signer: false,
                use_uber_debug_key: false,
                ..Default::default()
            },
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .unwrap();
        pulse_platform::project::audit::verify(&result, true).unwrap();
        println!("Merge and sign verified");
    }
    let signed = tmp.path().join("checked.apk");
    pulse_dex::ApkSigner::ephemeral()
        .unwrap()
        .sign(&out, &signed)
        .unwrap();
    pulse_platform::project::audit::verify(&signed, true).unwrap();
    if let Some(target) = std::env::var_os("PULSE_SIGNED_MERGE") {
        let target = PathBuf::from(target);
        assert!(!target.exists());
        pulse_dex::ApkSigner::ephemeral()
            .unwrap()
            .sign(out, target)
            .unwrap();
    }
}
#[cfg(test)]
fn dir_java() -> PathBuf {
    PathBuf::from(std::env::var_os("JAVA_HOME").unwrap()).join(if cfg!(windows) {
        "bin/java.exe"
    } else {
        "bin/java"
    })
}

#[test]
#[ignore = "PULSE_FDROID_APK points to F-Droid 2.0.3"]
fn real_xapk_roundtrip() {
    use std::io::Read;
    let src = PathBuf::from(std::env::var_os("PULSE_FDROID_APK").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let apk = fs::read(&src).unwrap();
    let obb = pack(&[("data/strings.txt", b"expansion data")]);
    let inner = "Android/obb/org.fdroid.fdroid/main.1.org.fdroid.fdroid.obb";
    let path = dir.join("F-Droid.xapk");
    let meta =
        serde_json::json!({"package_name":"org.fdroid.fdroid","total_size":apk.len()+obb.len()})
            .to_string();
    fs::write(
        &path,
        pack(&[
            ("org.fdroid.fdroid.apk", &apk),
            (inner, &obb),
            ("manifest.json", meta.as_bytes()),
        ]),
    )
    .unwrap();
    let stop = AtomicBool::new(false);
    let e = &archive::scan(&path).unwrap()[0];
    let mut changed = zip::ZipWriter::new(std::fs::File::create(dir.join("new.apk")).unwrap());
    let mut original = zip::ZipArchive::new(Cursor::new(&apk)).unwrap();
    for i in 0..original.len() {
        changed
            .raw_copy_file(original.by_index(i).unwrap())
            .unwrap()
    }
    changed
        .start_file(
            "assets/sample.txt",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    changed.write_all(b"example").unwrap();
    drop(changed.finish().unwrap());
    let out = operations::repack(&path, e, &dir.join("new.apk"), dir, &stop).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    let mut b = Vec::new();
    z.by_name(inner).unwrap().read_to_end(&mut b).unwrap();
    assert_eq!(b, obb);
    assert_eq!(
        serde_json::from_reader::<_, serde_json::Value>(z.by_name("manifest.json").unwrap())
            .unwrap()["total_size"],
        fs::metadata(dir.join("new.apk")).unwrap().len() + obb.len() as u64
    );
    let expansion = dir.join("main.obb");
    fs::write(&expansion, b).unwrap();
    let items = archive::scan(&expansion).unwrap();
    assert_eq!(
        catalog::preview(&expansion, &items[0], false).unwrap(),
        "expansion data"
    );
    let saved = archive::extract(&out, &archive::scan(&out).unwrap()[0], dir, &stop).unwrap();
    assert_eq!(
        fs::read(saved).unwrap(),
        fs::read(dir.join("new.apk")).unwrap()
    );
}

#[tokio::test]
async fn nested_jar_and_obb_return_to_filtered_parent() {
    let dir = tempfile::tempdir().unwrap();
    for (outer, inner) in [("demo.aar", "classes.jar"), ("demo.xapk", "main.obb")] {
        let path = dir.path().join(outer);
        let zipped = pack(&[("assets/demo.txt", b"archive data")]);
        fs::write(
            &path,
            pack(&[(inner, &zipped), ("base.apk", b"unselected")]),
        )
        .unwrap();
        let mut app = App::new();
        let task = app.update(Msg::Dropped(path.clone()));
        send(&mut app, task).await;
        let _ = app.update(Msg::Import(Event::Filter(inner.into())));
        let index = app
            .import
            .as_ref()
            .unwrap()
            .parts
            .as_ref()
            .unwrap()
            .iter()
            .position(|e| e.name == inner)
            .unwrap();
        let task = app.update(Msg::Import(Event::Run(Op::Nested(index))));
        send(&mut app, task).await;
        let temp = app.import.as_ref().unwrap().path.clone();
        assert_ne!(temp, path);
        let task = app.update(Msg::Import(Event::Run(Op::Preview(0, false))));
        send(&mut app, task).await;
        assert_eq!(
            app.import.as_ref().unwrap().preview.as_ref().unwrap().2,
            "archive data"
        );
        for _ in 0..2 {
            let _ = app.update(Msg::Import(Event::Back));
        }
        let state = app.import.as_ref().unwrap();
        assert_eq!(state.path, path);
        assert_eq!(state.filter, inner);
        assert!(!temp.exists());
    }
}

#[test]
#[ignore = "PULSE_STRESS_LIST lists 20 distinct APK paths"]
fn stress_twenty() {
    use pulse_platform::project::{explore::Index, splits};
    let list = fs::read_to_string(std::env::var_os("PULSE_STRESS_LIST").unwrap()).unwrap();
    let mut packages = BTreeSet::new();
    let stop = AtomicBool::new(false);
    for (i, line) in list.lines().enumerate() {
        let start = std::time::Instant::now();
        let input = Path::new(line);
        let part = splits::identity(input).unwrap();
        assert!(packages.insert(part.package.clone()));
        let dir = tempfile::tempdir().unwrap();
        let ext = ["apk", "xapk", "apkx", "apkm", "apks"][i % 5];
        let index = Index::open(input).unwrap();
        let count = index.classes.len();
        assert!(count > 0);
        index.source(0).unwrap();
        if ext != "apk" {
            let path = dir.path().join(format!("sample.{ext}"));
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            zip.start_file(
                "renamed.apk",
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
            std::io::copy(&mut fs::File::open(input).unwrap(), &mut zip).unwrap();
            zip.finish().unwrap();
            let entries = archive::scan(&path).unwrap();
            assert!(
                operations::inspect(&path, &entries, None, &stop)
                    .unwrap()
                    .0
                    .contains(&part.package)
            );
            let out = operations::repack(&path, &entries[0], input, dir.path(), &stop).unwrap();
            let extracted =
                archive::extract(&out, &archive::scan(&out).unwrap()[0], dir.path(), &stop)
                    .unwrap();
            assert_eq!(splits::identity(&extracted).unwrap(), part);
            assert_eq!(
                pulse_platform::project::repack::fingerprint(input).unwrap(),
                pulse_platform::project::repack::fingerprint(&extracted).unwrap()
            );
        }
        println!(
            "CORPUS {} {} {} {}",
            part.package,
            ext,
            count,
            start.elapsed().as_millis()
        );
    }
    assert_eq!(packages.len(), 20);
}

#[tokio::test]
#[ignore = "Requires a disposable PULSE_INSTALL_EMULATOR and signed Google sample set"]
async fn isolated_xapk() {
    use pulse_platform::device;
    let serial = std::env::var("PULSE_INSTALL_EMULATOR").unwrap();
    assert!(serial.starts_with("emulator-"));
    let root = PathBuf::from(std::env::var_os("PULSE_SPLIT_DIR").unwrap());
    let settings = Settings {
        is_device_tools_enabled: true,
        adb_path: std::env::var("PULSE_ADB").unwrap(),
        ..Default::default()
    };
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("demo.xapk");
    let files = [
        "base",
        "en",
        "xxhdpi",
        "assets",
        "assets-xxhdpi",
        "java",
        "java-xxhdpi",
    ]
    .map(|s| fs::read(root.join(format!("{s}.apk"))).unwrap());
    let names = (0..files.len())
        .map(|i| format!("part-{i}.apk"))
        .collect::<Vec<_>>();
    let mut list = names
        .iter()
        .zip(&files)
        .map(|(n, data)| (n.as_str(), data.as_slice()))
        .collect::<Vec<_>>();
    let obb = "main.1.com.google.android.samples.dynamicfeatures.ondemand.obb";
    list.push((obb, b"PulseAPK expansion test"));
    fs::write(&file, pack(&list)).unwrap();
    let parts = Arc::new(archive::scan(&file).unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let (_, matched) = operations::inspect(
        &file,
        &parts,
        Some((("arm64-v8a".into(), "en-US".into(), 480), 35)),
        &stop,
    )
    .unwrap();
    assert_eq!(matched.len(), 3);
    let work = jobs::Work {
        file,
        parts,
        selected: (0..7).collect(),
        serial: serial.clone(),
        settings: settings.clone(),
        stop,
    };
    assert!(matches!(
        work.run(Op::Install).await.unwrap(),
        Outcome::Installed
    ));
    let out = std::process::Command::new(settings.adb_path)
        .args([
            "-s",
            &serial,
            "exec-out",
            "cat",
            &format!(
                "/sdcard/Android/obb/com.google.android.samples.dynamicfeatures.ondemand/{obb}"
            ),
        ])
        .output()
        .unwrap();
    assert_eq!(out.stdout, b"PulseAPK expansion test");
    assert!(!device::obb_name("dev.test", "main.1.dev.other.obb"));
}

#[test]
#[ignore = "PULSE_VENDOR_LIST lists unencrypted third-party split containers"]
fn vendor_archives() {
    let list = fs::read_to_string(std::env::var_os("PULSE_VENDOR_LIST").unwrap()).unwrap();
    let stop = AtomicBool::new(false);
    let mut failed = vec![];
    for path in list.lines().map(Path::new) {
        let check = || -> Result<(), &'static str> {
            let parts = archive::scan(path)?;
            let details = operations::inspect(path, &parts, None, &stop)?.0;
            println!(
                "SCAN {} {}",
                path.display(),
                details.lines().next().unwrap()
            );
            let (_, ids) = operations::inspect(
                path,
                &parts,
                Some((("arm64-v8a,armeabi-v7a".into(), "en-US".into(), 480), 37)),
                &stop,
            )?;
            println!("MATCH {} {}", path.display(), ids.len());
            Ok(())
        };
        if let Err(e) = check() {
            println!("FAILED {} {e}", path.display());
            failed.push(path);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[tokio::test]
#[ignore = "PULSE_ARCHIVE and PULSE_UI_PREVIEW for local release screenshots"]
async fn rc_build_frames() {
    use iced::{Pixels, Renderer, Size};
    use iced_runtime::{
        UserInterface,
        core::{
            mouse::Cursor,
            renderer::{Headless, Style},
        },
    };
    let folder = PathBuf::from(std::env::var_os("PULSE_UI_PREVIEW").unwrap());
    let archive = PathBuf::from(std::env::var_os("PULSE_ARCHIVE").unwrap());
    let mut app = App::new();
    app.session = None;
    app.settings = Settings {
        dex_mode: pulse_core::DexMode::Auto,
        ..Default::default()
    };
    app.page = Tool(Job::Build);
    let dir = folder.join("Calculator");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("AndroidManifest.xml"),
        "<manifest package=\"com.example.calculator\"/>",
    )
    .unwrap();
    app.project = dir.display().to_string();
    app.name = "Calculator.apk".into();
    let mut renderer = Renderer::new(design::UI, Pixels(16.));
    let theme = design::selected(&app.settings.theme_mode);
    for name in ["build", "archives"] {
        if name == "archives" {
            app.page = Tool(Job::Decode);
            app.project.clear();
            let task = app.open_bundle(archive.clone());
            send(&mut app, task).await;
            let state = app.import.as_mut().unwrap();
            let entries = state.parts.as_ref().unwrap();
            let (_, selected) = operations::inspect(
                &archive,
                entries,
                Some((("arm64-v8a".into(), "en-US".into(), 480), 35)),
                &state.token,
            )
            .unwrap();
            state.selected = selected;
            assert_eq!(app.recent_apks.first().unwrap(), archive.to_str().unwrap());
        }
        for (locale, _) in i18n::LANGUAGES {
            app.settings.selected_language = locale.into();
            for (w, h) in [(1024, 600), (1360, 840)] {
                let _ = app.update(Msg::WindowWidth(w as f32));
                let size = Size::new(w as f32, h as f32);
                let mut ui =
                    UserInterface::build(app.view(), size, Default::default(), &mut renderer);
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
                let pixels = renderer.screenshot(Size::new(w, h), 1., theme.palette().background);
                assert_eq!(pixels.len(), (w * h * 4) as usize);
                ::image::save_buffer(
                    folder.join(format!("{name}-{locale}-{w}.png")),
                    &pixels,
                    w,
                    h,
                    ::image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
    }
}
