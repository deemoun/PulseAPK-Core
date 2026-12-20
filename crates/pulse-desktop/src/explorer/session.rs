use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Default, Serialize, Deserialize, Clone)]
pub(super) struct Bookmark {
    #[serde(default)]
    pub archive: archive::Saved,
    pub digest: String,
    pub selected: Option<usize>,
    pub filter: String,
    pub find: String,
    pub hit: usize,
    pub list: f32,
    pub x: f32,
    pub y: f32,
    pub editing: Option<usize>,
    #[serde(default)]
    pub column: usize,
    #[serde(default)]
    pub java: bool,
    #[serde(default)]
    pub formatted: bool,
    #[serde(default)]
    pub conservative: bool,
    #[serde(default)]
    pub prefs: appearance::Prefs,
    #[serde(default)]
    pub dock: studio::Dock,
    #[serde(default)]
    pub folded: Vec<usize>,
    #[serde(default)]
    pub hide: bool,
    #[serde(default)]
    pub zoom: i8,
    #[serde(default)]
    pub split: bool,
    #[serde(default)]
    pub tabs: Vec<work::Tab>,
    #[serde(default)]
    pub panel: f32,
    #[serde(default)]
    pub ratio: f32,
    #[serde(default)]
    pub no_map: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Session {
    #[serde(default)]
    keys: crate::bindings::Keys,
    page: usize,
    #[serde(default)]
    recent_apks: Vec<String>,
    #[serde(default)]
    builds: Vec<crate::build_ui::Record>,
    apk: String,
    project: String,
    unsigned: String,
    name: String,
    patch_name: String,
    #[serde(default)]
    patch: pulse_workflows::patch::Options,
    tabs: Vec<(usize, String, String)>,
    bookmark: Bookmark,
    #[serde(default)]
    resources: crate::resources::Saved,
    #[serde(default)]
    rail: bool,
}

pub(super) fn save(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing session directory"))?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut out = io::BufWriter::new(&mut file);
        serde_json::to_writer(&mut out, value)?;
        out.flush()?;
    }
    if file.as_file().metadata()?.len() > 64 * 1024 * 1024 {
        return Err(io::Error::other("Editor storage limit exceeded"));
    }

    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

pub(super) fn read<T: serde::de::DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    let file = match fs::File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        other => other?,
    };
    if file.metadata()?.len() > 64 * 1024 * 1024 {
        return Err(io::Error::other("Editor storage limit exceeded"));
    }
    serde_json::from_reader(io::BufReader::new(file)).map_err(io::Error::other)
}

