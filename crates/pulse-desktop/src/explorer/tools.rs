use super::*;
use iced::widget::column;
use pulse_dex::{CancellationToken, Change, Job, Navigation, Progress, Scope};
use std::sync::Mutex;

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Query(String),
    Scope(Scope),
    JavaScope,
    Search,
    Compare,
    ExportAll,
    ExportFolder(u64, PathBuf),
    Baseline(u64, Option<PathBuf>),
    Pick(usize),
    Token(usize, bool, Range<usize>),
    Symbol(String),
    Candidate(String, bool),
    Lookup(bool),
    Open(usize),
    Page(usize),
    Close,
    Cancel,
    Done(u64, Result<Arc<Report>, String>),
}

enum Work {
    Search(Scope, String),
    Java(String, pulse_dex::JavaStyle, bool, Arc<Index>, Arc<Edits>),
    Lookup(String, bool),
    Diff(PathBuf),
    Export(PathBuf, pulse_dex::JavaStyle, Arc<Index>, Arc<Edits>, bool),
}

struct Entry {
    class: String,
    dex: String,
    line: usize,
    detail: String,
    available: bool,
}

#[derive(Default)]
pub(crate) struct Report {
    entries: Vec<Entry>,
    count: usize,
    navigation: Option<Arc<Navigation>>,
    title: String,
    diff: bool,
    java: Option<(pulse_dex::JavaStyle, bool)>,
    exported: Option<PathBuf>,
}
impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Report")
            .field("count", &self.count)
            .finish()
    }
}
const LIMIT: usize = 10000;
const PAGE: usize = 50;
impl Report {
    fn add(&mut self, class: &str, dex: &str, line: usize, detail: &str, available: bool) {
        self.count += 1;
        if self.entries.len() < LIMIT {
            self.entries.push(Entry {
                class: class.into(),
                dex: dex.into(),
                line,
                detail: if line == 0 {
                    detail.to_owned()
                } else {
                    short(detail, 180)
                },
                available,
            });
        }
    }
}

fn mark(change: Change) -> &'static str {
    match change {
        Change::Added => "+",
        Change::Removed => "−",
        Change::Modified => "~",
    }
}

type Overlays<'a> = std::collections::HashMap<(String, String), &'a String>;
fn overlays<'a>(index: &Index, edits: &'a Edits) -> pulse_dex::Result<Overlays<'a>> {
    let mut overlays = std::collections::HashMap::new();
    for (&id, smali) in edits {
        let c = index
            .classes
            .get(id)
            .ok_or(pulse_dex::Error::ClassIndex(id))?;
        overlays.insert(
            (
                index.dex_names[c.dex].clone(),
                format!("L{};", c.name.replace('.', "/")),
            ),
            smali,
        );
    }
    Ok(overlays)
}
// Export into a new directory. DEX names and class descriptors are data,
// never path components. Dropping TempDir rolls back failed exports.
fn export_all(
    job: &mut Job<'_>,
    apk: &std::path::Path,
    parent: &std::path::Path,
    style: pulse_dex::JavaStyle,
    index: &Index,
    edits: &Edits,
    full: bool,
) -> pulse_dex::Result<PathBuf> {
    use std::io::Write;
    let mut overlays = overlays(index, edits)?;
    let out = tempfile::Builder::new()
        .prefix("PulseAPK-Java-")
        .tempdir_in(parent)?;
    let mut manifest =
        std::io::BufWriter::new(std::fs::File::create_new(out.path().join("classes.jsonl"))?);
    let mut count = 0;
    job.java_views_with_style(apk, style, |dex, n, descriptor, original| {
        let edit = overlays.remove(&(dex.to_owned(), descriptor.to_owned()));
        let mut view = match edit {
            Some(source) => pulse_dex::java_view_with_style(source, style)?,
            None => original,
        };
        if full {
            appearance::expand(&mut view.text)
        }
        let file = format!("{n:06}.java");
        std::fs::File::create_new(out.path().join(&file))?.write_all(view.text.as_bytes())?;
        let methods: Vec<_> = view
            .method_reports()
            .iter()
            .map(|r| {
                serde_json::json!({
                  "signature":r.signature, "smali_line":r.smali_line,
                  "jumps":r.jumps, "unsupported":r.unsupported
                })
            })
            .collect();
        let record = serde_json::json!({
          "file":file, "dex":dex, "class":descriptor, "edited":edit.is_some(),
          "style":format!("{style:?}"), "methods":methods
        });
        writeln!(manifest, "{record}")?;
        count += 1;
        Ok(())
    })?;
    if count != index.classes.len() || !overlays.is_empty() {
        return Err(pulse_dex::Error::InvalidInput(
            "Java export does not match the indexed classes",
        ));
    }
    manifest.flush()?;
    drop(manifest);
    Ok(out.keep())
}
fn run(
    job: &mut Job<'_>,
    path: &std::path::Path,
    work: Work,
    cached: Option<Arc<Navigation>>,
) -> pulse_dex::Result<Report> {
    let mut report = Report::default();
    match work {
        Work::Java(query, style, full, index, edits) => {
            report.title = format!("Java · {query}");
            report.java = Some((style, full));
            let needle = query.to_lowercase();
            let mut changes = overlays(&index, &edits)?;
            job.java_views_with_style(path, style, |dex, _, descriptor, mut view| {
                if !changes.is_empty()
                    && let Some(src) = changes.remove(&(dex.to_owned(), descriptor.to_owned()))
                {
                    view = pulse_dex::java_view_with_style(src, style)?
                }
                if full {
                    appearance::expand(&mut view.text)
                }
                for (i, line) in view.text.lines().enumerate() {
                    if line.to_lowercase().contains(&needle) {
                        report.add(descriptor, dex, i + 1, line, true)
                    }
                }
                Ok(())
            })?;
            if !changes.is_empty() {
                return Err(pulse_dex::Error::InvalidInput("Unmatched edited class"));
            }
        }
        Work::Search(scope, query) => {
            report.title = query.clone();
            let needle = if scope == Scope::Class {
                query.replace('.', "/")
            } else {
                query
            };
            job.search(path, scope, &needle, |hit| {
                report.add(&hit.class, &hit.dex, hit.line, hit.text.trim(), true);
                Ok(())
            })?;
        }
        Work::Lookup(key, refs) => {
            let nav = match cached {
                Some(n) => n,
                None => Arc::new(job.navigation(path)?),
            };
            let mut add = |loc: pulse_dex::Location<'_>| {
                report.add(
                    loc.class,
                    loc.dex,
                    loc.line,
                    loc.method.unwrap_or(&key),
                    true,
                );
            };
            if refs {
                nav.usages(&key).for_each(add)
            } else if let Some(loc) = nav.definition(&key) {
                add(loc)
            }
            if refs {
                report
                    .entries
                    .sort_by(|a, b| (&a.dex, &a.class, a.line).cmp(&(&b.dex, &b.class, b.line)));
            }
            report.title = key;
            report.navigation = Some(nav);
        }
        Work::Export(dir, style, index, edits, full) => {
            report.exported = Some(export_all(job, path, &dir, style, &index, &edits, full)?);
        }
        Work::Diff(old) => {
            report.diff = true;
            report.title = format!(
                "{} → {}",
                old.file_name().unwrap_or_default().to_string_lossy(),
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            for c in job.diff(old, path)? {
                let Some((dex, _)) = c.after.as_ref().or(c.before.as_ref()) else {
                    continue;
                };
                report.add(&c.class, dex, 0, mark(c.change), c.after.is_some());
                for (name, kind) in c.methods {
                    report.add(
                        &c.class,
                        dex,
                        0,
                        &format!("{} {}", mark(kind), name),
                        kind != Change::Removed,
                    );
                }
            }
        }
    }
    Ok(report)
}

#[derive(Default)]
struct Active {
    token: CancellationToken,
    progress: Arc<Mutex<Option<Progress>>>,
    jump: bool,
    java: bool,
}
impl Drop for Active {
    fn drop(&mut self) {
        self.token.cancel()
    }
}
#[derive(Default)]
pub(super) struct Tools {
    query: String,
    scope: Option<Scope>,
    java_scope: bool,
    java_target: Option<(pulse_dex::JavaStyle, bool)>,
    keep_java: bool,
    pub(super) symbol: String,
    pub(super) choices: Vec<String>,
    active: Option<Active>,
    navigation: Option<Arc<Navigation>>,
    pub(super) report: Option<Arc<Report>>,
    page: usize,
    pub(super) message: Option<String>,
    pub(super) target: Option<(usize, usize, String)>,
}

impl Entry {
    fn resolve(&self, index: &Index) -> Option<usize> {
        let name = self
            .class
            .strip_prefix('L')?
            .strip_suffix(';')?
            .replace('/', ".");
        let first = index.classes.partition_point(|c| c.name < name);
        (first..index.classes.len())
            .take_while(|&i| index.classes[i].name == name)
            .find(|&i| index.dex_names[index.classes[i].dex] == self.dex)
    }
}

