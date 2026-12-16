// Version-only patching is the default. Fixture scripts are explicitly opt-in.
mod fixture;
mod manifest;
use crate::build::{self, BuildResult};
pub use fixture::{Mode, SAMPLE, supports_scripts};
use pulse_core::Settings;
use std::{fs, path::PathBuf};
use tokio::sync::{mpsc, oneshot};

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    #[serde(skip)]
    pub mode: Mode,
    pub code: String,
    pub keep_code: bool,
    pub version: String,
    pub label: String,
    pub resources: bool,
    pub sources: bool,
    pub preserve_secondary: bool,
}

pub async fn patch(
    settings: Settings,
    input: PathBuf,
    folder: PathBuf,
    name: String,
    log: mpsc::Sender<String>,
    cancel: oneshot::Receiver<()>,
) -> Result<BuildResult, String> {
    patch_with_options(
        settings,
        Options::default(),
        input,
        folder,
        name,
        log,
        cancel,
    )
    .await
}

pub async fn patch_with_mode(
    settings: Settings,
    mode: Mode,
    input: PathBuf,
    folder: PathBuf,
    name: String,
    log: mpsc::Sender<String>,
    cancel: oneshot::Receiver<()>,
) -> Result<BuildResult, String> {
    patch_with_options(
        settings,
        Options {
            mode,
            ..Default::default()
        },
        input,
        folder,
        name,
        log,
        cancel,
    )
    .await
}

pub async fn patch_with_options(
    settings: Settings,
    options: Options,
    input: PathBuf,
    folder: PathBuf,
    name: String,
    log: mpsc::Sender<String>,
    mut cancel: oneshot::Receiver<()>,
) -> Result<BuildResult, String> {
    if !input.is_absolute()
        || !input.is_file()
        || !input
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
    {
        return Err("InvalidApk".into());
    }
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Choose an existing output folder.".into());
    }
    let name = build::file_name(if name.trim().is_empty() {
        "patched.apk"
    } else {
        &name
    })?;
    let tmp = tempfile::Builder::new()
        .prefix(".pulse-patch-")
        .tempdir_in(&folder)
        .map_err(|e| e.to_string())?;
    let project = tmp.path().join("decoded");
    let scripted = options.mode != Mode::Version;
    let input = if scripted {
        if !settings.fixture_scripts {
            return Err("ScriptDisabled".into());
        }
        fixture::snapshot(&input, tmp.path())?
    } else {
        input
    };
    pulse_platform::project::decode_patch(
        input,
        project.clone(),
        options.resources,
        options.sources || scripted,
        options.preserve_secondary || !options.sources,
        &log,
        &mut cancel,
    )
    .await?;
    fixture::apply(&project, &options.mode)?;
    let path = project.join("AndroidManifest.xml");
    let (xml, summary) = manifest::edit(
        fs::read_to_string(&path).map_err(|e| e.to_string())?,
        &options,
    )?;
    fs::write(path, xml).map_err(|e| e.to_string())?;
    let _ = log.try_send(summary);
    build::build(settings, project, folder, name, log, cancel).await
}
