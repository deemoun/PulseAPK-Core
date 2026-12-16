// Only the distributed, self-contained PulseDebugFixture has this script slot.
// The desktop never runs the chosen JavaScript or installs a runtime in other apps.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const FIXTURE: &str = "9c57f3416e642a1d030dbb04f2b026d111fe92e9624c213fa8fd90415fb2dae3";
pub const SAMPLE: &str =
    include_str!("../../../../tests/tools/PulseDebugFixture/scripts/hello-world.js");
const BRIDGE: &str = include_str!("../../../../tests/tools/PulseDebugFixture/scripts/bridge.js");
const CHECK: &str = include_str!("../../../../tests/tools/PulseDebugFixture/check.js");
const TITLE: &str = include_str!("../../../../tests/tools/PulseDebugFixture/Greeting.smali");

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Version,
    Hello,
    File(PathBuf),
}

fn verified_bytes(input: &Path) -> Result<Vec<u8>, String> {
    // Skip hashing unrelated APKs. The digest remains authoritative.
    if !fs::metadata(input).is_ok_and(|m| m.is_file() && m.len() == 10_109_786) {
        return Err("ScriptFixtureOnly".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(input)
        .and_then(|f| f.take(16 * 1024 * 1024).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != FIXTURE {
        return Err("ScriptFixtureOnly".into());
    }
    Ok(bytes)
}

pub fn supports_scripts(input: &Path) -> bool {
    verified_bytes(input).is_ok()
}

pub(super) fn snapshot(input: &Path, temp: &Path) -> Result<PathBuf, String> {
    let bytes = verified_bytes(input)?;
    let path = temp.join("PulseDebugFixture.apk");
    fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

fn read_script(path: &Path) -> Result<String, String> {
    if !path.is_absolute()
        || !path.is_file()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("js"))
    {
        return Err("ScriptInvalid".into());
    }
    let mut src = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(262145).read_to_string(&mut src))
        .map_err(|_| "ScriptInvalid")?;
    if src.trim().is_empty() || src.len() > 262144 || src.contains('\0') {
        return Err("ScriptInvalid".into());
    }
    Ok(src)
}

pub(super) fn apply(root: &Path, mode: &Mode) -> Result<(), String> {
    let src = match mode {
        Mode::Version => return Ok(()),
        Mode::Hello => SAMPLE.to_owned(),
        Mode::File(path) => read_script(path)?,
    };
    let script = root.join("lib/arm64-v8a/libcheck.so");
    let main = root.join("smali/000002_org_pulse_fixture_MainActivity.smali");
    let mut code = fs::read_to_string(&main).map_err(|_| "ScriptFixtureOnly")?;
    let title = r#"const-string v3, "Pulse debug fixture\n""#;
    let original = CHECK.replace("\r\n", "\n");
    if code.matches(title).count() != 1
        || fs::read_to_string(&script).map_err(|_| "ScriptFixtureOnly")? != original
    {
        return Err("ScriptFixtureOnly".into());
    }
    let call = "invoke-direct {p0}, Lorg/pulse/fixture/MainActivity;->pulseTitle()Ljava/lang/String;\n    move-result-object v3";
    code = code.replace(title, call);
    code.push('\n');
    code.push_str(TITLE);
    let reply = "File.writeAllText(base + 'reply', state);";
    let check = original.replace(
        reply,
        &format!("PulseFixture.render(step);\n            {reply}"),
    );
    let bundle = format!("{BRIDGE}\n{check}\n;(() => {{\n{src}\n}})();\n");
    fs::write(main, code)
        .and_then(|_| fs::write(script, bundle))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unrelated_apks_and_invalid_scripts() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("test.js");
        for bytes in [vec![], vec![255], vec![b'x'; 262145], vec![0]] {
            fs::write(&file, bytes).unwrap();
            assert!(read_script(&file).is_err());
        }
        fs::write(&file, SAMPLE).unwrap();
        assert_eq!(read_script(&file).unwrap(), SAMPLE);
        assert!(snapshot(&file, temp.path()).is_err());
    }
}
