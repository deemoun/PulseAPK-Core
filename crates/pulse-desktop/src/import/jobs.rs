use super::operations as op;
use super::*;
use pulse_platform::device;
use rfd::AsyncFileDialog;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    Preview(usize, bool),
    Nested(usize),
    Export(usize, bool),
    Auto,
    Overview,
    Signed,
    Install,
    Merge,
    Repack,
    Universal,
}
#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    Preview(usize, bool, String),
    Selection(BTreeSet<usize>, String),
    Summary(String),
    Saved(PathBuf),
    Open(PathBuf),
    Installed,
    Nested(Arc<tempfile::TempDir>, PathBuf, Parts),
    Skip,
}

pub(super) struct Work {
    pub file: PathBuf,
    pub parts: Parts,
    pub selected: BTreeSet<usize>,
    pub serial: String,
    pub settings: Settings,
    pub stop: Token,
}
type Result<T> = std::result::Result<T, &'static str>;
async fn worker<T: Send + 'static>(job: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(job)
        .await
        .unwrap_or(Err("BadArchive"))
}
impl Work {
    pub async fn run(self, op: Op) -> Result<Outcome> {
        let Self {
            file,
            parts,
            selected,
            serial,
            settings,
            stop,
        } = self;
        let chosen = selected
            .iter()
            .filter_map(|&i| parts.get(i).cloned())
            .collect::<Vec<_>>();
        match op {
            Op::Overview => {
                return worker(move || {
                    op::inspect(&file, &parts, None, &stop).map(|r| Outcome::Summary(r.0))
                })
                .await;
            }
            Op::Auto => {
                let profile = device::split_profile(&settings, &serial)
                    .await
                    .map_err(|_| "DeviceFailed")?;
                let sdk = device::device_sdk(&settings, &serial)
                    .await
                    .map_err(|_| "DeviceFailed")?;
                return worker(move || {
                    op::inspect(&file, &parts, Some((profile, sdk)), &stop)
                        .map(|(summary, ids)| Outcome::Selection(ids, summary))
                })
                .await;
            }
            Op::Install => {
                let tmp = tempfile::tempdir().map_err(|_| "BundleWrite")?;
                let dir = tmp.path().to_owned();
                let (files, package, extras) = worker(move || {
                    let files = op::unpack(&file, &chosen, &dir, &stop)?;
                    let package = pulse_platform::project::splits::identity(
                        files.first().ok_or("SplitInvalid")?,
                    )
                    .map_err(|_| "SplitInvalid")?
                    .package;
                    let extras = if catalog::ext(&file, "xapk") {
                        op::expansions(&file, &parts, &package, &dir, &stop)?
                    } else {
                        vec![]
                    };
                    Ok((files, package, extras))
                })
                .await?;
                device::install_set(&settings, &serial, files)
                    .await
                    .map_err(|e| match e.as_str() {
                        "SplitInvalid" => "SplitInvalid",
                        "UpdateKeyMismatch" => "UpdateKeyMismatch",
                        "IncompatibleDevice" => "IncompatibleDevice",
                        _ => "DeviceFailed",
                    })?;
                for (name, path) in extras {
                    device::push_obb(&settings, &serial, &package, &name, &path)
                        .await
                        .map_err(|_| "ObbFailed")?;
                }
                return Ok(Outcome::Installed);
            }
            Op::Nested(n) => {
                return worker(move || {
                    let tmp = tempfile::tempdir().map_err(|_| "BundleWrite")?;
                    let entry = parts.get(n).ok_or("BadArchive")?;
                    let path = catalog::export(&file, entry, tmp.path(), &stop, false)?;
                    let list = catalog::scan(&path)?;
                    Ok(Outcome::Nested(Arc::new(tmp), path, Arc::new(list)))
                })
                .await;
            }
            Op::Preview(n, java) => {
                return worker(move || {
                    let content = catalog::preview(&file, parts.get(n).ok_or("BadArchive")?, java)?;
                    Ok(Outcome::Preview(n, java, content))
                })
                .await;
            }
            _ => (),
        }
        let replacement = match op {
            Op::Repack | Op::Universal
                if matches!(op, Op::Repack) || catalog::ext(&file, "aab") =>
            {
                let picker = AsyncFileDialog::new();
                let dialog = if matches!(op, Op::Repack) {
                    picker.add_filter("APK", &["apk"])
                } else {
                    picker
                        .set_title("bundletool-all-1.18.3.jar")
                        .add_filter("bundletool", &["jar"])
                };
                let Some(handle) = dialog.pick_file().await else {
                    return Ok(Outcome::Skip);
                };
                handle.path().to_owned()
            }
            _ => PathBuf::new(),
        };
        let Some(folder) = AsyncFileDialog::new().pick_folder().await else {
            return Ok(Outcome::Skip);
        };
        let dir = folder.path().to_owned();
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled");
        }
        if matches!(op, Op::Signed) {
            return merge_signed(file, chosen, dir, settings, stop)
                .await
                .map(Outcome::Open);
        }
        if matches!(op, Op::Universal) && !catalog::ext(&file, "aab") {
            return worker(move || {
                op::export_set(&file, &parts, &chosen, &dir, &stop).map(Outcome::Open)
            })
            .await;
        }
        if matches!(op, Op::Universal) {
            return op::universal(&file, &replacement, &settings.java_path, &dir, &stop)
                .await
                .map(Outcome::Open);
        }
        worker(move || match op {
            Op::Merge => op::merge(&file, &chosen, &dir, &stop).map(Outcome::Open),
            Op::Repack if chosen.len() == 1 => {
                op::repack(&file, &chosen[0], &replacement, &dir, &stop).map(Outcome::Saved)
            }
            Op::Export(n, java) => {
                catalog::export(&file, parts.get(n).ok_or("BadArchive")?, &dir, &stop, java)
                    .map(Outcome::Saved)
            }
            _ => Err("BadArchive"),
        })
        .await
    }
}

pub(super) async fn merge_signed(
    file: PathBuf,
    chosen: Vec<archive::Entry>,
    dir: PathBuf,
    settings: Settings,
    stop: Token,
) -> Result<PathBuf> {
    let tmp = tempfile::tempdir_in(&dir).map_err(|_| "BundleWrite")?;
    let stage = tmp.path().to_owned();
    let token = stop.clone();
    let input = worker(move || op::merge(&file, &chosen, &stage, &token)).await?;
    let (tx, _rx) = tokio::sync::mpsc::channel(128);
    let (_keep, mut cancel) = tokio::sync::oneshot::channel();
    let mut prefs = settings;
    prefs.sign_apk = true;
    let result = pulse_workflows::build::publish_repack(
        prefs,
        input,
        tmp.path().to_owned(),
        "universal.apk".into(),
        tx,
        &mut cancel,
    )
    .await
    .map_err(|_| "BundleWrite")?;
    let signed = result
        .signed
        .map_err(|_| "UnverifiedCert")?
        .ok_or("UnverifiedCert")?;
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled");
    }
    let out = dir.join("merged-signed.apk");
    std::fs::hard_link(signed, &out).map_err(|_| "FileExists")?;
    Ok(out)
}
