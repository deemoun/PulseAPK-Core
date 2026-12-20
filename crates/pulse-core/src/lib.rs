use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DexMode {
    Auto,
    Fast,
    LowMemory,
    #[default]
    #[serde(other)]
    Balanced,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Settings {
    pub apktool_path: String,
    pub ubersign_path: String,
    pub adb_path: String,
    pub java_path: String,
    #[serde(rename = "UseAdb")]
    pub is_device_tools_enabled: bool,
    pub selected_language: String,
    pub decode_sources: bool,
    pub decode_resources: bool,
    pub extract_to_apk_folder: bool,
    pub sign_apk: bool,
    pub use_uber_signer: bool,
    pub use_uber_debug_key: bool,
    pub custom_keystore: Option<CustomKeystore>,
    pub use_apktool: bool,
    pub dex_mode: DexMode,
    pub frida_diagnostics: bool,
    pub frida_fixture_debug: bool,
    pub fixture_scripts: bool,
    pub frida_sdk_path: String,
    pub theme_mode: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            apktool_path: String::new(),
            ubersign_path: String::new(),
            adb_path: String::new(),
            java_path: String::new(),
            is_device_tools_enabled: false,
            selected_language: "en-US".into(),
            decode_sources: true,
            decode_resources: true,
            extract_to_apk_folder: false,
            sign_apk: true,
            use_uber_signer: false,
            use_uber_debug_key: false,
            custom_keystore: None,
            use_apktool: false,
            dex_mode: DexMode::default(),
            frida_diagnostics: false,
            frida_fixture_debug: false,
            fixture_scripts: false,
            frida_sdk_path: String::new(),
            theme_mode: "cyberpunk".into(),
            extra: Default::default(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Decode,
    Patch,
    Build,
    Sign,
    Devices,
    DeviceInfo,
    Check,
}
#[derive(Debug)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<std::ffi::OsString>,
}
#[derive(Debug)]
pub struct Step {
    pub name: &'static str,
    pub command: CommandSpec,
    pub expected: Option<PathBuf>,
}

// A settings snapshot is cloned into async jobs. Keep one zeroizing copy
// of each credential, including while a signing job is running.
#[derive(Clone, Default)]
pub struct Password(std::sync::Arc<zeroize::Zeroizing<String>>);
impl From<String> for Password {
    fn from(value: String) -> Self {
        Self(std::sync::Arc::new(zeroize::Zeroizing::new(value)))
    }
}
impl Password {
    pub fn expose(&self) -> &str {
        self.0.as_str()
    }
}
impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct CustomKeystore {
    pub path: String,
    pub alias: String,
    #[serde(skip)]
    pub store_password: Password,
    #[serde(skip)]
    pub key_password: Password,
}

#[test]
fn credentials_are_session_only() {
    let cfg = Settings {
        custom_keystore: Some(CustomKeystore {
            path: "test.jks".into(),
            alias: "test".into(),
            store_password: "store-secret".to_string().into(),
            key_password: "key-secret".to_string().into(),
        }),
        ..Default::default()
    };
    let json = serde_json::to_string(&cfg).unwrap();
    assert!(!json.contains("secret") && !format!("{cfg:?}").contains("secret"));
    let restored: Settings = serde_json::from_str(&json).unwrap();
    let k = restored.custom_keystore.unwrap();
    assert_eq!(k.alias, "test");
    assert!(k.store_password.expose().is_empty() && k.key_password.expose().is_empty());
}
