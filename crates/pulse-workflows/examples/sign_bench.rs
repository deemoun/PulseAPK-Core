// Compare the two production Sign APK paths, excluding application startup.
use pulse_core::{Job, Settings};
use std::{env, fs, path::PathBuf, time::Instant};
use tokio::sync::{mpsc, oneshot};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let jar = args.next().ok_or("expected signer.jar")?.canonicalize()?;
    let host = args.next().ok_or("expected output folder")?;
    fs::create_dir(&host)?;
    let host = host.canonicalize()?;
    let shared = env::var_os("PULSE_BENCH_DEBUG_KEYSTORE").map(PathBuf::from);
    let files = args
        .map(|p| p.canonicalize())
        .collect::<Result<Vec<_>, _>>()?;
    assert!(!files.is_empty());
    println!("round,fixture,backend,ms");
    for round in 0..=10 {
        for j in 0..files.len() {
            let i = (round + j) % files.len();
            let input = &files[i];
            for native in [round % 2 == 0, round % 2 != 0] {
                let label = if native { "rust" } else { "java" };
                let settings = Settings {
                    use_uber_signer: !native,
                    ubersign_path: jar.display().to_string(),
                    ..Settings::default()
                };
                let work = tempfile::tempdir_in(&host)?;
                let (tx, mut rx) = mpsc::channel(128);
                let (_stop, mut cancel) = oneshot::channel();
                let start = Instant::now();
                let result = if let Some(debug) = shared.as_ref().filter(|_| !native) {
                    // Uber may choose its bundled debug key even with the SDK installed.
                    // For matched-key runs override only Java's key selection.
                    let dir = tempfile::tempdir_in(work.path())?;
                    let mut step =
                        pulse_workflows::plan(&settings, Job::Sign, input, dir.path())?.remove(0);
                    step.command
                        .args
                        .extend(["--ksDebug".into(), debug.as_os_str().to_owned()]);
                    let status = pulse_platform::execute(&step.command, &tx, &mut cancel).await;
                    drop(tx);
                    let _ = dir.keep();
                    status.map(|_| step.expected)
                } else {
                    pulse_workflows::run(
                        settings,
                        Job::Sign,
                        input.clone(),
                        work.path().to_owned(),
                        tx,
                        cancel,
                    )
                    .await
                };
                let ms = start.elapsed().as_secs_f64() * 1000.;
                if result.is_err() || round == 0 {
                    while let Some(s) = rx.recv().await {
                        eprint!("{s}")
                    }
                }
                let folder = result?.ok_or("no output")?;
                let mut apks = fs::read_dir(folder)?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|s| s == "apk"));
                let apk = apks.next().ok_or("missing output")?;
                assert!(apks.next().is_none());
                fs::rename(apk, host.join(format!("{round}-{i}-{label}.apk")))?;
                println!("{round},{i},{label},{ms:.4}");
            }
        }
    }
    Ok(())
}
