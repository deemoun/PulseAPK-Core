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
    Install,
    Merge,
    Repack,
    Universal,
}
#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    Preview(usize, bool, String),
    Selection(BTreeSet<usize>),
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
            Op::Auto => {
                let profile = device::split_profile(&settings, &serial)
                    .await
                    .map_err(|_| "DeviceFailed")?;
                return Ok(Outcome::Selection(op::suggest(&parts, profile)));
            }
            Op::Install => {
                let tmp = tempfile::tempdir().map_err(|_| "BundleWrite")?;
                let dir = tmp.path().to_owned();
                let files = worker(move || op::unpack(&file, &chosen, &dir, &stop)).await?;
                device::install_set(&settings, &serial, files)
                    .await
                    .map_err(|e| match e.as_str() {
                        "SplitInvalid" => "SplitInvalid",
                        "UpdateKeyMismatch" => "UpdateKeyMismatch",
                        _ => "DeviceFailed",
                    })?;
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
            Op::Repack | Op::Universal => {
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
