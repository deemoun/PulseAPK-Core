// SPDX-License-Identifier: GPL-3.0-only
use std::{fs, path::Path, process::Command};

fn run(mode: &str, src: &Path, dest: &Path, strict: bool) -> bool {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pulse-dex"));
    command
        .arg(mode)
        .arg(src)
        .arg(dest)
        .env_remove("PULSE_DEX_STRICT");
    if strict {
        command.env("PULSE_DEX_STRICT", "1");
    }
    command.status().unwrap().success()
}

#[test]
fn ordered_parallel_roundtrip() {
    let root = std::env::temp_dir().join(format!(
        "pulse-dex-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let input = root.join("source");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("dex-version"), b"dex\n037\0").unwrap();
    for i in (0..48).rev() {
        fs::write(input.join(format!("{i:06}.smali")), format!(
            ".class public Lorg/pulse/Test{i};\n.super Ljava/lang/Object;\n\n.method public static value()I\n    .locals 1\n    const/16 v0, {i}\n    return v0\n.end method\n"
        )).unwrap();
    }
    let plain = root.join("plain");
    let nested = plain.join("org/pulse");
    fs::create_dir_all(&nested).unwrap();
    fs::copy(input.join("000000.smali"), nested.join("Test0.smali")).unwrap();
    let raw = root.join("raw.dex");
    assert!(run("build", &plain, &raw, true));
    assert_eq!(&fs::read(raw).unwrap()[..8], b"dex\n035\0");
    let first = root.join("first.dex");
    let second = root.join("second.dex");
    let decoded = root.join("decoded");
    assert!(run("build", &input, &first, false));
    assert!(run("decode", &first, &decoded, false));
    assert_eq!(
        fs::read(decoded.join("dex-version")).unwrap(),
        b"dex\n037\0"
    );
    assert_eq!(fs::read_dir(&decoded).unwrap().count(), 49);
    let list = root.join("classes");
    assert!(run("index", &first, &list, false));
    let index = fs::read_to_string(&list).unwrap();
    assert_eq!(index.lines().count(), 48);
    let one = root.join("one.smali");
    assert!(run("show:17", &first, &one, false));
    let source = fs::read_to_string(&one).unwrap();
    assert!(
        source
            .lines()
            .next()
            .unwrap()
            .contains(index.lines().nth(17).unwrap())
    );
    let full = fs::read_dir(&decoded)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("000017_"))
        .unwrap();
    assert_eq!(source, fs::read_to_string(full.path()).unwrap());
    assert!(!run("show:48", &first, &root.join("bad.smali"), false));
    assert!(run("build", &decoded, &second, true));
    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    // An edit to a single method must survive reassembly without changing its neighbour.
    let changed = source.replace("return v0", "const/4 v0, 0x1\n    return v0");
    assert_ne!(changed, source);
    fs::write(full.path(), changed).unwrap();
    let edited = root.join("edited.dex");
    assert!(run("build", &decoded, &edited, true));
    let opened = root.join("opened.smali");
    assert!(run("show:17", &edited, &opened, false));
    assert!(
        fs::read_to_string(opened)
            .unwrap()
            .contains("const/4 v0, 1")
    );
    let before = root.join("before.smali");
    let after = root.join("after.smali");
    assert!(run("show:18", &first, &before, false));
    assert!(run("show:18", &edited, &after, false));
    assert_eq!(fs::read(before).unwrap(), fs::read(after).unwrap());
    let existing = fs::read(&second).unwrap();
    assert!(!run("build", &input, &second, false));
    assert_eq!(fs::read(&second).unwrap(), existing);
    fs::write(input.join("000016.smali"), "invalid").unwrap();
    assert!(!run("build", &input, &root.join("broken.dex"), false));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn worker_count_preserves_debug_offsets_and_utf16_order() {
    use smali::{dex::builder::build_dex_file_bytes, types::SmaliClass};
    let classes: Vec<_> = (1..=64)
        .map(|line| {
            SmaliClass::from_smali(&format!(
                r#".class public LFixture{line};
.super Ljava/lang/Object;

.method public static run()V
    .registers 1
    .line {line}
    const-string v0, "prefix{bmp}"
    const-string v0, "prefix🎶"
    return-void
.end method
"#,
                bmp = '\u{e000}'
            ))
            .unwrap()
        })
        .collect();
    let build = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| build_dex_file_bytes(&classes).unwrap())
    };
    let serial = build(1);
    assert_eq!(serial, build(4));
    let dex = smali::dex::DexFile::from_bytes(&serial).unwrap();
    let strings: Vec<_> = dex.strings.iter().map(|s| s.to_string().unwrap()).collect();
    assert_eq!(
        strings.iter().filter(|v| v.starts_with("prefix")).count(),
        2
    );
    assert!(
        strings
            .windows(2)
            .all(|pair| pair[0].encode_utf16().lt(pair[1].encode_utf16()))
    );
    let decode = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| dex.to_smali().unwrap())
    };
    let expected = decode(1);
    let parallel = decode(4);
    assert_eq!(parallel.len(), classes.len());
    for (c, reference) in parallel.iter().zip(expected) {
        assert_eq!(c.to_smali(), reference.to_smali());
        let name = c.name.as_jni_type();
        let line = name.trim_start_matches("LFixture").trim_end_matches(';');
        assert!(c.to_smali().contains(&format!(".line {line}\n")));
    }
}
