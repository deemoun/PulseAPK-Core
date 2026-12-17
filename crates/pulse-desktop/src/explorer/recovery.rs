use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Draft {
    #[serde(skip)]
    pub fallback: bool,
    pub id: usize,
    name: String,
    dex: usize,
    line: usize,
    column: usize,
    text: String,
}
pub(super) fn file(dir: &Path, index: &Index) -> PathBuf {
    dir.join("drafts").join(format!("{}.json", index.digest))
}
pub(super) fn load(dir: &Path, index: &Index) -> io::Result<Option<Arc<Draft>>> {
    let path = file(dir, index);
    let draft: Option<Draft> = match session::read(&path) {
        Ok(value) => value,
        Err(error) => {
            // A missing primary means a deliberate discard. Only fall back on corruption.
            let backup = path.with_extension("previous.json");
            if !backup.is_file() {
                return Err(error);
            }
            session::read::<Option<Draft>>(&backup)?.map(|mut d| {
                d.fallback = true;
                d
            })
        }
    };
    Ok(draft
        .filter(|d| {
            index.editable(d.id)
                && index.classes[d.id].name == d.name
                && index.classes[d.id].dex == d.dex
        })
        .map(Arc::new))
}
impl Explorer {
    pub(super) fn clear_draft(&mut self, dir: &Path) -> io::Result<()> {
        if self.draft_version.is_none() {
            return Ok(());
        }
        if let Some(index) = &self.index {
            let path = file(dir, index);
            for target in [path.with_extension("previous.json"), path] {
                match fs::remove_file(target) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => (),
                }
            }
        }
        self.draft_version = None;
        Ok(())
    }
    pub(super) fn checkpoint_draft(&mut self, dir: &Path) -> io::Result<()> {
        if self.pending_draft.is_some() {
            return Ok(());
        }
        if !self.dirty {
            return self.clear_draft(dir);
        }
        if self.draft_version == Some(self.review.version) {
            return Ok(());
        }
        let (Some(index), Some(id), Some(ed)) = (&self.index, self.selected, &self.editor) else {
            return Ok(());
        };
        let c = &index.classes[id];
        let pos = ed.cursor().position;
        let draft = Draft {
            fallback: false,
            id,
            name: c.name.clone(),
            dex: c.dex,
            line: pos.line,
            column: pos.column,
            text: ed.text(),
        };
        let path = file(dir, index);
        if self.draft_version.is_some()
            && let Ok(Some(previous)) = session::read::<Option<Draft>>(&path)
            && previous.id == id
            && previous.dex == c.dex
            && previous.name == c.name
        {
            session::save(&path.with_extension("previous.json"), &previous)?;
        }
        session::save(&path, &draft)?;
        self.draft_version = Some(self.review.version);
        Ok(())
    }
    pub(super) fn position_editor(&mut self, line: usize, column: usize) {
        if let Some(ed) = &mut self.editor {
            let line = line.min(ed.line_count().saturating_sub(1));
            let column = ed
                .line(line)
                .map_or(0, |l| l.text.floor_char_boundary(column.min(l.text.len())));
            ed.move_to(text_editor::Cursor {
                position: text_editor::Position { line, column },
                selection: None,
            });
        }
    }
    pub(super) fn recover(&mut self, draft: Arc<Draft>) -> bool {
        self.draft_version = Some(self.review.version);
        if self.source.as_ref().is_some_and(|s| s.text == draft.text) {
            return false;
        }
        self.browser.split = false;
        self.browser.other = None;
        self.java = None;
        self.editor = Some(text_editor::Content::with_text(&draft.text));
        self.position_editor(draft.line, draft.column);
        self.dirty = true;
        self.review.invalidate(true);
        self.draft_version = Some(self.review.version);
        true
    }
}