// A locally edited class can have different line numbers from the APK.
fn locate(original: &Source, current: &Source, row: usize) -> Option<usize> {
    if row >= original.rows.len() {
        return None;
    }
    let wanted = original.line(row);
    if row < current.rows.len() && current.line(row) == wanted {
        return Some(row);
    }
    let mut candidates = (0..current.rows.len()).filter(|&i| current.line(i) == wanted);
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

// Prefer the mapped instruction. An inlined expression may refer to
// several calls, so never choose an overload solely by its name.
fn java_symbols(
    src: &Source,
    n: usize,
    owner: &str,
    word: &str,
    call: bool,
    index: &Index,
) -> Vec<String> {
    if n >= src.rows.len() || word.is_empty() {
        return Vec::new();
    }
    let mut found = std::collections::BTreeSet::new();
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let inspect = |i: usize, out: &mut std::collections::BTreeSet<String>| {
        let line = src.line(i);
        for (offset, _) in line.match_indices(word) {
            if line[..offset].ends_with(part) || line[offset + word.len()..].starts_with(part) {
                continue;
            }
            if let Some(key) = pulse_dex::symbol_at(owner, line, offset)
                && call == key.contains('(')
                && (key.ends_with(&format!("/{word};"))
                    || key == format!("L{word};")
                    || key.contains(&format!("->{word}("))
                    || key.contains(&format!("->{word}:")))
            {
                out.insert(key);
            }
        }
    };
    inspect(n, &mut found);
    if found.is_empty() && (call || word.starts_with(char::is_uppercase)) {
        for i in (0..n).rev() {
            if src.line(i).trim_start().starts_with(".end method") {
                break;
            }
            inspect(i, &mut found);
            if src.line(i).trim_start().starts_with(".method ") {
                break;
            }
        }
        for i in n + 1..src.rows.len() {
            if src.line(i).trim_start().starts_with(".method ") {
                break;
            }
            inspect(i, &mut found);
            if src.line(i).trim_start().starts_with(".end method") {
                break;
            }
        }
        if !call && found.is_empty() {
            for c in &index.classes {
                if c.name.rsplit('.').next() == Some(word) {
                    found.insert(format!("L{};", c.name.replace('.', "/")));
                }
            }
        }
    }
    found.into_iter().collect()
}
pub(super) fn line_symbol(owner: &str, line: &str) -> Option<String> {
    // Prefer a member over its declaring type. Offsets are UTF-8 byte positions.
    let offset = line.find("->").map(|i| i + 2).or_else(|| {
        if line.trim_start().starts_with(".method ") || line.trim_start().starts_with(".field ") {
            let end = line.find(['(', ':'])?;
            Some(line[..end].rfind(char::is_whitespace)? + 1)
        } else {
            line.find('L')
        }
    })?;
    pulse_dex::symbol_at(owner, line, offset)
}

impl Explorer {
    pub(super) fn job_status(&self, reading: &str) -> Option<String> {
        if let Some(a) = &self.tools.active {
            let p = a.progress.lock().unwrap();
            if let Some(p) = p.as_ref().filter(|p| p.total > 0) {
                return Some(format!(
                    "{}  {}/{}",
                    short(&p.item, 24),
                    p.completed,
                    p.total
                ));
            }
            return Some(reading.to_owned());
        }
        self.renderer.pending.is_some().then(|| reading.to_owned())
    }
    pub(crate) fn working(&self) -> bool {
        self.indexing || self.tools.active.is_some()
    }
    fn start(&mut self, path: PathBuf, work: Work, changed: &'static str) -> Task<Msg> {
        let Some(index) = self.index.clone() else {
            return Task::none();
        };
        let epoch = self.epoch;
        let active = Active {
            java: matches!(work, Work::Java(..)),
            jump: matches!(work, Work::Lookup(_, false)),
            token: Default::default(),
            progress: Default::default(),
        };
        let token = active.token.clone();
        let progress = active.progress.clone();
        let cached = self.tools.navigation.clone();
        self.tools.active = Some(active);
        self.tools.report = None;
        self.tools.message = None;
        self.tools.page = 0;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    if !index.matches_apk(&path).map_err(|e| e.to_string())? {
                        return Err(changed.into());
                    }
                    let mut job = Job::new(token, move |p| *progress.lock().unwrap() = Some(p));
                    run(&mut job, &path, work, cached)
                        .map(Arc::new)
                        .map_err(|e| e.to_string())
                })
                .await
                .map_err(|e| e.to_string())?
            },
            move |r| msg(Action::Done(epoch, r)),
        )
    }
    pub(super) fn land(&mut self, id: usize, stale: &'static str) -> Task<Msg> {
        let Some((target, line, detail)) = self.tools.target.take() else {
            return Task::none();
        };
        if id != target {
            return Task::none();
        }
        self.find.clear();
        if self.tools.java_target.take().is_some() {
            let _ = self.switch_view();
            let row = line.saturating_sub(1);
            if let Some(java) = &self.java
                && row < java.source.rows.len()
                && short(java.source.line(row), 180) == detail
            {
                if self.prefs.collapse && java.source.line(row).starts_with("import ") {
                    self.prefs.collapse = false;
                    self.relayout(false)
                }
                return self.focus_line(row);
            }
            self.tools.message = Some(stale.into());
            return Task::none();
        }
        let Some(source) = self.source.as_ref() else {
            return Task::none();
        };
        let at = if line > 0 {
            self.original
                .as_ref()
                .and_then(|original| locate(original, source, line - 1))
        } else if let Some((_, method)) = detail.split_once(' ') {
            source.text.lines().position(|l| {
                l.trim_start().starts_with(".method ")
                    && l.split_whitespace().next_back() == Some(method)
            })
        } else {
            Some(0)
        };
        let Some(at) = at else {
            self.tools.message = Some(stale.into());
            self.matches.clear();
            self.code.offset = AbsoluteOffset::default();
            return operation::scroll_to(SOURCE, self.code.offset);
        };
        if std::mem::take(&mut self.tools.keep_java) {
            let _ = self.switch_view();
            if let Some(java) = &mut self.java {
                let row = browser::mapped_line(&java.map, java.source.rows.len(), at);
                java.anchor = (row, at);
                return self.focus_line(row);
            }
        }
        self.focus_line(at)
    }
}
pub(super) fn msg(a: Action) -> Msg {
    Msg::Explorer(Event::Tools(a))
}
impl App {
    pub(super) fn tools_event(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        let changed = self.tr("DexChanged");

        let export_label = self.tr("JavaAll");
        if (matches!(a, ExportFolder(..)) || matches!(a, Search) && self.explorer.tools.java_scope)
            && !self.save_editor()
        {
            return Task::none();
        }
        let e = &mut self.explorer;
        let t = &mut e.tools;
        match a {
            Cancel if e.indexing => e.index_cancel.cancel(),
            Cancel => {
                if let Some(job) = &t.active {
                    job.token.cancel()
                }
            }
            Done(epoch, r) if epoch == e.epoch => {
                let Some(active) = t.active.take() else {
                    return Task::none();
                };
                if !active.token.is_cancelled() {
                    match r {
                        Ok(report) => {
                            if let Some(path) = &report.exported {
                                t.message = Some(format!("✓ {}", path.display()));
                                return Task::none();
                            }
                            if let Some(n) = &report.navigation {
                                t.navigation = Some(n.clone())
                            }
                            let jump = active.jump
                                && report.count == 1
                                && !e.dirty
                                && self.running.is_none()
                                && self.page == Explore;
                            e.dock.hidden = false;
                            t.report = Some(report);
                            if jump {
                                return self.tools_event(Open(0));
                            }
                        }
                        Err(err) => t.message = Some(err),
                    }
                }
            }
            _ if t.active.is_some() || self.running.is_some() => (),
            Query(q) => t.query = q,
            Scope(s) => {
                t.scope = Some(s);
                t.java_scope = false
            }
            JavaScope => t.java_scope = true,
            Candidate(s, refs) => {
                if !t.choices.contains(&s) {
                    return Task::none();
                }
                t.symbol = s;
                t.choices.clear();
                return self.tools_event(Lookup(refs));
            }
            Symbol(s) => {
                t.symbol = s;
                t.choices.clear()
            }
            Token(i, second, range) => {
                let Some(id) = e.selected else {
                    return Task::none();
                };
                let Some(src) = (if second {
                    e.browser.other.as_ref().map(|x| &x.src)
                } else {
                    e.visible_source()
                }) else {
                    return Task::none();
                };
                if i >= src.rows.len() {
                    return Task::none();
                }
                let Some(token) = src.line(i).get(range.clone()) else {
                    return Task::none();
                };
                let column = src.line(i)[..range.start].chars().count() + 1;
                let word = token.to_owned();
                let ctrl = e.browser.ctrl;
                let java = second || e.java.is_some();
                let n = if second {
                    e.browser
                        .other
                        .as_ref()
                        .and_then(|o| o.map.smali_line(i + 1))
                        .unwrap_or(1)
                        .saturating_sub(1)
                } else {
                    e.smali_row(i)
                };
                let owner = format!("L{};", e.tab_name(id).replace('.', "/"));
                let mut choices = Vec::new();
                let symbol = if java {
                    if let (Some(smali), Some(idx)) = (&e.source, &e.index) {
                        choices = java_symbols(
                            smali,
                            n,
                            &owner,
                            &word,
                            src.line(i)[range.end..].trim_start().starts_with('('),
                            idx,
                        );
                    }
                    choices.first().cloned()
                } else {
                    e.source
                        .as_ref()
                        .filter(|s| n < s.rows.len())
                        .and_then(|s| pulse_dex::symbol_at(&owner, s.line(n), range.start))
                };
                let task = if second {
                    self.browse(browser::Action::JavaLine(i))
                } else {
                    self.tools_event(Pick(i))
                };
                self.explorer.occurrence = word;
                if !second {
                    self.explorer.token_column = Some((i, column))
                }
                // Pick also derives a symbol from the whole line. Only follow the clicked token.
                if java || ctrl {
                    self.explorer.tools.symbol.clear();
                }
                if choices.len() > 1 {
                    self.explorer.selection.menu = None;
                    self.explorer.tools.choices = choices;
                    return task;
                }
                if let Some(key) = symbol {
                    self.explorer.tools.symbol = key;
                    if ctrl {
                        return Task::batch([task, self.tools_event(Lookup(false))]);
                    }
                }
                return task;
            }
            Pick(i) => {
                e.tools.choices.clear();
                e.token_column = None;
                e.occurrence.clear();
                if let (Some(idx), Some(id), Some(src)) = (&e.index, e.selected, &e.source) {
                    let owner = format!("L{};", idx.classes[id].name.replace('.', "/"));
                    let n = e.smali_row(i);
                    if n < src.rows.len() {
                        e.remember();
                        let src = e.source.as_ref().unwrap();
                        e.tools.symbol = line_symbol(&owner, src.line(n)).unwrap_or_default();
                        e.matches = vec![i];
                        e.hit = 0;
                        e.find.clear();
                        return e.sync_java(n);
                    }
                }
            }
            Search if !t.query.trim().is_empty() => {
                let work = if t.java_scope {
                    let Some(idx) = e.index.clone() else {
                        return Task::none();
                    };
                    Work::Java(
                        t.query.clone(),
                        e.java_style,
                        e.prefs.full,
                        idx,
                        e.edits.clone(),
                    )
                } else {
                    Work::Search(t.scope.unwrap_or(pulse_dex::Scope::Line), t.query.clone())
                };
                return e.start(self.apk.clone().into(), work, changed);
            }
            ExportAll => {
                let epoch = e.epoch;
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(export_label)
                            .pick_folder()
                            .await
                    },
                    move |v| {
                        v.map_or(Msg::Blocked, |f| {
                            msg(ExportFolder(epoch, f.path().to_owned()))
                        })
                    },
                );
            }
            ExportFolder(epoch, dir) if epoch == e.epoch => {
                let Some(index) = e.index.clone() else {
                    return Task::none();
                };
                return e.start(
                    self.apk.clone().into(),
                    Work::Export(dir, e.java_style, index, e.edits.clone(), e.prefs.full),
                    changed,
                );
            }
            Compare => {
                let epoch = e.epoch;
                let title = self.tr("CodeOld");
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter("APK", &["apk"])
                            .pick_file()
                            .await
                            .map(|p| p.path().to_owned())
                    },
                    move |p| msg(Baseline(epoch, p)),
                );
            }
            Baseline(epoch, Some(path)) if epoch == e.epoch => {
                return e.start(self.apk.clone().into(), Work::Diff(path), changed);
            }
            Lookup(refs) if !t.symbol.trim().is_empty() => {
                let key = t.symbol.trim();
                let key = if key.ends_with(';') || key.contains("->") {
                    key.to_owned()
                } else {
                    format!("L{};", key.replace('.', "/"))
                };
                return e.start(self.apk.clone().into(), Work::Lookup(key, refs), changed);
            }
            Page(p) => {
                t.page = p;
                return operation::scroll_to("code-results", AbsoluteOffset::<f32>::default());
            }
            Close => {
                t.report = None;
                t.message = None
            }
            Open(i) => {
                let Some(row) = t
                    .report
                    .as_ref()
                    .and_then(|r| r.entries.get(i))
                    .filter(|r| r.available)
                else {
                    return Task::none();
                };
                let Some(id) = e.index.as_ref().and_then(|idx| row.resolve(idx)) else {
                    t.message = Some(changed.into());
                    return Task::none();
                };
                let line = row.line;
                let detail = row.detail.clone();
                let java = t.report.as_ref().and_then(|r| r.java);
                let keep =
                    e.java.is_some() && t.report.as_ref().is_some_and(|r| r.navigation.is_some());
                return self.open_location(id, line, detail, java, keep);
            }
            _ => (),
        }
        Task::none()
    }
}

