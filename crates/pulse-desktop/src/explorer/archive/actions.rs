use super::*;
use iced::keyboard::key::Named;
use std::path::Path;

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(in crate::explorer) struct Saved {
    pub(super) open: bool,
    #[serde(default)]
    unified: bool,
    #[serde(default)]
    flat: bool,
    #[serde(default)]
    classes_only: bool,
    #[serde(default)]
    tree_filter: String,
    #[serde(default)]
    temporary: Option<String>,
    #[serde(default)]
    pinned: BTreeSet<String>,
    tabs: Vec<String>,
    selected: String,
    expanded: BTreeSet<String>,
    page: usize,
    hex: bool,
    summary: bool,
    zoom: i8,
}

impl State {
    pub(in crate::explorer) fn save(&self) -> Saved {
        self.restore.clone().unwrap_or_else(|| Saved {
            open: self.open,
            unified: self.unified,
            flat: self.flat,
            classes_only: self.classes_only,
            tree_filter: self.tree_filter.clone(),
            temporary: self.temporary.clone(),
            pinned: self.pinned.clone(),
            tabs: self.tabs.clone(),
            selected: self.selected.clone(),
            expanded: self.expanded.clone(),
            page: self.page,
            hex: self.hex,
            summary: self.summary,
            zoom: self.zoom,
        })
    }
    pub(in crate::explorer) fn resume(&mut self, saved: Saved, path: PathBuf) -> Task<Msg> {
        self.open = saved.open;
        self.unified = true;
        self.classes_only = saved.classes_only || !saved.unified && !saved.open;
        self.restore = Some(saved);
        self.load(path, ReadJob::Names)
    }
    pub(super) fn listed(&mut self, path: PathBuf) -> Task<Msg> {
        let saved = self.restore.take().unwrap_or_default();
        self.pinned = saved.pinned;
        self.flat = saved.flat;
        self.tree_filter = saved.tree_filter;
        self.expanded = saved.expanded;
        self.branches = tree_ui::Branches::index(
            self.classes
                .keys()
                .chain(self.names.iter())
                .map(String::as_str),
            "",
        );
        self.rebuild();
        self.tabs = saved
            .tabs
            .into_iter()
            .filter(|f| !f.ends_with('/') && self.names.binary_search(f).is_ok())
            .collect();
        self.pinned.retain(|f| self.tabs.contains(f));
        self.temporary = saved
            .temporary
            .filter(|f| self.tabs.contains(f) && !self.pinned.contains(f));
        let Some(f) = self
            .tabs
            .iter()
            .find(|f| **f == saved.selected)
            .or(self.tabs.last())
            .cloned()
        else {
            return Task::none();
        };
        if self.classes_only && !self.open {
            self.selected = f;
            return Task::none();
        }
        let task = self.select(f, 0, path);
        self.page = saved.page.min(MAX / 16 / PAGE);
        self.hex = saved.hex;
        self.summary = saved.summary;
        self.zoom = saved.zoom.clamp(-4, 4);
        task
    }
    pub(super) fn navigate(&mut self, k: Named) -> Task<Msg> {
        use Named::*;
        let count = self.hits.as_ref().map_or(self.rows.len(), Vec::len);
        if count == 0 {
            return Task::none();
        }
        let mut i = self.cursor.unwrap_or(0).min(count - 1);
        if self.cursor.is_some() {
            match k {
                ArrowDown => i = (i + 1).min(count - 1),
                ArrowUp => i = i.saturating_sub(1),
                _ => {}
            }
        }
        if k == Home {
            i = 0
        } else if k == End {
            i = count - 1
        }
        self.cursor = Some(i);
        if self.hits.is_some() {
            if k == Enter {
                return Task::done(msg(Action::Jump(i)));
            }
        } else {
            let f = &self.rows[i];
            if k == Enter
                && let Some(id) = self.classes.get(f)
            {
                return Task::done(msg(Action::Class(*id)));
            }
            if f.ends_with('/')
                && (k == Enter
                    || k == ArrowLeft && self.expanded.contains(f)
                    || k == ArrowRight && !self.expanded.contains(f))
            {
                return Task::done(msg(Action::Folder(f.clone())));
            }
            if k == ArrowLeft
                && let Some(j) = self
                    .branches
                    .ancestors(f)
                    .filter_map(|dir| self.rows.iter().position(|r| r == dir))
                    .last()
            {
                i = j
            }
            if k == ArrowRight
                && f.ends_with('/')
                && self.rows.get(i + 1).is_some_and(|n| n.starts_with(f))
            {
                i += 1
            }
            if k == Enter {
                return Task::done(msg(Action::Open(f.clone(), 0)));
            }
        }
        self.cursor = Some(i);
        self.scroll_tree(i)
    }
}

