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

    pub(super) fn build_edits(&mut self, sign: bool) -> Task<Msg> {
        if !self.save_editor() || self.explorer.edits.is_empty() {
            return Task::none();
        }
        let Some(index) = self.explorer.index.clone() else {
            return Task::none();
        };
        let apk = PathBuf::from(&self.apk);
        let edits = self.explorer.edits.clone();
        let mut settings = self.settings.clone();
        settings.sign_apk = sign;
        let (tx, log) = mpsc::channel(64);
        let (stop, cancel) = oneshot::channel();
        self.running = Some(Running {
            log,
            stop: Some(stop),
        });
        self.status = self.tr("MenuBuild").into();
        self.reveal = None;
        self.console.clear();
        let folder = PathBuf::from(&self.folder);
        Task::perform(
            async move {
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
                assemble(index, edits, apk, settings, folder, name, tx, cancel).await
            },
            Msg::Built,
        )
    }
}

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
    let work = tempfile::tempdir().map_err(|e| e.to_string())?;
    let project = work.path().join("project");
    let dest = project.clone();
    tokio::task::spawn_blocking(move || {
        index
            .prepare(&apk, &dest, &edits)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    pulse_workflows::build::build(settings, project, folder, name, tx, cancel).await
}