impl App {
    pub(super) fn open_location(
        &mut self,
        id: usize,
        line: usize,
        detail: String,
        java: Option<(pulse_dex::JavaStyle, bool)>,
        keep: bool,
    ) -> Task<Msg> {
        let stale = self.tr("LineChanged");
        if !self.save_editor() {
            return Task::none();
        }
        let e = &mut self.explorer;
        e.remember();
        e.tools.message = None;
        if e.java.take().is_some() {
            e.relayout(true)
        }
        e.tools.java_target = java;
        e.tools.keep_java = keep;
        if let Some((style, full)) = java {
            e.java_style = style;
            e.prefs.full = full;
            e.browser.split = false;
            e.browser.other = None;
        }
        e.prefer_java = java.is_some() || keep;
        e.editor = None;
        e.tools.target = Some((id, line, detail));
        if e.selected == Some(id) && e.source.is_some() {
            return e.land(id, stale);
        }
        self.explorer_event(Event::Select(id))
    }
    pub(super) fn candidates(&self) -> Element<'_, Msg> {
        let mut options = column![].spacing(3);
        for key in &self.explorer.tools.choices {
            options = options.push(
                row![
                    button(text(self.tr("CodeDef")).size(12))
                        .style(design::secondary)
                        .on_press(msg(Action::Candidate(key.clone(), false))),
                    button(text(self.tr("CodeRefs")).size(12))
                        .style(design::secondary)
                        .on_press(msg(Action::Candidate(key.clone(), true))),
                    text(key).size(12)
                ]
                .spacing(5)
                .align_y(iced::Center),
            )
        }
        scrollable(options).height(90).into()
    }
    pub(super) fn code_toolbar(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let t = &e.tools;
        let mut bar = column![].spacing(5);
        if let Some(a) = &t.active {
            let p = a.progress.lock().unwrap();
            let (name, done, total) = p
                .as_ref()
                .map(|p| {
                    (
                        format!(
                            "{} · {}",
                            self.tr(match p.phase {
                                pulse_dex::Phase::Before => "CodeOld",
                                pulse_dex::Phase::After => "CodeNew",
                                pulse_dex::Phase::Compare => "CodeCompare",
                                pulse_dex::Phase::Navigation => "CodeIndex",
                                pulse_dex::Phase::Java if a.java => "CodeSearch",
                                pulse_dex::Phase::Java => "JavaAll",
                                _ => "CodeSearch",
                            }),
                            p.item
                        ),
                        p.completed,
                        p.total,
                    )
                })
                .unwrap_or((self.tr("Reading").into(), 0, 0));
            bar = bar.push(
                row![
                    text(format!("{name}  {done}/{total}")).size(13),
                    iced::widget::progress_bar(0.0..=total.max(1) as f32, done as f32).girth(8),
                    button(self.tr("Cancel"))
                        .on_press_maybe((!a.token.is_cancelled()).then_some(msg(Action::Cancel)))
                ]
                .align_y(iced::Center)
                .spacing(10),
            );
        } else {
            let mut search = row![
                self.clearable(
                    self.tr(if t.java_scope {
                        "JavaGlobal"
                    } else {
                        "CodeGlobal"
                    }),
                    &t.query
                )
                .style(design::input)
                .id("global-search")
                .on_input(|q| msg(Action::Query(q)))
                .on_submit(msg(Action::Search))
            ]
            .spacing(5)
            .align_y(iced::Center);
            for (scope, key) in [
                (Scope::Line, "CodeAll"),
                (Scope::Class, "CodeClass"),
                (Scope::Method, "CodeMethod"),
                (Scope::String, "CodeString"),
            ] {
                let b = button(text(self.tr(key)).size(13)).on_press(msg(Action::Scope(scope)));
                search = search.push(
                    if !t.java_scope && scope == t.scope.unwrap_or(Scope::Line) {
                        b
                    } else {
                        b.style(design::secondary)
                    },
                );
            }
            bar = bar.push(
                search
                    .push(
                        button(text("Java").size(13))
                            .style(if t.java_scope {
                                button::primary
                            } else {
                                design::secondary
                            })
                            .on_press(msg(Action::JavaScope)),
                    )
                    .push(
                        button(text(self.tr("CodeSearch")).size(13))
                            .on_press_maybe((!t.query.is_empty()).then_some(msg(Action::Search))),
                    )
                    .push(
                        button(self.tr("CodeCompare"))
                            .style(design::secondary)
                            .on_press(msg(Action::Compare)),
                    )
                    .wrap(),
            );
            let ready = !t.symbol.trim().is_empty();
            bar = bar.push(
                row![
                    self.clearable(self.tr("CodeSymbol"), &t.symbol)
                        .style(design::input)
                        .on_input(|q| msg(Action::Symbol(q)))
                        .on_submit(msg(Action::Lookup(false))),
                    button(text(self.tr("CodeDef")).size(13))
                        .style(design::secondary)
                        .on_press_maybe(ready.then_some(msg(Action::Lookup(false)))),
                    button(text(self.tr("CodeRefs")).size(13))
                        .style(design::secondary)
                        .on_press_maybe(ready.then_some(msg(Action::Lookup(true))))
                ]
                .spacing(6)
                .align_y(iced::Center),
            );
        }
        if let Some(error) = &t.message {
            bar = bar.push(
                row![
                    text(error).size(13),
                    button("×").on_press(msg(Action::Close))
                ]
                .spacing(6),
            )
        }
        if e.has_changes() {
            bar = bar.push(
                text(self.tr(if t.java_scope {
                    "JavaEdits"
                } else {
                    "CodeDisk"
                }))
                .size(12),
            )
        }
        bar.into()
    }
    pub(super) fn code_results(&self) -> Option<Element<'_, Msg>> {
        let t = &self.explorer.tools;
        let r = t.report.as_ref()?;
        let from = t.page * PAGE;
        let end = (from + PAGE).min(r.entries.len());
        let mut list = column![].spacing(4);
        if r.count == 0 {
            list = list.push(text(self.tr(if r.diff { "CodeSame" } else { "CodeEmpty" })).size(14));
        } else if r.count > LIMIT {
            list = list.push(text(self.tr("CodeLimit")).size(12));
        }
        for (i, entry) in r.entries.iter().enumerate().take(end).skip(from) {
            if r.navigation.is_some()
                && (i == from
                    || r.entries[i - 1].class != entry.class
                    || r.entries[i - 1].dex != entry.dex)
            {
                list = list.push(
                    container(
                        text(format!("{} · {}", entry.dex, short(&entry.class, 58)))
                            .size(12)
                            .font(MEDIUM),
                    )
                    .style(design::toolbar)
                    .padding(5)
                    .width(Fill),
                )
            }
            let loc = if entry.line > 0 {
                format!(" · L{}", entry.line)
            } else {
                String::new()
            };
            let body = column![
                text(short(&entry.detail, 180)).size(13).font(MEDIUM),
                text(format!("{}{}  {}", entry.dex, loc, entry.class)).size(12)
            ]
            .spacing(3);
            list = list.push(
                button(body)
                    .width(Fill)
                    .padding(7)
                    .style(design::secondary)
                    .on_press_maybe(entry.available.then_some(msg(Action::Open(i)))),
            );
        }
        Some(
            column![
                row![
                    text(format!("{}–{} / {}", (from + 1).min(end), end, r.count))
                        .size(13)
                        .width(Fill),
                    button("‹").on_press_maybe(
                        (from > 0).then_some(msg(Action::Page(t.page.saturating_sub(1))))
                    ),
                    button("›").on_press_maybe(
                        (end < r.entries.len()).then_some(msg(Action::Page(t.page + 1)))
                    ),
                    button("×").on_press(msg(Action::Close))
                ]
                .align_y(iced::Center)
                .spacing(4),
                text(short(&r.title, 95)).size(12),
                scrollable(list).id("code-results").height(Fill)
            ]
            .spacing(6)
            .width(self.explorer.side_width())
            .into(),
        )
    }
}

