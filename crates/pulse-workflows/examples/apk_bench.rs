// Each build consumes a fresh decode. Signing is measured separately.
use pulse_core::{Job, Settings};
use std::{env, fs, path::PathBuf, time::Instant};
use tokio::sync::{mpsc, oneshot};
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let jar = args.next().ok_or("Apktool JAR required")?.canonicalize()?;
    let host = args.next().ok_or("Fresh output path required")?;
    fs::create_dir(&host)?;
    let host = host.canonicalize()?;
    let files = args
        .map(|p| p.canonicalize())
        .collect::<Result<Vec<_>, _>>()?;
    assert!(!files.is_empty());
    println!("round,fixture,backend,decode_ms,build_ms");
    let rounds = env::var("PULSE_BENCH_ROUNDS")
        .unwrap_or_else(|_| "10".into())
        .parse::<usize>()?;
    let resources_only = env::var_os("PULSE_BENCH_RESOURCES").is_some();
    for round in 0..=rounds {
        for j in 0..files.len() {
            let i = (j + round) % files.len();
            for native in [round % 2 == 0, round % 2 != 0] {
                let backend = if native { "rust" } else { "apktool" };
                let settings = Settings {
                    use_apktool: !native,
                    decode_sources: !resources_only,
                    apktool_path: jar.display().to_string(),
                    sign_apk: false,
                    ..Settings::default()
                };
                let dir = host.join(format!("{round}-{i}-{backend}"));
                fs::create_dir(&dir)?;
                let (tx, mut rx) = mpsc::channel(512);
                let (_stop, stop) = oneshot::channel();
                let start = Instant::now();
                let project = pulse_workflows::run(
                    settings.clone(),
                    Job::Decode,
                    files[i].clone(),
                    dir.clone(),
                    tx.clone(),
                    stop,
                )
                .await;
                let decode = start.elapsed();
                let (_stop, stop) = oneshot::channel();
                let start = Instant::now();
                let result = pulse_workflows::build::build(
                    settings,
                    project?.ok_or("No project")?,
                    dir,
                    "rebuilt.apk".into(),
                    tx,
                    stop,
                )
                .await;
                let elapsed = start.elapsed();
                while let Some(line) = rx.recv().await {
                    if result.is_err() {
                        eprint!("{line}")
                    }
                }
                result?;
                println!(
                    "{round},{i},{backend},{:.4},{:.4}",
                    decode.as_secs_f64() * 1000.,
                    elapsed.as_secs_f64() * 1000.
                );
            }
        }
    }
    Ok(())
}
