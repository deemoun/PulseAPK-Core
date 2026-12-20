use super::*;
use std::path::Path;

pub(super) fn changes(dir: &Path, index: &Index) -> PathBuf {
    dir.join("smali").join(format!("{}.json", index.digest))
}
impl Explorer {
    pub(super) fn edit(&mut self, line: usize) {
        if let Some(code) = &self.source {
            let mut content = text_editor::Content::with_text(&code.text);
            content.move_to(text_editor::Cursor {
                position: text_editor::Position {
                    line: line.min(content.line_count().saturating_sub(1)),
                    column: 0,
                },
                selection: None,
            });
            self.editor = Some(content);
        }
    }

    fn store(&mut self, dir: &Path, original: bool) -> Result<(), String> {
        let index = self.index.as_ref().ok_or("Missing index")?;
        let id = self.selected.ok_or("Missing class")?;
        if !index.editable(id) {
            return Err("Unsupported DEX entry".into());
        }
        let mut edits = (*self.edits).clone();
        let code = if original {
            edits.remove(&id);
            self.original.clone().ok_or("Missing original class")?
        } else {
            let code = Source::new(self.editor.as_ref().ok_or("Missing editor")?.text())?;
            if self.original.as_ref().is_some_and(|o| o.text == code.text) {
                edits.remove(&id);
            } else {
                edits.insert(id, code.text.clone());
            }
            Arc::new(code)
        };
        session::save(&changes(dir, index), &edits).map_err(|e| e.to_string())?;
        self.source = Some(code);
        self.refresh_markers();
        self.relayout(true);
        self.rebuild_members();
        self.edits = Arc::new(edits);
        self.renderer.pending = None;
        self.renderer.cache.lock().unwrap().invalidate(id);
        self.rebuild_split();
        self.clear_draft(dir).map_err(|err| err.to_string())?;
        self.end_typing();
        self.dirty = false;
        self.search();
        Ok(())
    }
}