pub(super) fn reference(s: &str) -> Option<String> {
    static REF: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\b0[xX][a-fA-F0-9]{8}\b|(?:\bR[.$]|@\+?)(\w+)(?:;->|\.|/)([\w.]+)")
            .unwrap()
    });
    let cap = REF.captures(s)?;
    Some(if cap.get(1).is_some() {
        format!("{}/{}", &cap[1], &cap[2])
    } else {
        cap[0].to_ascii_lowercase()
    })
}

pub(super) fn resolve(zip: &mut Archive, key: &str) -> Result<Data> {
    use pulse_dex::resources::{EntryValue, ResourceTable, Value};
    let bytes = read(zip, "resources.arsc", MAX)?;
    let table = ResourceTable::parse(&bytes).map_err(err)?;
    let mut line = 0;
    let id = key
        .strip_prefix("0x")
        .and_then(|v| u32::from_str_radix(v, 16).ok());
    let named = key.split_once('/');
    for r in table.resources() {
        let matched = Some(r.id().0) == id
            || named.is_some_and(|(ty, name)| r.type_name() == ty && r.name() == name);
        for (_, v) in r.values() {
            line += 1;
            if !matched {
                continue;
            }
            if let EntryValue::Simple(Value::String(file)) = v
                && r.type_name() != "string"
                && zip.by_name(&file).is_ok()
            {
                return Ok(Data::Location(file, 0));
            }
            return Ok(Data::Location("resources.arsc".into(), line));
        }
    }
    Err("ResourceMissing".into())
}

fn relative(name: &str) -> Result<std::path::PathBuf> {
    let name = pulse_platform::project::portable_member(name);
    if name.split('/').any(|c| {
        c.is_empty()
            || matches!(c, "." | "..")
            || c.contains(['\\', ':', '\0'])
            || c.ends_with([' ', '.'])
    }) {
        return Err("ZipUnsafe".into());
    }
    Ok(Path::new(name.as_ref()).to_owned())
}
pub(super) fn extract(
    mut zip: Archive,
    name: &str,
    dest: &Path,
    token: CancellationToken,
) -> Result<Data> {
    use std::fs::{File, create_dir_all};

    let folder = name.ends_with('/');
    relative(name.trim_end_matches('/'))?;
    let mut remaining = 1u64 << 30;
    let temp = tempfile::Builder::new()
        .prefix("PulseAPK-")
        .tempdir_in(dest)
        .map_err(err)?;
    let mut count = 0;
    for i in 0..zip.len() {
        if token.is_cancelled() {
            return Err("Cancelled".into());
        }
        let mut file = zip.by_index(i).map_err(err)?;
        let entry = file.name().map_err(err)?.into_owned();
        if entry.ends_with('/') || !(entry == name || folder && entry.starts_with(name)) {
            continue;
        }
        let path = relative(&entry)?;
        let out = if folder {
            temp.path().join(path)
        } else {
            temp.path().join(path.file_name().unwrap())
        };
        create_dir_all(out.parent().unwrap()).map_err(err)?;
        let mut writer = File::create_new(&out).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "FileExists".to_owned()
            } else {
                err(e)
            }
        })?;
        loop {
            if token.is_cancelled() {
                return Err("Cancelled".into());
            }
            let n = std::io::copy(
                &mut (&mut file).take((remaining + 1).min(1 << 20)),
                &mut writer,
            )
            .map_err(err)?;
            if n == 0 {
                break;
            }
            remaining = remaining.checked_sub(n).ok_or("1 GiB")?;
        }
        count += 1;
    }
    if count == 0 {
        return Err(name.into());
    }
    let out = if folder {
        temp.keep().join(relative(name.trim_end_matches('/'))?)
    } else {
        let path = relative(name)?;
        let base = path.file_name().unwrap();
        let target = dest.join(base);
        let mut input = File::open(temp.path().join(base)).map_err(err)?;
        let mut output = File::create_new(&target).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "FileExists".to_owned()
            } else {
                err(e)
            }
        })?;
        if let Err(e) = std::io::copy(&mut input, &mut output).and_then(|_| output.sync_all()) {
            drop(output);
            let _ = std::fs::remove_file(&target);
            return Err(err(e));
        }
        target
    };
    Ok(Data::Export(out))
}

pub(super) fn filter(
    file: &Data,
    pattern: &regex::Regex,
    hex_mode: bool,
    summary: bool,
    token: CancellationToken,
) -> Vec<usize> {
    let Data::File {
        bytes,
        lines,
        manifest,
        picture,
        ..
    } = file
    else {
        return vec![];
    };
    let binary = hex_mode || (lines.is_empty() && picture.is_none());
    let rows = if summary && !manifest.is_empty() {
        manifest
    } else {
        lines
    };
    let count = if binary {
        bytes.len().div_ceil(16)
    } else {
        rows.len()
    };
    (0..count)
        .take_while(|_| !token.is_cancelled())
        .filter(|&n| {
            if binary {
                pattern.is_match(&hex(bytes, n))
            } else {
                pattern.is_match(&rows[n])
            }
        })
        .collect()
}
