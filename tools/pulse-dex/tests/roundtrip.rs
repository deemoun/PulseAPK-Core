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
    assert!(run("build", &decoded, &second, true));
    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    let existing = fs::read(&second).unwrap();
    assert!(!run("build", &input, &second, false));
    assert_eq!(fs::read(&second).unwrap(), existing);
    fs::write(input.join("000016.smali"), "invalid").unwrap();
    assert!(!run("build", &input, &root.join("broken.dex"), false));
    fs::remove_dir_all(root).unwrap();
}
