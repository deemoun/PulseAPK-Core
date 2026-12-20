//! Read standard Apktool folders without starting Apktool or Java.
use super::*;
use std::{collections::BTreeMap, process::Command};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Metadata {
    sdk_info: BTreeMap<String, String>,
    version_info: BTreeMap<String, Option<String>>,
    resources_info: Package,
    package_info: Package,
    do_not_compress: Vec<String>,
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Package {
    package_id: Option<u8>,
    forced_package_id: Option<u8>,
    rename_manifest_package: Option<String>,
}

fn sdk_file(dir: &str, name: &str) -> Result<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let default = if cfg!(windows) {
        dirs::data_local_dir()
            .unwrap_or_default()
            .join("Android/Sdk")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Android/sdk")
    } else {
        home.join("Android/Sdk")
    };
    for root in [
        std::env::var_os("ANDROID_HOME").map(PathBuf::from),
        std::env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
        Some(default),
    ]
    .into_iter()
    .flatten()
    .filter(|p| p.is_absolute())
    {
        let Ok(items) = root.join(dir).read_dir() else {
            continue;
        };
        if let Some((_, p)) = items
            .flatten()
            .filter_map(|e| {
                let key = e
                    .file_name()
                    .to_str()?
                    .trim_start_matches("android-")
                    .split('.')
                    .map(str::parse::<u32>)
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .ok()?;
                let p = e.path().join(name);
                p.is_file().then_some((key, p))
            })
            .max()
        {
            return Ok(p);
        }
    }
    Err(format!("Missing Android SDK {dir}/{name}. Install SDK Build-Tools and an Android platform, then set ANDROID_HOME.").into())
}

// Preserve resource IDs embedded in DEX. SDK AAPT2 rejects generated names
// such as $avd_* in public.xml, but supports them in its stable ID map.
fn prepare(root: &Path, tmp: &Path, link: &mut Command) -> Result<PathBuf> {
    let res = root.join("res");
    let public = res.join("values/public.xml");
    if !public.is_file() {
        return Ok(res);
    }
    let manifest = fs::read_to_string(root.join("AndroidManifest.xml"))?;
    let doc = roxmltree::Document::parse(&manifest)?;
    let pkg = doc
        .root_element()
        .attribute("package")
        .ok_or("Missing manifest package")?;
    let xml = fs::read_to_string(&public)?;
    let ids = tmp.join("ids.txt");
    let mapping = pulse_dex::ResourceIds::parse(&xml)?.stable_ids(pkg)?;
    File::create_new(&ids)?.write_all(mapping.as_bytes())?;
    link.arg("--stable-ids").arg(ids);
    let staged = tmp.join("res");
    let mut dirs = vec![res.clone()];
    while let Some(dir) = dirs.pop() {
        fs::create_dir(staged.join(dir.strip_prefix(&res)?))?;
        for entry in dir.read_dir()? {
            let path = entry?.path();
            if path.is_dir() {
                dirs.push(path)
            } else if path != public {
                fs::copy(&path, staged.join(path.strip_prefix(&res)?))?;
            }
        }
    }
    Ok(staged)
}

fn compile(cmd: &mut Command) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd.output()?;
    if out.status.success() {
        return Ok(());
    }
    let msg = String::from_utf8_lossy(&out.stderr);
    Err(format!(
        "AAPT2 ({}): {}",
        out.status,
        msg.chars().take(4000).collect::<String>()
    )
    .into())
}