fn number(page: Page) -> usize {
    navigation::PAGES
        .iter()
        .position(|p| p.0 == page)
        .unwrap_or_default()
}
impl App {
    pub(crate) fn boot() -> (Self, Task<Msg>) {
        let mut app = Self::new();
        let task = match profile::root() {
            Ok(path) => app.restore(path.join("rust")),
            Err(e) => {
                app.status = e.to_string();
                Task::none()
            }
        };
        let task = match std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(|a| a.to_str())
        {
            Some(arg) if crate::import::bundle(std::path::Path::new(arg)) => {
                Task::batch([task, app.open_bundle(arg.into())])
            }
            Some("--explore-code") => app.navigate(Explore),
            Some("--apk-analyser") => app.navigate(Reports),
            Some("--settings") => app.navigate(Tool(Job::Check)),
            _ => task,
        };
        let dir = app.session.clone();
        let check = Task::perform(
            async move {
                pulse_platform::updates::check(env!("CARGO_PKG_VERSION"), dir.as_deref()).await
            },
            Msg::ReleaseChecked,
        );
        let overview = app.load_overview();
        (app, Task::batch([task, check, overview]))
    }
    pub(crate) fn restore(&mut self, dir: PathBuf) -> Task<Msg> {
        self.session = Some(dir.clone());
        let current = dir.join("session.json");
        let backup = dir.join("previous.json");
        let state: Session = match read::<Session>(&current) {
            Ok(s) => {
                if current.is_file()
                    && let Err(e) = save(&backup, &s)
                {
                    self.status = e.to_string();
                }
                s
            }
            Err(_)
                if backup.is_file()
                    && let Ok(s) = read::<Session>(&backup) =>
            {
                self.status = self.tr("SessionRecovered").into();
                s
            }
            Err(e) => {
                self.status = e.to_string();
                return Task::none();
            }
        };
        self.keys = state.keys.validated();
        self.explorer.prefs = state.bookmark.prefs;
        self.explorer.browser.zoom = state.bookmark.zoom.clamp(-3, 12);
        self.rail = state.rail;
        self.build_history = state.builds.into_iter().take(12).collect();
        self.recent_apks = state
            .recent_apks
            .into_iter()
            .filter(|p| Path::new(p).is_file())
            .take(10)
            .collect();
        if !self.apk.is_empty() && self.apk != state.apk {
            return Task::none();
        }
        if Path::new(&state.apk).is_file() {
            self.apk = state.apk;
            self.resources.restore(state.resources);

            self.patch = state.patch;
            self.explorer.resume = Some(state.bookmark);
        }
        if Path::new(&state.project).is_dir() {
            self.project = state.project
        }
        if Path::new(&state.unsigned).is_file() {
            self.unsigned = state.unsigned
        }
        if !state.name.is_empty() {
            self.name = state.name
        }
        if !state.patch_name.is_empty() {
            self.patch_name = state.patch_name
        }
        for (id, folder, filter) in state.tabs {
            let Some(&(page, ..)) = navigation::PAGES.get(id) else {
                continue;
            };
            let folder = if Path::new(&folder).is_dir() {
                folder
            } else {
                String::new()
            };
            if page == self.page {
                self.folder = folder;
                self.console_filter = filter
            } else {
                self.tabs.push((
                    page,
                    navigation::TabState {
                        folder,
                        filter,
                        ..Default::default()
                    },
                ))
            }
        }
        if let Some(&(page, ..)) = navigation::PAGES.get(state.page) {
            return self.navigate(page);
        }
        Task::none()
    }

