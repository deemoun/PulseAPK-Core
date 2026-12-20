use super::*;
use pulse_core::DexMode;
#[test]
#[ignore = "Requires PULSE_STRESS_LIST and an empty PULSE_QA_OUT directory for test APKs"]
fn release_matrix() -> Result<()> {
    let list = fs::read_to_string(std::env::var_os("PULSE_STRESS_LIST").unwrap())?;
    let output = PathBuf::from(std::env::var_os("PULSE_QA_OUT").unwrap());
    let signer = pulse_dex::ApkSigner::ephemeral()?;
    let mut failures = vec![];
    for (i, name) in list.lines().enumerate() {
        if std::env::var("PULSE_QA_IDS")
            .is_ok_and(|ids| !ids.split(',').any(|x| x.parse::<usize>().ok() == Some(i)))
        {
            continue;
        }
        let work = || -> Result<()> {
            let original = Path::new(name);
            let package = splits::identity(original)?.package;
            let tmp = tempfile::tempdir()?;
            let root = tmp.path().join("decoded");
            println!("DECODE {i} {package}");
            decode(original, &root, true, true)?;
            let marker = root.join("smali/PulseRoundTripProbe.smali");
            File::create_new(marker)?.write_all(b".class public final LPulseRoundTripProbe;\n.super Ljava/lang/Object;\n.method public static value()I\n    .registers 1\n    const/4 v0, 0x1\n    return v0\n.end method\n")?;
            let mut modes = vec![DexMode::Balanced];
            if original.metadata()?.len() > 64 << 20 || matches!(i, 0 | 2 | 14) {
                modes.extend([DexMode::Fast, DexMode::LowMemory]);
            }
            for mode in modes {
                audit::clear_cache();
                let start = std::time::Instant::now();
                let apk = tmp.path().join(format!("{mode:?}.apk"));
                build_mode(&root, &apk, mode, None)?;
                let elapsed = start.elapsed().as_millis();
                let signed = output.join(format!("{i}-{mode:?}.apk"));
                assert!(!signed.exists());
                signer.sign(&apk, &signed)?;
                let stats = audit::verify(&signed, true)?;
                assert_eq!(stats.package, package);
                let mut z = ZipArchive::new(File::open(&signed)?)?;
                let mut found = false;
                for n in 0..z.len() {
                    let mut entry = z.by_index(n)?;
                    if dex(&entry.name()?) {
                        let mut bytes = vec![];
                        entry.read_to_end(&mut bytes)?;
                        found |= pulse_dex::DexFile::index(&bytes)?
                            .iter()
                            .any(|c| c == "LPulseRoundTripProbe;");
                    }
                }
                assert!(found);
                println!("PASS {i} {package} {mode:?} {elapsed}");
            }
            Ok(())
        };
        if let Err(e) = work() {
            println!("FAIL {i} {e}");
            failures.push(i);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    Ok(())
}