impl Metadata {
    pub(super) fn read(root: &Path) -> Result<Self> {
        let file = File::open(root.join("apktool.yml"))?;
        if file.metadata()?.len() > 4 * 1024 * 1024 {
            return Err("apktool.yml too large".into());
        }
        Ok(serde_yaml_ng::from_reader(file).map_err(|e| format!("apktool.yml: {e}"))?)
    }
    pub(super) fn stored(&self, name: &str) -> bool {
        self.do_not_compress
            .iter()
            .any(|s| s == name || name.rsplit_once('.').is_some_and(|(_, ext)| ext == s))
    }
    pub(super) fn resources(&self, root: &Path, tmp: &Path) -> Result<Option<PathBuf>> {
        if root.join("resources.arsc").is_file() {
            let mut magic = [0; 4];
            File::open(root.join("AndroidManifest.xml"))?.read_exact(&mut magic)?;
            if magic != [3, 0, 8, 0] {
                return Err("Expected binary AndroidManifest.xml with raw resources.arsc".into());
            }
            return Ok(None);
        }
        let tool = sdk_file(
            "build-tools",
            if cfg!(windows) { "aapt2.exe" } else { "aapt2" },
        )?;
        let framework = sdk_file("platforms", "android.jar")?;
        let output = tmp.join("resources.apk");
        let mut link = Command::new(&tool);
        link.arg("link")
            .arg("-I")
            .arg(framework)
            .arg("--manifest")
            .arg(root.join("AndroidManifest.xml"))
            .args([
                "--no-auto-version",
                "--no-version-vectors",
                "--no-version-transitions",
                "--no-resource-deduping",
                "--no-resource-removal",
                "--allow-reserved-package-id",
            ])
            .arg("-o")
            .arg(&output);
        if let Some(id) = self
            .resources_info
            .package_id
            .or(self.package_info.forced_package_id)
        {
            link.arg("--package-id").arg(id.to_string());
        }
        for (flag, value) in [
            ("--min-sdk-version", self.sdk_info.get("minSdkVersion")),
            (
                "--target-sdk-version",
                self.sdk_info.get("targetSdkVersion"),
            ),
            (
                "--version-code",
                self.version_info
                    .get("versionCode")
                    .and_then(Option::as_ref),
            ),
            (
                "--version-name",
                self.version_info
                    .get("versionName")
                    .and_then(Option::as_ref),
            ),
            (
                "--rename-manifest-package",
                self.package_info.rename_manifest_package.as_ref(),
            ),
        ] {
            if let Some(s) = value {
                if s.starts_with(['@', '-']) {
                    return Err(format!("Unsupported apktool.yml value for {flag}").into());
                }
                link.arg(flag).arg(s);
            }
        }
        if root.join("res").is_dir() {
            let flat = tmp.join("compiled.zip");
            compile(
                Command::new(tool)
                    .args(["compile", "--legacy", "--dir"])
                    .arg(prepare(root, tmp, &mut link)?)
                    .arg("-o")
                    .arg(&flat),
            )?;
            link.arg(flat);
        }
        compile(&mut link)?;
        Ok(Some(output))
    }
    pub(super) fn payload(
        &self,
        root: &Path,
        linked: Option<PathBuf>,
        zip: &mut ZipWriter<io::BufWriter<File>>,
        names: &mut BTreeSet<String>,
    ) -> Result<()> {
        let mut add = |name: &str, src: &mut dyn Read, stored: bool| -> Result<()> {
            safe(&portable_member(name))?;
            if signature(name) {
                return Ok(());
            }
            if !names.insert(name.to_owned()) {
                return Err(format!("Duplicate APK entry {name}").into());
            }
            let opt = if stored || self.stored(name) || name == "resources.arsc" {
                SimpleFileOptions::default()
                    .compression_method(Method::Stored)
                    .with_alignment(4)
            } else {
                SimpleFileOptions::default().compression_method(Method::Deflated)
            };
            zip.start_file(name, opt)?;
            io::copy(src, zip)?;
            Ok(())
        };
        if let Some(path) = linked {
            let mut archive = ZipArchive::new(File::open(path)?)?;
            archive.by_name("AndroidManifest.xml")?;
            for i in 0..archive.len() {
                let mut f = archive.by_index(i)?;
                let name = f.name()?.into_owned();
                let stored = f.compression() == Method::Stored;
                add(&name, &mut f, stored)?;
            }
        }
        let unknown = root.join("unknown");
        if unknown.is_dir() {
            let mut dirs = vec![unknown.clone()];
            while let Some(dir) = dirs.pop() {
                for item in dir.read_dir()? {
                    let path = item?.path();
                    if path.is_dir() {
                        dirs.push(path);
                        continue;
                    }
                    let name = path
                        .strip_prefix(&unknown)?
                        .to_str()
                        .ok_or("Invalid APK filename")?
                        .replace(std::path::MAIN_SEPARATOR, "/");
                    if dex(&name)
                        || matches!(name.as_str(), "AndroidManifest.xml" | "resources.arsc")
                    {
                        return Err("Unexpected APK payload in unknown/".into());
                    }
                    add(&name, &mut File::open(path)?, false)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_folder_build_preserves_unknown_and_ignores_old_signatures() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("input");
        fs::create_dir_all(root.join("unknown/META-INF"))?;
        fs::write(
            root.join("apktool.yml"),
            "version: 3.0.2\ndoNotCompress:\n- blob\n",
        )?;
        fs::write(root.join("AndroidManifest.xml"), [3, 0, 8, 0])?;
        fs::write(root.join("resources.arsc"), b"raw")?;
        fs::write(root.join("unknown/item.blob"), b"abc")?;
        fs::write(root.join("unknown/META-INF/OLD.SF"), b"old")?;
        assert_eq!(build_engine(&root, false), Some(BuildEngine::Imported));
        assert_eq!(build_engine(&root, true), Some(BuildEngine::Apktool));
        let out = tmp.path().join("built.apk");
        build(&root, &out)?;
        let mut apk = ZipArchive::new(File::open(out)?)?;
        assert_eq!(apk.len(), 3);
        assert_eq!(apk.by_name("item.blob")?.compression(), Method::Stored);
        assert_eq!(io::read_to_string(apk.by_name("item.blob")?)?, "abc");
        assert!(apk.by_name("META-INF/OLD.SF").is_err());
        Ok(())
    }

    #[test]
    fn baksmali_method_name_and_char_are_preserved() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        fs::create_dir(tmp.path().join("smali"))?;
        fs::write(tmp.path().join("apktool.yml"), "version: 3.0.2")?;
        fs::write(
            tmp.path().join("smali/A.smali"),
            r#".class public LA;
.super Ljava/lang/Object;
.field public static final MAX:C = '\udbff'
.field public static final INF:D = Infinity

.method public static declared-synchronized preload()V
    .locals 0
    return-void
.end method
"#,
        )?;
        let mut bytes = Vec::new();
        pulse_dex::ApktoolFolder::open(tmp.path())?.build(
            pulse_dex::BuildOptions {
                strict: true,
                ..Default::default()
            },
            |name, data| {
                assert_eq!(name, "classes.dex");
                bytes.extend_from_slice(data);
                Ok(())
            },
        )?;
        let dex = pulse_dex::DexFile::from_bytes(&bytes)?;
        assert_eq!(dex.version(), 35);
        let smali = dex.smali_at(0)?;
        assert!(
            smali.contains(" preload()V") && smali.contains("declared-synchronized"),
            "{smali}"
        );
        Ok(())
    }

    #[test]
    fn mixed_import_preserves_raw_dex_and_checks_duplicate_classes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("import");
        fs::create_dir_all(root.join("smali"))?;
        fs::write(
            root.join("apktool.yml"),
            "sdkInfo:\n  minSdkVersion: '24'\n",
        )?;
        fs::write(root.join("AndroidManifest.xml"), [3, 0, 8, 0])?;
        fs::write(root.join("resources.arsc"), b"raw")?;
        let class = ".class public LExample;\n.super Ljava/lang/Object;\n";
        let src = root.join("smali/A.smali");
        fs::write(&src, class)?;
        let raw = pulse_dex::assemble(&[class.replace("Example", "Secondary")])?;
        fs::write(root.join("classes2.dex"), &raw)?;
        for mode in [
            pulse_core::DexMode::Fast,
            pulse_core::DexMode::Balanced,
            pulse_core::DexMode::LowMemory,
        ] {
            let apk = tmp.path().join(format!("{mode:?}.apk"));
            build_mode(&root, &apk, mode, None)?;
            let mut zip = ZipArchive::new(File::open(apk)?)?;
            let mut main = Vec::new();
            zip.by_name("classes.dex")?.read_to_end(&mut main)?;
            assert_eq!(pulse_dex::DexFile::from_vec(main)?.version(), 37);
            let mut second = Vec::new();
            zip.by_name("classes2.dex")?.read_to_end(&mut second)?;
            assert_eq!(second, raw);
        }
        fs::write(src, class.replace("Example", "Secondary"))?;
        let bad = tmp.path().join("bad.apk");
        assert!(build(&root, &bad).is_err());
        assert!(!bad.exists());
        Ok(())
    }

    #[test]
    fn public_ids_survive_generated_names_without_editing_input() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("src");
        fs::create_dir_all(root.join("res/values"))?;
        fs::write(
            root.join("AndroidManifest.xml"),
            r#"<manifest package="org.test"/>"#,
        )?;
        let public = root.join("res/values/public.xml");
        fs::write(
            &public,
            r#"<resources><public type="drawable" name="$avd" id="0x7f080001"/></resources>"#,
        )?;
        let staged = prepare(&root, tmp.path(), &mut Command::new("unused"))?;
        assert!(public.is_file() && !staged.join("values/public.xml").exists());
        assert_eq!(
            fs::read_to_string(tmp.path().join("ids.txt"))?,
            "org.test:drawable/$avd = 0x7f080001\n"
        );
        Ok(())
    }
}
