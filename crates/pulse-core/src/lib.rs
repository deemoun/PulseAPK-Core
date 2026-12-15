use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
    pub use_apktool: bool,
    pub frida_diagnostics: bool,
    pub frida_fixture_debug: bool,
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
            use_apktool: false,
            frida_diagnostics: false,
            frida_fixture_debug: false,
            frida_sdk_path: String::new(),
            theme_mode: "dark_mode".into(),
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
