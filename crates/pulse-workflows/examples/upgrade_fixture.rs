// Generate higher version codes for local emulator upgrade tests only.
use pulse_core::{Job, Settings};
use std::{env, fs, path::PathBuf};
use tokio::sync::{mpsc, oneshot};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let dir = args.next().ok_or("output directory required")?;
    fs::create_dir(&dir)?;
    let dir = dir.canonicalize()?;
    let mut settings = Settings::default();
    if let Some(source) = env::var_os("PULSE_TEST_UBER_DEBUG") {
        settings.use_uber_debug_key = true;
        settings.ubersign_path = source.into_string().map_err(|_| "non-UTF8 path")?;
    }
    for (i, input) in args.enumerate() {
        let version = *[164, 10, 150].get(i).ok_or("unexpected fixture")?;
        let (tx, mut rx) = mpsc::channel(512);
        tokio::spawn(async move {
            while let Some(line) = rx.recv().await {
                eprint!("{line}");
            }
        });
        let (_stop, stop) = oneshot::channel();
        let project = pulse_workflows::run(
            Settings::default(),
            Job::Decode,
            input.canonicalize()?,
            dir.clone(),
            tx.clone(),
            stop,
        )
        .await?
        .ok_or("missing project")?;
        let manifest = project.join("files/AndroidManifest.xml");
        let xml = fs::read_to_string(&manifest)?;
        let old = format!("android:versionCode=\"{version}\"");
        assert_eq!(xml.matches(&old).count(), 1);
        for bump in [1, 2] {
            let new = format!("android:versionCode=\"{}\"", version + bump);
            fs::write(&manifest, xml.replace(&old, &new))?;
            let (_stop, stop) = oneshot::channel();
            let result = pulse_workflows::build::build(
                settings.clone(),
                project.clone(),
                dir.clone(),
                format!("{i}-{bump}.apk"),
                tx.clone(),
                stop,
            )
            .await?;
            result.signed?.ok_or("missing signed APK")?;
        }
    }
    Ok(())
}