pub(super) struct Java {
    pub(super) issues: Vec<usize>,
    pub(super) map: pulse_dex::JavaView,
    pub(super) source: Source,
    pub(super) anchor: (usize, usize),
}
impl Explorer {
    pub(super) fn visible_source(&self) -> Option<&Source> {
        self.java
            .as_ref()
            .map(|j| &j.source)
            .or(self.source.as_deref())
    }
    pub(super) fn smali_row(&self, i: usize) -> usize {
        match &self.java {
            Some(j) if j.anchor.0 == i => j.anchor.1,
            Some(j) => j.map.smali_line(i + 1).unwrap_or(1).saturating_sub(1),
            None => i,
        }
    }
    pub(super) fn focus_line(&mut self, i: usize) -> Task<Msg> {
        self.matches = vec![
            i.min(
                self.visible_source()
                    .map_or(0, |s| s.rows.len().saturating_sub(1)),
            ),
        ];
        self.hit = 0;
        self.jump()
    }
    pub(super) fn switch_view(&mut self) -> Task<Msg> {
        if self.source.is_none() {
            return Task::none();
        }
        let first = self
            .layout
            .original((self.code.offset.y / self.height()) as usize);
        let at = self
            .editor
            .as_ref()
            .map(|c| c.cursor().position.line)
            .or_else(|| {
                self.matches.get(self.hit).copied().filter(|&n| {
                    n >= first && n <= first + (self.code.height.max(210.) / self.height()) as usize
                })
            })
            .unwrap_or(first);
        let target = if self.java.is_some() {
            let target = self.smali_row(at);
            self.java = None;
            target
        } else {
            let (map, source) = if let Some(other) = self.browser.other.take() {
                (other.map, other.src)
            } else {
                let mut map = match self.render_java(self.java_style) {
                    Ok(j) => j,
                    Err(err) => {
                        self.tools.message = Some(err.to_string());
                        return Task::none();
                    }
                };
                let source = match Source::new(std::mem::take(&mut map.text)) {
                    Ok(s) => s,
                    Err(err) => {
                        self.tools.message = Some(err);
                        return Task::none();
                    }
                };
                (map, source)
            };
            let target = browser::mapped_line(&map, source.rows.len(), at);
            self.java = Some(Java {
                issues: java::issues(&map),
                map,
                source,
                anchor: (target, at),
            });
            self.editor = None;
            target
        };
        self.find.clear();
        self.prefer_java = self.java.is_some();
        self.relayout(true);
        self.focus_line(target)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::finish;
    use super::*;
    use std::{io::Write, path::Path};

    #[test]
    fn local_edits_relocate_only_unique_lines() {
        let original = Source::new("first\ncall\n".into()).unwrap();
        let moved = Source::new("insert\nfirst\ncall\n".into()).unwrap();
        let repeated = Source::new("call\nfirst\ncall\n".into()).unwrap();
        assert_eq!(locate(&original, &moved, 1), Some(2));
        assert_eq!(locate(&original, &repeated, 1), None);
        assert_eq!(locate(&original, &repeated, 8), None);
    }
    fn fixture(path: &Path, value: &str) {
        let mut apk = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name,body) in [
          ("classes.dex",format!(".class public Ldemo/Z;\n.super Ljava/lang/Object;\n.method public static run()V\n    .locals 1\n    const-string v0, \"{value}\"\n    return-void\n.end method\n")),
          ("classes2.dex",".class public Ldemo/A;\n.super Ljava/lang/Object;\n.method public static call()V\n    .locals 0\n    invoke-static {}, Ldemo/Z;->run()V\n    return-void\n.end method\n".into())]{
            let bytes=pulse_dex::assemble(&[body]).unwrap();
            apk.start_file(name,zip::write::SimpleFileOptions::default()).unwrap();
            apk.write_all(&bytes).unwrap();
        }
        apk.finish().unwrap();
    }
    async fn send(app: &mut App, a: Action) {
        let task = app.update(msg(a));
        finish(app, task).await;
        assert_eq!(app.explorer.tools.message, None);
        let _ = app.view();
    }
    async fn open(path: &Path) -> App {
        let mut app = App::new();
        app.session = None;
        let _ = app.update(Msg::Dropped(path.to_owned()));
        let task = app.update(Msg::Page(Explore));
        finish(&mut app, task).await;
        assert!(app.explorer.index.is_some(), "{:?}", app.explorer.error);
        app
    }
    #[tokio::test]
    #[ignore = "set PULSE_STRESS_APKS to a platform-separated list of different APK paths"]
    async fn repeated_apk_switch() {
        let input = std::env::var_os("PULSE_STRESS_APKS").unwrap();
        let paths: Vec<_> = std::env::split_paths(&input).collect();
        assert!(paths.len() > 1);
        let mut app = App::new();
        app.session = None;
        app.page = Explore;
        for pass in 1..=4 {
            for path in &paths {
                let previous = app.explorer.index.as_ref().map(Arc::downgrade);
                let task = app.select_apk(path.display().to_string());
                finish(&mut app, task).await;
                let idx = app.explorer.index.as_ref().expect("APK index");
                let id = idx
                    .classes
                    .iter()
                    .position(|c| c.name.ends_with(".MainActivity"))
                    .unwrap_or(idx.classes.len() / 2);
                let task = app.explorer_event(Event::Select(id));
                finish(&mut app, task).await;
                assert!(app.explorer.source.is_some());
                let task = app.browse(browser::Action::Split);
                finish(&mut app, task).await;
                assert!(app.explorer.browser.other.is_some());
                for i in (0..=100).chain((0..100).rev()) {
                    let _ = app.extra_event(extra::Action::Map(i as f32 / 100., 560.));
                    let _ = app.view();
                }
                if let Some(old) = previous {
                    assert!(old.upgrade().is_none(), "previous APK index retained");
                }
                #[cfg(unix)]
                if let Ok(result) = std::process::Command::new("ps")
                    .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                    .output()
                {
                    eprintln!(
                        "pass {pass} {:?} RSS {} KiB",
                        path.file_name(),
                        String::from_utf8_lossy(&result.stdout).trim()
                    );
                }
                #[cfg(not(unix))]
                eprintln!("pass {pass}");
            }
        }
    }
    #[tokio::test]
    #[ignore = "headless frame timing with PULSE_TEST_APK"]
    async fn render_minimap_frames() {
        use iced::{Pixels, Renderer, Size};
        use iced_runtime::{
            UserInterface,
            core::{
                mouse::Cursor,
                renderer::{Headless, Style},
                widget::operation::scrollable::scroll_to,
            },
        };
        let mut app = open(Path::new(&std::env::var_os("PULSE_TEST_APK").unwrap())).await;
        let index = app.explorer.index.as_ref().unwrap();
        let id = index
            .classes
            .iter()
            .position(|c| c.name.ends_with(".MainActivity"))
            .unwrap();
        let task = app.explorer_event(Event::Select(id));
        finish(&mut app, task).await;
        let mut renderer = Renderer::new(design::UI, Pixels(16.));
        let mut cache = Default::default();
        for (mode, width) in [("Smali", 1024.), ("Java", 1280.), ("Split", 1440.)] {
            let _ = app.update(Msg::WindowWidth(width));
            if mode != "Smali" {
                let task = app.explorer_event(Event::SwitchView);
                finish(&mut app, task).await;
            }
            if mode == "Split" {
                let task = app.browse(browser::Action::Split);
                finish(&mut app, task).await;
                assert!(app.explorer.browser.other.is_some());
            }
            assert_eq!(app.explorer.java.is_some(), mode == "Java");
            let theme = design::selected(&app.settings.theme_mode);
            let mut times = Vec::new();
            for i in (0..=20).chain((0..20).rev()) {
                let start = std::time::Instant::now();
                let _ = app.extra_event(extra::Action::Map(i as f32 / 20., 510.));
                let mut ui =
                    UserInterface::build(app.view(), Size::new(width, 800.), cache, &mut renderer);
                for (id, pos) in [
                    (SOURCE, &app.explorer.code),
                    (browser::SECOND, &app.explorer.browser.second),
                ] {
                    ui.operate(
                        &renderer,
                        &mut scroll_to(
                            id.into(),
                            AbsoluteOffset {
                                x: Some(0.),
                                y: Some(pos.offset.y),
                            },
                        ),
                    );
                }
                ui.draw(
                    &mut renderer,
                    &theme,
                    &Style {
                        text_color: theme.palette().text,
                    },
                    Cursor::Unavailable,
                );
                times.push(start.elapsed());
                if i == 20 {
                    let data = renderer.screenshot(
                        Size::new(width as u32, 800),
                        1.,
                        theme.palette().background,
                    );
                    assert_eq!(data.len(), width as usize * 800 * 4);
                }
                cache = ui.into_cache();
            }
            times.sort();
            eprintln!(
                "{mode} layout + draw commands (no presentation) p50 {:?}, p95 {:?}",
                times[20], times[38]
            );
        }
    }
    fn selected(e: &Explorer) -> &str {
        e.source.as_ref().unwrap().line(e.matches[e.hit])
    }
    #[tokio::test]
    async fn class_menu_and_corrupt_draft_leave_apk_usable() {
        use crate::palette::{self, Mode};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("demo.apk");
        fixture(&path, "demo");
        let mut app = open(&path).await;
        let index = app.explorer.index.as_ref().unwrap();
        std::fs::create_dir_all(tmp.path().join("drafts")).unwrap();
        let draft = recovery::file(tmp.path(), index);
        std::fs::write(&draft, b"{").unwrap();
        drop(app);
        app = App::new();
        app.page = Explore;
        app.session = Some(tmp.path().into());
        let task = app.select_apk(path.display().to_string());
        finish(&mut app, task).await;
        assert!(app.explorer.source.is_some());
        assert_eq!(std::fs::read(draft).unwrap(), b"{");
        let id = 1 - app.explorer.selected.unwrap();
        let _ = app.update(palette::open(Mode::Class(id)));
        let _ = app.view();
        let task = app.palette_event(palette::Action::Choose(0));
        finish(&mut app, task).await;
        assert_eq!(app.explorer.selected, Some(id));
        let task = app.archive_event(archive::Action::Show);
        finish(&mut app, task).await;
        assert!(app.explorer.in_archive());
        let _ = app.update(palette::open(Mode::Class(1 - id)));
        let task = app.palette_event(palette::Action::Choose(1));
        finish(&mut app, task).await;
        assert!(!app.explorer.in_archive());
        assert_eq!(app.explorer.selected, Some(1 - id));
    }
    #[tokio::test]
    async fn crash_restores_only_unsaved_editor_and_discard_is_final() {
        use text_editor::{Action as A, Cursor, Edit, Position};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("example.apk");
        let dir = tmp.path().join("session");
        fixture(&path, "v1");
        let mut app = open(&path).await;
        app.session = Some(dir.clone());
        let id = app.explorer.selected.unwrap();
        let _ = app.work_event(work::Action::Pin(id));
        let _ = app.browse(browser::Action::Zoom(1));
        let _ = app.extra_event(extra::Action::Mark(id, 1));
        let _ = app.explorer_event(Event::Toggle);
        let _ = app.explorer_event(Event::Edit(A::Edit(Edit::Paste(Arc::new(
            "# привет\n".into(),
        )))));
        let cursor = Cursor {
            position: Position { line: 1, column: 3 },
            selection: None,
        };
        app.explorer.editor.as_mut().unwrap().move_to(cursor);
        let text = app.explorer.editor.as_ref().unwrap().text();
        app.checkpoint().unwrap();
        assert!(app.explorer.edits.is_empty());
        let path_draft = recovery::file(&dir, app.explorer.index.as_ref().unwrap());
        let _ = app.explorer_event(Event::Edit(A::Edit(Edit::Insert('x'))));
        app.checkpoint().unwrap();
        std::fs::write(&path_draft, b"{").unwrap();
        drop(app);
        let mut app = App::new();
        let task = app.restore(dir.clone());
        finish(&mut app, task).await;
        let e = &app.explorer;
        assert!(e.dirty && e.pinned(id));
        assert!(e.library.marks.contains(&(id, 1)));
        assert_eq!(e.browser.zoom, 1);
        assert_eq!(e.editor.as_ref().unwrap().text(), text);
        assert_eq!(
            e.editor.as_ref().unwrap().cursor().position,
            cursor.position
        );
        assert!(e.edits.is_empty());
        assert!(app.toast.is_some());
        let _ = app.work_event(work::Action::CloseCurrent);
        let _ = app.work_event(work::Action::Resolve(false));
        drop(app);
        let mut next = App::new();
        let task = next.restore(dir);
        finish(&mut next, task).await;
        assert!(!next.explorer.dirty);
        assert_ne!(next.explorer.editor.as_ref().unwrap().text(), text);
    }
    #[tokio::test]
    async fn recovery_is_scoped_to_apk_and_cleared_on_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.apk");
        let dir = tmp.path().join("session");
        fixture(&path, "original");
        let mut app = open(&path).await;
        app.session = Some(dir.clone());
        let _ = app.explorer_event(Event::Toggle);
        let _ = app.explorer_event(Event::Edit(text_editor::Action::Edit(
            text_editor::Edit::Insert('#'),
        )));
        app.checkpoint().unwrap();
        let index = app.explorer.index.clone().unwrap();
        assert!(recovery::load(&dir, &index).unwrap().is_some());
        fixture(&path, "completely different");
        let other = Index::open(&path).unwrap();
        assert!(recovery::load(&dir, &other).unwrap().is_none());
        assert!(app.save_editor());
        assert!(recovery::load(&dir, &index).unwrap().is_none());
    }
    #[test]
    fn large_class_split_reuses_java_source() {
        let mut app = App::new();
        let mut code = String::from(".class public Ldemo/Mega;\n.super Ljava/lang/Object;\n");
        for n in 0..2000 {
            code.push_str(&format!(
                ".method public static task{n}()V\n    .locals 0\n    return-void\n.end method\n"
            ));
        }
        let e = &mut app.explorer;
        e.source = Some(Arc::new(Source::new(code).unwrap()));
        e.browser.split = true;
        e.rebuild_split();
        let ptr = e.browser.other.as_ref().unwrap().src.text.as_ptr();
        let _ = app.explorer_event(Event::SwitchView);
        let java = app.explorer.java.as_ref().unwrap();
        assert_eq!(java.source.text.as_ptr(), ptr);
        assert!(java.source.text.contains("task1999"));
        assert!(app.explorer.browser.other.is_none());
    }
    #[tokio::test]
    async fn tabs_save_restore_and_close() {
        use work::Action as W;
        let dir = tempfile::tempdir().unwrap();
        let apk = dir.path().join("multi.apk");
        fixture(&apk, "demo");
        let mut app = open(&apk).await;
        let session = dir.path().join("session");
        app.session = Some(session.clone());
        let first = app.explorer.selected.unwrap();
        let _ = app.work_event(W::Replace);
        let _ = app.work_event(W::Query("call()V".into()));
        let _ = app.work_event(W::With("newCall()V".into()));
        let _ = app.work_event(W::Apply(true));
        assert!(app.work_prompt());
        assert!(!app.explorer.dirty);
        let _ = app.view();
        let _ = app.work_event(W::Resolve(true));
        assert!(app.explorer.dirty);
        let _ = app.update(crate::palette::open(crate::palette::Mode::Classes));
        let _ = app.view();
        let name = app.explorer.tab_name(1 - first).to_owned();
        let _ = app.palette_event(crate::palette::Action::Query(name));
        let task = app.palette_event(crate::palette::Action::Accept);
        finish(&mut app, task).await;
        assert_eq!(app.explorer.work.tabs.len(), 2);
        assert!(app.explorer.edits[&first].contains("newCall()V"));
        let _ = app.work_event(W::Full);
        assert!(app.explorer.fullscreen());
        let _ = app.view();
        let _ = app.work_event(W::Escape);
        let _ = app.work_event(W::Pin(first));
        let _ = app.extra_event(extra::Action::Ratio(0.63));
        let _ = app.work_event(W::Press(first));
        let _ = app.work_event(W::Drop(1 - first));
        assert_eq!(app.explorer.work.tabs[1].id, first);
        app.rail = true;
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let task = restored.restore(session);
        finish(&mut restored, task).await;
        assert!(restored.rail);
        assert_eq!(restored.explorer.work.tabs[1].id, first);
        assert!(restored.explorer.pinned(first));
        assert_eq!(restored.explorer.ratio, 0.63);
        assert_eq!(restored.explorer.work.tabs.len(), 2);
        let task = restored.work_event(W::Next(true));
        finish(&mut restored, task).await;
        assert_eq!(restored.explorer.selected, Some(first));
        assert!(
            restored
                .explorer
                .editor
                .as_ref()
                .unwrap()
                .text()
                .contains("newCall()V")
        );
        let _ = restored.work_event(W::Query("newCall()V".into()));
        let _ = restored.work_event(W::With("savedCall()V".into()));
        let _ = restored.work_event(W::Apply(false));
        let _ = restored.work_event(W::CloseCurrent);
        assert!(restored.work_prompt());
        let task = restored.work_event(W::Resolve(true));
        finish(&mut restored, task).await;
        assert_eq!(restored.explorer.selected, Some(1 - first));
        assert_eq!(restored.explorer.work.tabs.len(), 1);
        assert!(restored.explorer.edits[&first].contains("savedCall()V"));
        let _ = restored.update(crate::palette::open(crate::palette::Mode::Edited));
        let _ = restored.view();
        let task = restored.palette_event(crate::palette::Action::Accept);
        finish(&mut restored, task).await;
        assert_eq!(restored.explorer.selected, Some(first));
        assert!(restored.explorer.review.diff.is_some());
        let _ = restored.view();
    }
    #[tokio::test]
    async fn library_jump_method_export_and_panels() {
        use extra::Action as X;
        let dir = tempfile::tempdir().unwrap();
        let apk = dir.path().join("sample.apk");
        fixture(&apk, "demo");
        let session = dir.path().join("session");
        let mut app = open(&apk).await;
        app.session = Some(session.clone());
        let id = app.explorer.selected.unwrap();
        let n = app.explorer.browser.outline[0].0;
        let _ = app.extra_event(X::Mark(id, n));
        let _ = app.extra_event(X::Width(301.));
        let _ = app.extra_event(X::ToggleMap);
        let _ = app.extra_event(X::Go(id, n));
        let _ = app.explorer_event(Event::Layout(layout::Change::Fold(n)));
        let method = app.explorer.method_text().unwrap();
        assert!(method.starts_with(".method ") && method.ends_with(".end method"));
        assert!(app.explorer.crumb(id).contains("call()V"));
        let java = app.explorer.java_text().unwrap();
        assert!(java.contains("class A"));
        let output = dir.path().join(extra::file_name("demo.A"));
        extra::write_java(output.clone().into(), &java)
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(output).unwrap(), java);
        assert!(extra::write_java(apk.clone().into(), &java).await.is_err());
        let _ = app.browse(browser::Action::Split);
        assert_eq!(java, app.explorer.java_text().unwrap());
        let task = app.explorer_event(Event::Select(1 - id));
        finish(&mut app, task).await;
        assert_eq!(app.explorer.library.recent, [1 - id, id]);
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let task = restored.restore(session);
        finish(&mut restored, task).await;
        assert!(restored.explorer.library.marks.contains(&(id, n)));
        assert_eq!(restored.explorer.panel_width(), 301.);
        assert!(restored.explorer.no_map);
        for tab in [browser::Tab::Marks, browser::Tab::Recent] {
            let _ = restored.browse(browser::Action::Tab(tab));
            let _ = restored.view();
        }
        let task = restored.extra_event(X::Go(id, n));
        finish(&mut restored, task).await;
        assert_eq!(restored.explorer.matches, [n]);
        assert_eq!(restored.explorer.library.recent, [id, 1 - id]);
        let _ = restored.extra_event(X::Mark(id, n));
        assert!(restored.explorer.library.marks.is_empty());
        let _ = restored.extra_event(X::ToggleMap);
        let _ = restored.extra_event(X::Map(0., 535.));
        assert_eq!(restored.explorer.matches, [0]);
        let _ = restored.extra_event(X::Map(1., 535.));
        assert_eq!(
            restored.explorer.matches[0] + 1,
            restored.explorer.source.as_ref().unwrap().rows.len()
        );
    }
    #[tokio::test]
    async fn class_history_split_zoom_and_outline() {
        use browser::{Action as B, Tab};
        let dir = tempfile::tempdir().unwrap();
        let apk = dir.path().join("input.apk");
        fixture(&apk, "demo");
        let mut app = open(&apk).await;
        app.session = Some(dir.path().join("session"));
        let start = app.explorer.selected.unwrap();
        let _ = app.browse(B::Tab(Tab::Packages));
        let _ = app.browse(B::Folder("demo".into()));
        let _ = app.view();
        let _ = app.browse(B::Tab(Tab::Outline));
        let member = app.explorer.browser.outline[0].0;
        let _ = app.browse(B::Member(member));
        assert!(selected(&app.explorer).starts_with(".method"));
        let _ = app.browse(B::Split);
        let _ = app.view();
        assert!(app.explorer.browser.split);
        let java = app.explorer.browser.other.as_ref().unwrap();
        let row = java.highlight.unwrap();
        assert_eq!(java.map.smali_line(row + 1), Some(member + 1));
        app.explorer.browser.second.offset.y = 21.;
        let _ = app.browse(B::JavaLine(row));
        assert_eq!(app.explorer.browser.second.offset.y, 21.);
        assert_eq!(app.explorer.matches, [member]);
        let _ = app.browse(B::Zoom(1));
        let _ = app.browse(B::Control(true));
        let _ = app.view();
        let _ = app.browse(B::Control(false));
        assert!(app.explorer.height() > LINE);
        let task = app.explorer_event(Event::Select(1 - start));
        finish(&mut app, task).await;
        assert_eq!(app.explorer.selected, Some(1 - start));
        let task = app.browse(B::History(true));
        finish(&mut app, task).await;
        assert_eq!(app.explorer.selected, Some(start));
        assert_eq!(app.explorer.matches, [member]);
        assert!(app.explorer.browser.other.is_some());
        let task = app.browse(B::History(false));
        finish(&mut app, task).await;
        assert_eq!(app.explorer.selected, Some(1 - start));
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let task = restored.restore(app.session.clone().unwrap());
        finish(&mut restored, task).await;
        assert_eq!(restored.explorer.browser.zoom, 1);
        assert!(restored.explorer.browser.other.is_some());
        let _ = restored.browse(B::Zoom(0));
        assert_eq!(restored.explorer.height(), LINE);
    }
    #[tokio::test]
    async fn java_styles_preserve_position_reports_and_session() {
        use pulse_dex::JavaStyle::*;
        let tmp = tempfile::tempdir().unwrap();
        let apk = tmp.path().join("two.apk");
        fixture(&apk, "original");
        let mut app = open(&apk).await;
        let dir = tmp.path().join("state");
        app.session = Some(dir.clone());
        let _ = app.browse(browser::Action::Split);
        let header = *app.explorer.layout.methods.keys().next().unwrap();
        let _ = app.browse(browser::Action::Member(header));
        let _ = app.extra_event(extra::Action::Style(Conservative));
        let _ = app.browse(browser::Action::Reports);
        let _ = app.view();
        let e = &app.explorer;
        let map = e.java_map().unwrap();
        assert_eq!(map.method_reports()[0].smali_line, header + 1);
        assert_eq!(e.matches, [header]);
        assert_eq!(
            e.browser.other.as_ref().unwrap().highlight.unwrap() + 1,
            map.java_line(header + 1).unwrap()
        );
        let java = e.copy_as(true).unwrap();
        assert!(e.java_text().unwrap().contains(&java));
        let _ = app.explorer_event(Event::SwitchView);
        let _ = app.extra_event(extra::Action::Style(Readable));
        let _ = app.extra_event(extra::Action::Style(Conservative));
        let e = &app.explorer;
        assert!(e.java.is_some());
        assert_eq!(e.smali_row(e.active_row()), header);
        assert_eq!(e.copy_as(true).unwrap(), java);
        assert!(e.copy_as(false).unwrap().contains(".end method"));
        let expected = e.java_text().unwrap();
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let task = restored.restore(dir);
        finish(&mut restored, task).await;
        assert_eq!(restored.explorer.java_style, Conservative);
        assert_eq!(restored.explorer.java_text().unwrap(), expected);
    }

    #[test]
    fn java_directory_export_uses_edits_and_cleans_up_on_cancel() {
        let tmp = tempfile::tempdir().unwrap();
        let apk = tmp.path().join("input.apk");
        fixture(&apk, "original");
        let idx = Index::open(&apk).unwrap();
        let id = idx.classes.iter().position(|c| c.name == "demo.Z").unwrap();
        let edited = idx.source(id).unwrap().replace("original", "updated");
        let edits = Edits::from([(id, edited.clone())]);
        let out = tmp.path().join("out");
        std::fs::create_dir(&out).unwrap();
        let token = CancellationToken::default();
        token.cancel();
        let style = pulse_dex::JavaStyle::Conservative;
        let mut job = Job::new(token, |_| {});
        assert!(export_all(&mut job, &apk, &out, style, &idx, &edits, false).is_err());
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
        let mut job = Job::new(Default::default(), |_| {});
        let folder = export_all(&mut job, &apk, &out, style, &idx, &edits, false).unwrap();
        let text = std::fs::read_to_string(folder.join("classes.jsonl")).unwrap();
        let records: Vec<serde_json::Value> = text
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(records.len(), 2);
        for r in records {
            let code = std::fs::read_to_string(folder.join(r["file"].as_str().unwrap())).unwrap();
            assert_eq!(r["style"], "Conservative");
            assert_eq!(r["methods"].as_array().unwrap().len(), 1);
            if r["class"] == "Ldemo/Z;" {
                assert_eq!(r["edited"], true);
                assert_eq!(
                    code,
                    pulse_dex::java_view_with_style(&edited, style)
                        .unwrap()
                        .text
                );
                assert!(code.contains("updated"));
            } else {
                assert_eq!(r["dex"], "classes2.dex");
                assert_eq!(r["edited"], false);
                assert!(code.contains("class A"));
            }
        }
        let mut e = Explorer {
            index: Some(Arc::new(idx)),
            selected: Some(id),
            edits: Arc::new(edits),
            source: Some(Arc::new(Source::new(edited).unwrap())),
            ..Default::default()
        };
        e.original = Some(Arc::new(
            Source::new(e.index.as_ref().unwrap().source(id).unwrap()).unwrap(),
        ));
        assert!(e.java_text().unwrap().contains("updated"));
    }
    #[tokio::test]
    async fn display_preferences_roundtrip_without_source_changes() {
        let dir = tempfile::tempdir().unwrap();
        let apk = dir.path().join("input.apk");
        fixture(&apk, "demo");
        let session = dir.path().join("session");
        let mut app = open(&apk).await;
        app.session = Some(session.clone());
        let original = app.explorer.source.clone().unwrap();
        for change in [
            layout::Change::Format(true),
            layout::Change::Hide(true),
            layout::Change::All(true),
        ] {
            let _ = app.explorer_event(Event::Layout(change));
        }
        assert_eq!(app.explorer.layout.folded.len(), 1);
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let task = restored.restore(session);
        finish(&mut restored, task).await;
        let e = &restored.explorer;
        assert!(e.layout.hide && e.layout.formatted);
        assert_eq!(e.layout.folded.len(), 1);
        assert_eq!(e.source.as_ref().unwrap().text, original.text);
        assert!(!e.has_changes());
        let _ = restored.explorer_event(Event::Find("invoke-static".into()));
        assert!(restored.explorer.layout.folded.is_empty());
        assert!(selected(&restored.explorer).contains("invoke-static"));
    }
    #[tokio::test]
    async fn global_java_hits_and_definition_keep_java() {
        let tmp = tempfile::tempdir().unwrap();
        let apk = tmp.path().join("java.apk");
        fixture(&apk, "demoValue");
        let mut app = open(&apk).await;
        send(&mut app, Action::JavaScope).await;
        send(&mut app, Action::Query("Z.RUN(".into())).await;
        send(&mut app, Action::Search).await;
        assert_eq!(app.explorer.tools.report.as_ref().unwrap().count, 1);
        send(&mut app, Action::Open(0)).await;
        let e = &app.explorer;
        let row = e.matches[0];
        let at = e
            .java
            .as_ref()
            .unwrap()
            .source
            .line(row)
            .find("run")
            .unwrap();
        let _ = app.browse(browser::Action::Control(true));
        send(&mut app, Action::Token(row, false, at..at + 3)).await;
        assert_eq!(app.explorer.selected, Some(1));
        assert!(app.explorer.java.is_some());
        let task = app.browse(browser::Action::History(true));
        finish(&mut app, task).await;
        assert_eq!(app.explorer.selected, Some(0));
        assert!(app.explorer.java.is_some());
    }
    #[tokio::test]
    async fn java_overlay_and_ambiguous_calls() {
        let tmp = tempfile::tempdir().unwrap();
        let apk = tmp.path().join("java.apk");
        fixture(&apk, "demoValue");
        let mut app = open(&apk).await;
        let idx = app.explorer.index.clone().unwrap();
        let changed = idx.source(1).unwrap().replace("demoValue", "editedValue");
        app.explorer.edits = Arc::new(Edits::from([(1, changed)]));
        send(&mut app, Action::JavaScope).await;
        send(&mut app, Action::Query("editedValue".into())).await;
        send(&mut app, Action::Search).await;
        send(&mut app, Action::Open(0)).await;
        assert!(
            app.explorer
                .java
                .as_ref()
                .unwrap()
                .source
                .line(app.explorer.matches[0])
                .contains("editedValue")
        );
        let smali=Source::new(".method public foo()V\n invoke-static {}, Ldemo/Z;->run()V\n invoke-static {v0}, Ldemo/Z;->run(I)V\n return-void\n.end method".into()).unwrap();
        let keys = java_symbols(&smali, 3, "Ldemo/A;", "run", true, &idx);
        assert_eq!(keys, ["Ldemo/Z;->run()V", "Ldemo/Z;->run(I)V"]);
    }
    #[tokio::test]
    async fn quick_open_uses_current_tab_and_checks_smali() {
        let tmp = tempfile::tempdir().unwrap();
        let apk = tmp.path().join("quick.apk");
        fixture(&apk, "demo");
        let mut app = open(&apk).await;
        let t = app.update(Msg::Explorer(Event::Select(0)));
        finish(&mut app, t).await;
        assert_eq!(app.explorer.class_ids("ldemo/a;"), vec![0]);
        assert_eq!(app.explorer.class_ids("demo/z"), vec![1]);
        assert_eq!(
            line_symbol("Ldemo/A;", "invoke-static {}, Ldemo/Z;->run()V").as_deref(),
            Some("Ldemo/Z;->run()V")
        );
        let before = app.explorer.work.tabs.len();
        let name = app.explorer.tab_name(1).to_owned();
        let _ = app.update(palette::open(palette::Mode::Quick));
        let _ = app.update(Msg::Palette(palette::Action::Query(name)));
        let t = app.update(Msg::Palette(palette::Action::Accept));
        finish(&mut app, t).await;
        assert_eq!(app.explorer.selected, Some(1));
        assert_eq!(app.explorer.work.tabs.len(), before);
        let t = app.update(review::msg(review::Action::Problems));
        finish(&mut app, t).await;
        assert!(app.explorer.problems);
        assert!(app.explorer.review.error_line().is_none());
        let _ = app.view();
        let _ = app.update(review::msg(review::Action::Problems));
        assert!(!app.explorer.problems);
        let _ = app.update(studio::msg(studio::Action::Show));
        assert!(app.explorer.dock_animating());
        assert!(app.explorer.dock_hidden());
    }
    #[tokio::test]
    async fn background_split_and_appearance() {
        let tmp = tempfile::tempdir().unwrap();
        let apk = tmp.path().join("java.apk");
        fixture(&apk, "demoValue");
        let mut app = open(&apk).await;
        let task = app.update(Msg::Explorer(Event::Select(0)));
        finish(&mut app, task).await;
        let task = app.update(browser::msg(browser::Action::Split));
        finish(&mut app, task).await;
        let _ = app.browse(browser::Action::JavaLine(2));
        let other = app.explorer.browser.other.as_ref().unwrap();
        assert!(other.linked(2, true));
        assert!(other.linked(other.map.smali_line(3).unwrap() - 1, false));
        for q in 0..3 {
            let _ = app.browse(browser::Action::Quality(q));
            assert_eq!(app.explorer.browser.quality, Some(q));
            let _ = app.view();
        }
        use appearance::Action::*;
        for a in [Panel, Font, Spacing, Colors, Imports, Full] {
            let _ = app.update(Msg::Explorer(Event::Appearance(a)));
            let _ = app.view();
        }
        let prefs = app.explorer.prefs;
        assert!(prefs.full && prefs.collapse && prefs.mono && prefs.spacing == 1);
        assert_eq!(
            serde_json::from_str::<appearance::Prefs>(&serde_json::to_string(&prefs).unwrap())
                .unwrap()
                .font(),
            prefs.font()
        );
    }
    #[tokio::test]
    async fn fullscreen_exits_when_leaving_code() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.apk");
        fixture(&path, "hello");
        let mut app = open(&path).await;
        let task = app.update(Msg::Explorer(Event::Select(0)));
        finish(&mut app, task).await;
        let _ = app.update(Msg::Explorer(Event::Work(work::Action::Full)));
        assert!(app.explorer.fullscreen());
        let _ = app.update(Msg::Page(crate::Page::About));
        assert!(!app.explorer.fullscreen());
    }
    #[tokio::test]
    async fn double_click_follows_method_across_dex() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.apk");
        fixture(&path, "hello");
        let mut app = open(&path).await;
        send(&mut app, Action::Scope(Scope::Line)).await;
        send(&mut app, Action::Query("invoke-static".into())).await;
        send(&mut app, Action::Search).await;
        send(&mut app, Action::Open(0)).await;
        let row = app.explorer.matches[0];
        let col = selected(&app.explorer).find("run").unwrap() + 1;
        for _ in 0..2 {
            let task = app.selection_event(selection::Action::Press(
                false,
                selection::Pos(row, col),
                col,
                iced::Point::new(50., 20.),
                false,
            ));
            finish(&mut app, task).await;
            let _ = app.selection_event(selection::Action::Release);
        }
        assert!(!app.explorer.browser.ctrl);
        assert!(selected(&app.explorer).starts_with(".method"));
        assert_eq!(app.explorer.work.tabs.len(), 1);
    }
    #[tokio::test]
    async fn multidex_navigation_java_search_and_diff() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.apk");
        let new = dir.path().join("new.apk");
        fixture(&old, "before");
        fixture(&new, "after");
        let mut app = open(&new).await;
        for (scope, q) in [
            (Scope::Class, "demo.A"),
            (Scope::Method, "run"),
            (Scope::String, "after"),
            (Scope::Line, "invoke-static"),
        ] {
            send(&mut app, Action::Scope(scope)).await;
            send(&mut app, Action::Query(q.into())).await;
            send(&mut app, Action::Search).await;
            assert_eq!(app.explorer.tools.report.as_ref().unwrap().count, 1);
            send(&mut app, Action::Open(0)).await;
        }
        assert!(selected(&app.explorer).contains("invoke-static"));
        let row = app.explorer.matches[0];
        send(&mut app, Action::Pick(row)).await;
        assert_eq!(app.explorer.tools.symbol, "Ldemo/Z;->run()V");
        let offset = selected(&app.explorer).find("run").unwrap();
        send(&mut app, Action::Token(row, false, offset..offset + 3)).await;
        assert_eq!(app.explorer.occurrence, "run");
        let _ = app.browse(browser::Action::Control(true));
        send(&mut app, Action::Token(row, false, offset..offset + 3)).await;
        let _ = app.browse(browser::Action::Control(false));
        assert_eq!(app.explorer.work.tabs.len(), 1);
        assert!(app.explorer.occurrence.is_empty());
        assert!(selected(&app.explorer).starts_with(".method"));
        assert!(app.explorer.copy_as(true).unwrap().contains("run("));
        assert!(app.explorer.copy_as(false).unwrap().contains("run()V"));
        assert_eq!(app.explorer.selected, Some(1));
        let at = app.explorer.matches[0];
        let _ = app.explorer_event(Event::SwitchView);
        assert!(
            app.explorer
                .visible_source()
                .unwrap()
                .text
                .contains("after")
        );
        assert!(app.explorer.java.is_some());
        assert!(app.explorer.copy_as(false).unwrap().contains("run()V"));
        let _ = app.explorer_event(Event::SwitchView);
        assert_eq!(app.explorer.matches, [at]);
        send(&mut app, Action::Lookup(true)).await;
        send(&mut app, Action::Open(0)).await;
        assert!(selected(&app.explorer).contains("invoke-static"));
        let epoch = app.explorer.epoch;
        send(&mut app, Action::Baseline(epoch, Some(old))).await;
        assert_eq!(app.explorer.tools.report.as_ref().unwrap().count, 2);
        send(&mut app, Action::Open(1)).await;
        assert!(selected(&app.explorer).contains("run()V"));
    }
    #[tokio::test]
    async fn index_progress_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.apk");
        fixture(&path, "demo");
        let mut entries = Vec::new();
        assert!(
            Index::open_with_progress(&path, |i, n| {
                entries.push((i, n));
                i == 0
            })
            .is_err()
        );
        assert_eq!(entries, [(0, 2), (1, 2)]);
        let token = CancellationToken::default();
        let mut events = Vec::new();
        let mut job = Job::new(token.clone(), |p| {
            events.push((p.item, p.completed, p.total));
            token.cancel()
        });
        assert!(job.search(&path, Scope::Class, "demo", |_| Ok(())).is_err());
        drop(job);
        assert_eq!(events[0], ("classes.dex".to_owned(), 0, 1));
    }
    #[tokio::test]
    async fn cancelled_and_stale_results_are_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.apk");
        fixture(&path, "demo");
        let mut app = open(&path).await;
        send(&mut app, Action::Query("demo".into())).await;
        let task = app.tools_event(Action::Search);
        let _ = app.tools_event(Action::Cancel);
        finish(&mut app, task).await;
        assert!(app.explorer.tools.report.is_none() && !app.explorer.working());
        let task = app.tools_event(Action::Search);
        app.explorer.reset();
        finish(&mut app, task).await;
        assert!(app.explorer.tools.report.is_none());
    }
    #[tokio::test]
    #[ignore = "requires PULSE_TEST_APK and space for a full Java export"]
    async fn real_java_export() {
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let mut app = open(&path).await;
        let epoch = app.explorer.epoch;
        let task = app.tools_event(Action::ExportFolder(epoch, temp.path().to_owned()));
        assert!(app.explorer.working());
        finish(&mut app, task).await;
        assert!(!app.explorer.working());
        let message = app.explorer.tools.message.as_ref().unwrap();
        let root = Path::new(
            message
                .strip_prefix("✓ ")
                .unwrap_or_else(|| panic!("{message}")),
        );
        assert!(root.starts_with(temp.path()));
        let index = app.explorer.index.as_ref().unwrap();
        let mut seen = std::collections::HashSet::new();
        let mut methods = 0;
        let file = std::fs::File::open(root.join("classes.jsonl")).unwrap();
        use std::io::BufRead;
        for line in std::io::BufReader::new(file).lines() {
            let r: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
            assert!(
                root.join(r["file"].as_str().unwrap())
                    .metadata()
                    .unwrap()
                    .len()
                    > 0
            );
            assert!(seen.insert((
                r["dex"].as_str().unwrap().to_owned(),
                r["class"].as_str().unwrap().to_owned()
            )));
            methods += r["methods"].as_array().unwrap().len();
        }
        assert_eq!(seen.len(), index.classes.len());
        for c in &index.classes {
            assert!(seen.contains(&(
                index.dex_names[c.dex].clone(),
                format!("L{};", c.name.replace('.', "/"))
            )));
        }
        eprintln!(
            "Verified {} classes and {} method reports",
            seen.len(),
            methods
        );
    }

    #[tokio::test]
    #[ignore = "requires PULSE_TEST_APK"]
    async fn real_java_global_search() {
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let mut app = open(&path).await;
        send(&mut app, Action::JavaScope).await;
        send(&mut app, Action::Query("class ".into())).await;
        send(&mut app, Action::Search).await;
        let report = app.explorer.tools.report.as_ref().unwrap();
        assert!(report.count > 0);
        assert_eq!(report.entries.len(), report.count.min(LIMIT));
        let i = report.entries.len() - 1;
        eprintln!(
            "{} classes, {} Java matches",
            app.explorer.index.as_ref().unwrap().classes.len(),
            report.count
        );
        send(&mut app, Action::Open(i)).await;
        let e = &app.explorer;
        assert!(
            e.java
                .as_ref()
                .unwrap()
                .source
                .line(e.matches[0])
                .to_lowercase()
                .contains("class ")
        );
    }
    #[tokio::test]
    #[ignore = "requires PULSE_TEST_APK"]
    async fn real_code_explorer() {
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let mut app = open(&path).await;
        let idx = app.explorer.index.clone().unwrap();
        let id = idx
            .classes
            .iter()
            .position(|c| c.name.ends_with(".MainActivity"))
            .unwrap_or(idx.classes.len() / 2);
        let name = idx.classes[id].name.clone();
        send(&mut app, Action::Scope(Scope::Class)).await;
        send(&mut app, Action::Query(name.clone())).await;
        send(&mut app, Action::Search).await;
        let pos = app
            .explorer
            .tools
            .report
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .position(|r| r.resolve(&idx) == Some(id))
            .unwrap();
        send(&mut app, Action::Open(pos)).await;
        assert_eq!(app.explorer.selected, Some(id));
        let original = app.explorer.source.clone().unwrap();
        let _ = app.browse(browser::Action::Tab(browser::Tab::Packages));
        let _ = app.view();
        let _ = app.browse(browser::Action::Tab(browser::Tab::Outline));
        let _ = app.browse(browser::Action::Split);
        assert!(app.explorer.browser.other.is_some());
        let _ = app.view();
        if let Some(&(n, _)) = app.explorer.browser.outline.first() {
            let _ = app.browse(browser::Action::Member(n));
            assert!(
                app.explorer
                    .browser
                    .other
                    .as_ref()
                    .unwrap()
                    .highlight
                    .is_some()
            );
        }
        for style in [
            pulse_dex::JavaStyle::Conservative,
            pulse_dex::JavaStyle::Readable,
        ] {
            let _ = app.extra_event(extra::Action::Style(style));
            let _ = app.browse(browser::Action::Reports);
            let _ = app.view();
            let view = app.explorer.java_map().unwrap();
            for method in view.method_reports() {
                let n = method.smali_line;
                assert!(
                    original.line(n - 1).contains(&method.signature),
                    "{}",
                    method.signature
                );
                assert!(view.java_line(n).is_some());
            }
            assert_eq!(
                app.explorer.java_text().unwrap(),
                idx.java(id, style).unwrap().text
            );
        }
        let header = *app.explorer.layout.methods.keys().next().unwrap();
        let _ = app.tools_event(Action::Pick(header));
        let smali = app.explorer.copy_as(false).unwrap();
        assert!(smali.starts_with(".method ") && smali.trim_end().ends_with(".end method"));
        let java_method = app.explorer.copy_as(true).unwrap();
        assert!(!java_method.trim().is_empty());
        let point = iced::Point::new(80., 80.);
        let _ = app.selection_event(selection::Action::Press(
            false,
            selection::Pos(header, 1),
            1,
            point,
            true,
        ));
        assert!(app.context_open());
        let _ = app.view();
        let _ = app.selection_event(selection::Action::Dismiss);
        let temp = tempfile::tempdir().unwrap();
        let java = app.explorer.java_text().unwrap();
        assert!(java.contains(&java_method));
        let path_out = temp.path().join(extra::file_name(&name));
        extra::write_java(path_out.clone().into(), &java)
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(path_out).unwrap(), java);
        let _ = app.extra_event(extra::Action::Map(0.5, 535.));
        let line = app.explorer.matches[0];
        let _ = app.extra_event(extra::Action::Mark(id, line));
        let _ = app.browse(browser::Action::Tab(browser::Tab::Marks));
        let _ = app.view();
        let _ = app.extra_event(extra::Action::Go(id, line));
        assert_eq!(app.explorer.matches, [line]);
        let _ = app.extra_event(extra::Action::Mark(id, line));
        let _ = app.browse(browser::Action::Split);
        for change in [
            layout::Change::Format(true),
            layout::Change::Hide(true),
            layout::Change::All(true),
        ] {
            let _ = app.explorer_event(Event::Layout(change));
            let _ = app.view();
        }
        let methods = app.explorer.layout.methods.len();
        let _ = app.explorer_event(Event::Layout(layout::Change::All(false)));
        assert_eq!(app.explorer.source.as_ref().unwrap().text, original.text);
        let _ = app.explorer_event(Event::SwitchView);
        let _ = app.explorer_event(Event::Layout(layout::Change::All(true)));
        let _ = app.view();
        eprintln!(
            "Folded {} Smali methods and {} Java methods",
            methods,
            app.explorer.layout.folded.len()
        );
        assert!(
            app.explorer.java.is_some(),
            "{:?}",
            app.explorer.tools.message
        );
        let _ = app.explorer_event(Event::SwitchView);
        // Exercise the actual editor and diff on the indexed class without saving to disk.
        let _ = app.explorer_event(Event::Toggle);
        let _ = app.explorer_event(Event::Edit(text_editor::Action::Edit(
            text_editor::Edit::Paste(Arc::new("# test\n".into())),
        )));
        let diff = app.review_event(review::Action::Diff);
        finish(&mut app, diff).await;
        assert!(app.explorer.review.diff.is_some());
        let _ = app.view();
        let _ = app.work_event(work::Action::Travel(false));
        assert_eq!(app.explorer.editor.as_ref().unwrap().text(), original.text);
        let _ = app.work_event(work::Action::Travel(true));
        assert!(app.explorer.dirty);
        let _ = app.work_event(work::Action::Travel(false));
        assert!(!app.explorer.dirty);
        let _ = app.explorer_event(Event::Toggle);
        if std::env::var_os("PULSE_TEST_FULL_INDEX").is_some() {
            send(&mut app, Action::Symbol(name.clone())).await;
            send(&mut app, Action::Lookup(false)).await;
            assert_eq!(app.explorer.tools.report.as_ref().unwrap().count, 1);
            send(&mut app, Action::Lookup(true)).await;
            eprintln!(
                "{} references",
                app.explorer.tools.report.as_ref().unwrap().count
            );
            let epoch = app.explorer.epoch;
            send(&mut app, Action::Baseline(epoch, Some(path))).await;
            assert_eq!(app.explorer.tools.report.as_ref().unwrap().count, 0);
        }
        eprintln!(
            "{} classes, {} dex, {name}",
            idx.classes.len(),
            idx.dex_names.len()
        );
    }
}