    pub(crate) fn save_library(&mut self) -> io::Result<()> {
        let Some(dir) = &self.session else {
            return Ok(());
        };
        let e = &mut self.explorer;
        if let Some(idx) = &e.index
            && e.library_dirty
        {
            save(&extra::Library::path(dir, idx), &e.library)?;
            e.library_dirty = false;
        }
        Ok(())
    }
    pub(crate) fn checkpoint(&mut self) -> io::Result<()> {
        if let Some(dir) = &self.session {
            self.explorer.checkpoint_draft(dir)?;
        }
        self.save_library()?;
        let Some(dir) = &self.session else {
            return Ok(());
        };
        self.explorer.remember_tab();
        let e = &self.explorer;
        let bookmark = e.resume.clone().unwrap_or_else(|| Bookmark {
            archive: e.archive.save(),
            digest: e
                .index
                .as_ref()
                .map(|i| i.digest.clone())
                .unwrap_or_default(),
            selected: e.selected,
            filter: e.filter.clone(),
            find: e.find.clone(),
            hit: e.hit,
            list: e.files.offset.y,
            x: e.code.offset.x,
            y: e.code.offset.y,
            java: e.java.is_some(),
            formatted: e.layout.formatted,
            prefs: e.prefs,
            dock: e.dock,
            conservative: e.java_style == pulse_dex::JavaStyle::Conservative,
            folded: e.layout.folded.iter().copied().collect(),
            hide: e.layout.hide,
            zoom: e.browser.zoom,
            split: e.browser.split,
            tabs: e.work.tabs.clone(),
            panel: e.panel,
            ratio: e.ratio,
            no_map: e.no_map,
            column: e.editor.as_ref().map_or(0, |c| c.cursor().position.column),
            editing: e.editor.as_ref().map(|c| c.cursor().position.line),
        });
        let mut tabs = vec![(
            number(self.page),
            self.folder.clone(),
            self.console_filter.clone(),
        )];
        tabs.extend(
            self.tabs
                .iter()
                .map(|(page, t)| (number(*page), t.folder.clone(), t.filter.clone())),
        );
        let state = Session {
            keys: self.keys.clone(),
            recent_apks: self.recent_apks.clone(),
            builds: self.build_history.clone(),
            apk: self.apk.clone(),
            project: self.project.clone(),
            unsigned: self.unsigned.clone(),
            name: self.name.clone(),
            patch_name: self.patch_name.clone(),
            patch: self.patch.clone(),
            page: number(self.page),
            tabs,
            bookmark,
            resources: self.resources.snapshot(),
            rail: self.rail,
        };
        let bytes = serde_json::to_vec(&state)?;
        if bytes != self.last_session {
            save(&dir.join("session.json"), &state)?;
            self.last_session = bytes;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_330_profile_and_session() {
        use pulse_platform::profile;
        // Saved by PulseAPK 3.3.0. Relocate the sample paths for each test run.
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("rust");
        fs::create_dir(&dir).unwrap();
        let apk = root.join("F-Droid.apk");
        fs::write(&apk, b"fixture").unwrap();
        let project = root.join("project");
        fs::create_dir(&project).unwrap();
        fs::write(
            dir.join("settings.json"),
            include_str!("../../tests/fixtures/3.3.0/settings.json"),
        )
        .unwrap();
        let mut session: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/3.3.0/session.json")).unwrap();
        session["apk"] = serde_json::json!(apk);
        session["recent_apks"] = serde_json::json!([apk]);
        session["project"] = serde_json::json!(project);
        save(&dir.join("session.json"), &session).unwrap();
        for _ in 0..2 {
            let mut app = App::new();
            app.settings = profile::load(root, None).unwrap().0;
            let _ = app.restore(dir.clone());
            let settings = &app.settings;
            assert_eq!(settings.selected_language, "ru-RU");
            assert!(settings.use_apktool && settings.sign_apk && !settings.use_uber_signer);
            assert_eq!(settings.theme_mode, "nord");
            let key = settings.custom_keystore.as_ref().unwrap();
            assert_eq!(key.path, "keys/release.jks");
            assert_eq!(key.alias, "publisher");
            assert!(key.store_password.expose().is_empty() && key.key_password.expose().is_empty());
            assert_eq!(app.name, "Custom.apk");
            assert_eq!(app.apk, apk.to_string_lossy());
            assert_eq!(app.project, project.to_string_lossy());
            assert_eq!(app.recent_apks, vec![app.apk.clone()]);
            assert!(app.rail);
            assert_eq!(app.explorer.browser.zoom, 3);
            assert_eq!(app.console_filter, "test filter");
            profile::save(root, settings).unwrap();
            app.checkpoint().unwrap();
        }
    }

    #[test]
    fn upgrade_310_and_recover_last_good_session() {
        use pulse_platform::profile;
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("rust");
        let prefs = serde_json::json!({"SelectedLanguage":"ru-RU","ThemeMode":"light_mode","DecodeResources":false,"SignApk":false,"LegacyOption":42});
        save(&dir.join("settings.json"), &prefs).unwrap();
        let (settings, _) = profile::load(root.path(), None).unwrap();
        assert!(!settings.decode_resources && !settings.sign_apk);
        profile::save(root.path(), &settings).unwrap();
        let saved: serde_json::Value = read(&dir.join("settings.json")).unwrap();
        for (k, v) in prefs.as_object().unwrap() {
            assert_eq!(&saved[k], v);
        }
        let apk = dir.join("310.apk");
        fs::write(&apk, []).unwrap();
        let path = dir.join("session.json");
        save(&path,&serde_json::json!({"page":0,"apk":apk,"project":"","unsigned":"","name":"custom.apk","patch_name":"patched.apk","recent_apks":[apk],"tabs":[],"rail":true,"bookmark":{"digest":"abc","selected":0,"filter":"foo","find":"needle","hit":0,"list":0.0,"x":0.0,"y":0.0,"editing":null,"zoom":2}})).unwrap();
        let mut app = App::new();
        let _ = app.restore(dir.clone());
        assert!(app.rail);
        assert_eq!(app.explorer.resume.as_ref().unwrap().find, "needle");
        app.checkpoint().unwrap();
        fs::write(&path, b"{").unwrap();
        let mut restored = App::new();
        let _ = restored.restore(dir);
        assert_eq!(restored.name, "custom.apk");
        assert_eq!(restored.apk, apk.to_string_lossy());
        assert_eq!(restored.recent_apks.len(), 1);
        restored.checkpoint().unwrap();
        assert!(read::<Session>(&path).is_ok());
    }
    #[test]
    fn code_preferences_survive_restart_without_apk() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new();
        app.session = Some(dir.path().into());
        let _ = app.update(browser::msg(browser::Action::Zoom(2)));
        for a in [
            appearance::Action::Numbers(false),
            appearance::Action::AutoMap(false),
            appearance::Action::Smooth(false),
        ] {
            let _ = app.update(Msg::Explorer(Event::Appearance(a)));
        }
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let _ = restored.restore(dir.path().into());
        assert_eq!(restored.explorer.browser.zoom, 2);
        let p = restored.explorer.prefs;
        assert!(p.hide_numbers && p.keep_map && p.instant_wheel);
        let _ = restored.update(Msg::Archive(archive::Action::Reset));
        assert_eq!(restored.explorer.browser.zoom, 0);
        let p = restored.explorer.prefs;
        assert!(!p.hide_numbers && !p.keep_map && !p.instant_wheel);
    }
    #[test]
    fn restores_manifest_edits_but_never_script_selection() {
        let dir = tempfile::tempdir().unwrap();
        let apk = dir.path().join("app.apk");
        fs::write(&apk, b"fixture").unwrap();
        let mut app = App::new();
        app.session = Some(dir.path().into());
        app.apk = apk.display().to_string();
        app.patch.label = "QA".into();
        app.patch.code = "100".into();
        app.patch.mode = PatchMode::File("private.js".into());
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let _ = restored.restore(dir.path().into());
        assert_eq!(restored.patch.label, "QA");
        assert_eq!(restored.patch.code, "100");
        assert_eq!(restored.patch.mode, PatchMode::Version);
        let _ = restored.select_apk("another.apk".into());
        assert!(restored.patch.label.is_empty() && restored.patch.code.is_empty());
    }

    #[test]
    fn restores_tabs_and_skips_missing_inputs() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().to_owned();
        let mut app = App::new();
        app.session = Some(dir.clone());
        app.apk = dir.join("absent.apk").display().to_string();
        app.project = dir.display().to_string();
        app.name = "custom.apk".into();
        app.folder = app.project.clone();
        app.console = "transient log".into();
        app.console_filter = "decode".into();
        let _ = app.navigate(Tool(Job::Build));
        app.console_filter = "build".into();
        app.folder = dir.join("missing").display().to_string();
        app.checkpoint().unwrap();
        assert!(
            !fs::read_to_string(dir.join("session.json"))
                .unwrap()
                .contains("transient log")
        );
        let mut next = App::new();
        let _ = next.restore(dir.clone());
        assert_eq!(next.page, Tool(Job::Build));
        assert_eq!(next.name, app.name);
        assert!(next.apk.is_empty() && next.folder.is_empty());
        assert_eq!(next.console_filter, "build");
        let _ = next.navigate(Tool(Job::Decode));
        assert_eq!(next.folder, app.project);
        assert_eq!(next.console_filter, "decode");
        let mut explicit = App::new();
        explicit.apk = "explicit.apk".into();
        let _ = explicit.restore(dir);
        assert_eq!(explicit.apk, "explicit.apk");
        assert_eq!(explicit.page, Tool(Job::Decode));
    }
}
