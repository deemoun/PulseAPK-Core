use pulse_core::Settings;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn android_sdk() -> Option<PathBuf> {
    std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .or_else(|| {
            if cfg!(windows) {
                dirs::data_local_dir().map(|p| p.join("Android/Sdk"))
            } else {
                dirs::home_dir().map(|p| {
                    p.join(if cfg!(target_os = "macos") {
                        "Library/Android/sdk"
                    } else {
                        "Android/Sdk"
                    })
                })
            }
        })
}
pub fn sdk_signer() -> Option<PathBuf> {
    let sdk = android_sdk()?;
    if !sdk.is_absolute() {
        return None;
    }
    fs::read_dir(sdk.join("build-tools"))
        .ok()?
        .flatten()
        .filter_map(|dir| {
            let version = semver::Version::parse(dir.file_name().to_str()?).ok()?;
            let jar = dir.path().join("lib/apksigner.jar");
            jar.is_file().then_some((version, jar))
        })
        .max()
        .map(|v| v.1)
}
pub fn root() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .map(|p| p.join("PulseAPK"))
        .ok_or_else(|| io::Error::other("No user data directory available"))
}

pub fn load(root: &Path, legacy: Option<&Path>) -> io::Result<(Settings, String)> {
    let current = root.join("rust/settings.json");
    let preview = root.join("rust-preview/settings.json");
    let stable = root.join("settings.json");
    let mut prefs = Settings::default();
    let mut source = "Using default settings.".to_owned();
    for file in [
        Some(current.as_path()),
        Some(preview.as_path()),
        Some(stable.as_path()),
        legacy,
    ]
    .into_iter()
    .flatten()
    {
        if !file.try_exists()? {
            continue;
        }
        let bytes = fs::read(file)?;
        prefs = serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(&bytes))
            .map_err(|e| io::Error::other(format!("{}: {e}", file.display())))?;
        source = format!("Loaded {}", file.display());
        break;
    }
    // An imported compatibility preference must never activate Java.
    if prefs.custom_keystore.is_some() {
        prefs.use_uber_signer = false;
        prefs.use_uber_debug_key = false;
    }
    if prefs.use_uber_debug_key {
        prefs.use_uber_signer = false;
    }
    for (value, name) in [
        (&mut prefs.apktool_path, "apktool.jar"),
        (&mut prefs.ubersign_path, "ubersigner.jar"),
    ] {
        let jar = ["rust/tools", "rust-preview/tools", "tools"]
            .into_iter()
            .map(|dir| root.join(dir).join(name))
            .find(|file| file.is_file());
        let Some(jar) = jar else { continue };
        if value.is_empty() || value == name {
            *value = jar.display().to_string()
        }
    }
    if prefs.adb_path.is_empty() {
        let sdk = android_sdk();
        if let Some(p) = sdk
            .map(|p| {
                p.join("platform-tools")
                    .join(if cfg!(windows) { "adb.exe" } else { "adb" })
            })
            .filter(|p| p.is_file())
        {
            prefs.adb_path = p.display().to_string()
        }
    }
    Ok((prefs, source))
}

pub fn save(root: &Path, prefs: &Settings) -> io::Result<()> {
    let folder = root.join("rust");
    fs::create_dir_all(&folder)?;
    let mut temp = tempfile::NamedTempFile::new_in(&folder)?;
    serde_json::to_writer_pretty(&mut temp, prefs)?;
    temp.as_file().sync_all()?;
    temp.persist(folder.join("settings.json"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_previous_settings_without_overwriting_them() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("rust-preview");
        fs::create_dir(&legacy).unwrap();
        let data = br#"{"SelectedLanguage":"de-DE","Future":123}"#;
        fs::write(legacy.join("settings.json"), data).unwrap();
        let (mut settings, _) = load(root.path(), None).unwrap();
        assert_eq!(settings.selected_language, "de-DE");
        settings.selected_language = "es-ES".into();
        save(root.path(), &settings).unwrap();
        let (saved, _) = load(root.path(), None).unwrap();
        assert_eq!(saved.selected_language, "es-ES");
        assert_eq!(saved.extra["Future"], 123);
        assert_eq!(fs::read(legacy.join("settings.json")).unwrap(), data);
    }

    #[test]
    fn rust_preserves_legacy_data_and_unknown_keys() {
        let root = tempfile::tempdir().unwrap();
        let stable = root.path().join("settings.json");
        let original=br#"{"SelectedLanguage":"ar","Future":42,"IsDeviceToolsEnabled":true,"ApktoolPath":"tools/custom.jar"}"#;
        fs::write(&stable, original).unwrap();
        let (mut settings, _) = load(root.path(), None).unwrap();
        assert!(!settings.is_device_tools_enabled);
        assert_eq!(settings.apktool_path, "tools/custom.jar");
        settings.is_device_tools_enabled = true;
        save(root.path(), &settings).unwrap();
        let (preview, _) = load(root.path(), None).unwrap();
        assert!(preview.is_device_tools_enabled);
        assert_eq!(preview.extra["Future"], 42);
        assert_eq!(preview.selected_language, "ar");
        assert_eq!(fs::read(stable).unwrap(), original);
    }

    #[test]
    fn legacy_flags_and_cached_paths_do_not_opt_in() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("rust")).unwrap();
        fs::write(root.path().join("rust/settings.json"),
            br#"{"NativeApk":false,"NativeSigning":false,"IsDeviceToolsEnabled":true,"JavaPath":"java","ApktoolPath":"legacy.jar"}"#).unwrap();
        let (mut prefs, _) = load(root.path(), None).unwrap();
        assert!(!prefs.use_apktool && !prefs.use_uber_signer && !prefs.is_device_tools_enabled);
        assert_eq!(prefs.apktool_path, "legacy.jar");
        assert_eq!(prefs.dex_mode, pulse_core::DexMode::Balanced);
        prefs.dex_mode = pulse_core::DexMode::LowMemory;
        prefs.use_apktool = true;
        save(root.path(), &prefs).unwrap();
        let (saved, _) = load(root.path(), None).unwrap();
        assert!(saved.use_apktool && !saved.use_uber_signer);
        assert_eq!(saved.dex_mode, pulse_core::DexMode::LowMemory);
    }

    #[test]
    fn malformed_profile_is_reported_and_untouched() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("settings.json");
        fs::write(&file, b"{").unwrap();
        assert!(load(root.path(), None).is_err());
        assert_eq!(fs::read(file).unwrap(), b"{");
    }
}