impl App {
    pub(crate) fn save_editor(&mut self) -> bool {
        if !self.explorer.dirty {
            if self.explorer.pending_draft.is_none()
                && let Some(dir) = self.session.as_deref()
                && let Err(error) = self.explorer.clear_draft(dir)
            {
                self.status = error.to_string();
                return false;
            }
            return true;
        }
        self.store_edit(false)
    }
    pub(super) fn store_edit(&mut self, original: bool) -> bool {
        let result = self
            .session
            .as_deref()
            .ok_or_else(|| "No session directory".to_owned())
            .and_then(|dir| self.explorer.store(dir, original));
        match result {
            Ok(()) => {
                if self.page == Explore {
                    self.status = format!(
                        "{} • {}",
                        self.tr("EditedClasses"),
                        self.explorer.edits.len()
                    );
                    self.reveal = None;
                }
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    pub(crate) fn build_edits(&mut self, sign: bool) -> Task<Msg> {
        self.build_combined(sign, false)
    }
    pub(crate) fn build_combined(&mut self, sign: bool, install: bool) -> Task<Msg> {
        self.build_reviewed(sign, install, Default::default())
    }
    pub(crate) fn build_reviewed(
        &mut self,
        sign: bool,
        install: bool,
        excluded: std::collections::BTreeSet<String>,
    ) -> Task<Msg> {
        if self.running.is_some() || self.resources.locked() {
            self.status = self.tr("ResourceBusy").into();
            return Task::none();
        }
        if !self.save_editor() {
            return Task::none();
        }
        let index = self.explorer.index.clone();
        let dir = self.session.clone();
        let mut overlay = self.resources.overlay();
        if let Some((_, changes)) = &mut overlay {
            changes.retain(|p, _| !excluded.contains(p))
        }
        self.resources.set_build_exclusions(excluded.clone());
        let serial = self.serial.clone();
        let prompt = self.tr("InstallWarning");
        let apk = PathBuf::from(&self.apk);
        let mut edits = self.explorer.edits.clone();
        if !excluded.is_empty() {
            Arc::make_mut(&mut edits).retain(|i, _| !excluded.contains(&format!(":smali:{i}")))
        }
        let mut settings = self.settings.clone();
        settings.sign_apk = sign;
        let (tx, log) = mpsc::channel(64);
        let (stop, cancel) = oneshot::channel();
        self.running = Some(Running::new(log, Some(stop)));
        self.status = self.tr("MenuBuild").into();
        self.reveal = None;
        self.console.clear();
        let folder = PathBuf::from(&self.folder);
        Task::future(async move {
            if let Some((_, changes)) = &overlay
                && !changes.is_empty()
            {
                let edits = changes.clone();
                let source = apk.clone();
                match tokio::task::spawn_blocking(move || resources::diagnostics(&source, &edits))
                    .await
                {
                    Ok(Ok(issues)) if !issues.is_empty() => {
                        return Msg::BuildIssues(Arc::new(issues));
                    }
                    Ok(Ok(_)) => (),
                    Ok(Err(e)) => return Msg::Built(Err(e)),
                    Err(e) => return Msg::Built(Err(e.to_string())),
                }
            }
            let result=async move {
                let mut dialog = rfd::AsyncFileDialog::new()
                    .add_filter("APK", &["apk"])
                    .set_file_name("edited.apk");
                if folder.is_dir() {
                    dialog = dialog.set_directory(folder);
                }
                let Some(file) = dialog.save_file().await else {
                    return Err("Cancelled".into());
                };
                let path = file.path();
                let folder = path.parent().ok_or("Missing output directory")?.to_owned();
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or("Missing output name")?
                    .to_owned();
                if install {
                    let yes = rfd::AsyncMessageDialog::new()
                        .set_title("PulseAPK")
                        .set_description(format!("{prompt}\n{serial}"))
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        .await;
                    if yes != rfd::MessageDialogResult::Yes {
                        return Err("Cancelled".into());
                    }
                }
                let inputs = BuildInputs {
                    index,
                    edits,
                    apk: apk.clone(),
                    dir,
                    overlay,
                };
                let (result, mut cancel) = inputs
                    .assemble(settings.clone(), folder, name, tx.clone(), cancel)
                    .await?;
                if let Ok(Some(ref signed)) = result.signed {
                    let path = signed.clone();
                    let compatible = tokio::task::spawn_blocking(move || {
                        pulse_platform::project::repack::compatible(&apk, &path).unwrap_or(false)
                    })
                    .await
                    .unwrap_or(false);
                    if !compatible {
                        let _=tx.try_send("Signing certificate differs or source signature is unavailable. Android will reject incompatible updates.\n".into());
                    }
                    if install {
                        use pulse_platform::device::{Action, Request};
                        let verify =
                            pulse_platform::device::check_update(&settings, &serial, signed);
                        let checked = tokio::select! {
                            _=&mut cancel=>Err("Cancelled".to_owned()),
                            v=tokio::time::timeout(std::time::Duration::from_secs(120),verify)=>v.map_err(|_|"Timeout".to_owned()).and_then(|v|v)
                        };
                        if let Err(e) = checked {
                            let _ = tx.try_send(format!("{}\n", signed.display()));
                            return Err(e);
                        }
                        let request = Request {
                            serial,
                            action: Action::Install,
                            package: String::new(),
                            activity: String::new(),
                            apk: signed.clone(),
                        };

                        if let Err(e) = request.run(settings, tx.clone(), cancel).await {
                            return Err(format!("{}\nInstall: {e}", signed.display()));
                        }
                        let _ = tx.try_send("Installed ✓\n".into());
                    }
                }
                Ok(result)
            }.await;
            Msg::Built(result)
        })
    }
}

struct BuildInputs {
    index: Option<Arc<Index>>,
    edits: Arc<Edits>,
    apk: PathBuf,
    dir: Option<PathBuf>,
    overlay: Option<(String, pulse_platform::project::repack::Changes)>,
}
impl BuildInputs {
    async fn assemble(
        self,
        settings: Settings,
        folder: PathBuf,
        name: String,
        tx: mpsc::Sender<String>,
        cancel: oneshot::Receiver<()>,
    ) -> Result<(pulse_workflows::build::BuildResult, oneshot::Receiver<()>), String> {
        let mut cancel = cancel;
        let Self {
            index,
            edits,
            apk,
            dir,
            overlay,
        } = self;
        let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
        let out = scratch.path().join("repack.apk");
        let target = out.clone();
        let source = apk.clone();
        let mode = settings.dex_mode;
        let _ = tx.try_send(format!(
            "Verifying input and assembling changes… · PulseDEX {mode:?}\n"
        ));
        let (mut cancel, expected) = tokio::task::spawn_blocking(move || -> Result<_, String> {
            use pulse_platform::project::repack;
            let digest = match (&overlay, &index) {
                (Some((digest, _)), _) => digest.clone(),
                (_, Some(idx)) => idx.digest.clone(),
                _ => repack::fingerprint(&source).map_err(|e| e.to_string())?,
            };
            let mut replacements = if let Some((_, changes)) = overlay {
                changes
            } else {
                resources::saved_changes(&source, dir.as_deref(), &digest)?
            };
            let mut index = index;
            let mut edits = edits;
            if index.is_none()
                && let Some(dir) = dir
                && let Some((saved_index, saved_edits)) =
                    saved_resource_inputs(&source, &dir, &digest)?
            {
                index = Some(saved_index);
                edits = saved_edits;
            }
            if !edits.is_empty() {
                let idx = index.ok_or("Missing DEX index")?;
                if idx.digest != digest {
                    return Err("DEX source changed".into());
                }
                replacements.extend(
                    idx.replacements_with_mode(&edits, mode)
                        .map_err(|e| e.to_string())?,
                );
            }
            if replacements.is_empty() {
                return Err("No changes".into());
            }
            resources::validate_edits(&source, &replacements)?;
            repack::write(&source, &target, &digest, replacements.clone(), || {
                matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty))
            })
            .map_err(|e| e.to_string())?;
            Ok((cancel, replacements))
        })
        .await
        .map_err(|e| e.to_string())??;
        let result = pulse_workflows::build::publish_repack(
            settings.clone(),
            out,
            folder,
            name,
            tx.clone(),
            &mut cancel,
        )
        .await?;
        if let Ok(Some(signed)) = &result.signed {
            let path = signed.clone();
            let _ = tx.try_send(format!("Verifying {} signed entries…\n", expected.len()));
            cancel = tokio::task::spawn_blocking(move || {
                let mut zip =
                    zip::ZipArchive::new(std::fs::File::open(&path).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                for (name, data) in expected {
                    if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
                        return Err("Cancelled".to_owned());
                    }
                    let mut entry = zip.by_name(&name).map_err(|e| format!("{name}: {e}"))?;
                    if entry.size() != data.len() as u64 {
                        return Err(format!("APK: {name}"));
                    }
                    let mut buf = [0; 65536];
                    for chunk in data.chunks(buf.len()) {
                        std::io::Read::read_exact(&mut entry, &mut buf[..chunk.len()])
                            .map_err(|e| e.to_string())?;
                        if &buf[..chunk.len()] != chunk {
                            return Err(format!("APK: {name}"));
                        }
                    }
                }
                Ok(cancel)
            })
            .await
            .map_err(|e| e.to_string())??;
        }
        Ok((result, cancel))
    }
}
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) async fn assemble(
    index: Arc<Index>,
    edits: Arc<Edits>,
    apk: PathBuf,
    settings: Settings,
    folder: PathBuf,
    name: String,
    tx: mpsc::Sender<String>,
    cancel: oneshot::Receiver<()>,
) -> Result<pulse_workflows::build::BuildResult, String> {
    let inputs = BuildInputs {
        index: Some(index),
        edits,
        apk,
        dir: None,
        overlay: None,
    };
    inputs
        .assemble(settings, folder, name, tx, cancel)
        .await
        .map(|v| v.0)
}
