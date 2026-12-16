// Native signing. Never log credentials or private key bytes.
use apk::{
    archive::ApkLayout,
    sign::{Keystore, Signer, SigningIdentity, verify},
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

// Public test identity distributed with Uber APK Signer 1.3.0. Never
// substitute a local key when compatibility was explicitly requested.
const UBER_CERT: &str = "1e08a903aef9c3a721510b64ec764d01d3d094eb954161b62544ea8f187b5953";
const UBER_STORE: &str = "161a0018f33277e842534f5443fdd36683359b4950f4dc006c1648895cb073b2";
const CACHE: &str = "rust/uber-1.3.0-debug.keystore";

fn shared_identity(bytes: &[u8]) -> Result<SigningIdentity> {
    use sha2::{Digest, Sha256};
    if format!("{:x}", Sha256::digest(bytes)) != UBER_STORE {
        return Err("UberKeyInvalid".into());
    }
    let store = Keystore::from_bytes(bytes, "android")?;
    let alias = store
        .aliases()
        .into_iter()
        .find(|name| name.eq_ignore_ascii_case("androiddebugkey"))
        .ok_or("UberKeyInvalid")?;
    let key = store.identity(&alias, None)?;
    let fingerprint = key.certificate().sha256_fingerprint();
    if hex_digest(&fingerprint) != UBER_CERT {
        return Err("UberKeyInvalid".into());
    }
    Ok(key)
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn cached_identity(path: &Path) -> Result<SigningIdentity> {
    let mut bytes = Zeroizing::new(Vec::new());
    File::open(path)?.take(4097).read_to_end(&mut bytes)?;
    shared_identity(&bytes)
}

fn compatible_identity(profile: &Path, source: &Path) -> Result<SigningIdentity> {
    let cache = profile.join(CACHE);
    if cache.try_exists()? {
        return cached_identity(&cache);
    }
    if !source.is_absolute() || !source.is_file() {
        return Err("UberKeyMissing".into());
    }
    // The JAR is read as data only. Check the exact same bytes we parse.
    let mut jar = Zeroizing::new(Vec::new());
    File::open(source)?
        .take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut jar)?;
    if !crate::tools::is_pinned_signer(&jar) {
        return Err("UberKeyInvalid".into());
    }
    let mut zip = zip::ZipArchive::new(io::Cursor::new(jar.as_slice()))?;
    let mut bytes = Zeroizing::new(Vec::new());
    zip.by_name("debug.keystore")?
        .take(4097)
        .read_to_end(&mut bytes)?;
    let key = shared_identity(&bytes)?;
    let folder = profile.join("rust");
    fs::create_dir_all(&folder)?;
    let mut tmp = tempfile::NamedTempFile::new_in(folder)?;
    tmp.write_all(&bytes)?;
    tmp.as_file().sync_all()?;
    match tmp.persist_noclobber(&cache) {
        Ok(_) => Ok(key),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => cached_identity(&cache),
        Err(e) => Err(e.into()),
    }
}

pub fn check_compatibility(source: &str) -> std::result::Result<(), String> {
    let profile = crate::profile::root().map_err(|e| e.to_string())?;
    compatible_identity(&profile, Path::new(source))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn identity(profile: &Path, android: &Path) -> Result<SigningIdentity> {
    let dir = profile.join("rust");
    let pem = dir.join("debug-identity.pem");
    // Keep an existing preview identity stable if the SDK is installed later.
    if pem.try_exists()? {
        return Ok(SigningIdentity::from_pem_file(&pem)?);
    }
    let previous = profile.join("rust-preview/debug-identity.pem");
    if previous.try_exists()? {
        return Ok(SigningIdentity::from_pem_file(&previous)?);
    }
    if android.try_exists()? {
        let store = Keystore::open(android, "android")?;
        let alias = store
            .aliases()
            .into_iter()
            .find(|a| a.eq_ignore_ascii_case("androiddebugkey"))
            .ok_or("Android debug alias missing")?;
        return Ok(store.identity(&alias, None)?);
    }
    fs::create_dir_all(&dir)?;
    let key = rcgen::KeyPair::generate()?;
    let mut params = rcgen::CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "PulseAPK Local Debug");
    let certificate = params.self_signed(&key)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    let private = Zeroizing::new(key.serialize_pem());
    writeln!(tmp, "{}\n{}", *private, certificate.pem())?;
    tmp.as_file().sync_all()?;
    match tmp.persist_noclobber(&pem) {
        Ok(_) => (),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    Ok(SigningIdentity::from_pem_file(pem)?)
}

fn custom_identity(config: &pulse_core::CustomKeystore) -> Result<SigningIdentity> {
    let path = Path::new(&config.path);
    if !path.is_absolute() || !path.is_file() {
        return Err("StorePathError".into());
    }
    if config.alias.trim().is_empty() {
        return Err("StoreAliasError".into());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    const MAX: u64 = 16 * 1024 * 1024;
    File::open(path)?.take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err("Keystore exceeds the 16 MiB size limit".into());
    }
    let store = Keystore::from_bytes(&bytes, config.store_password.expose())
        .map_err(|_| "StoreOpenError")?;
    if !store.aliases().contains(&config.alias) {
        return Err("StoreAliasError".into());
    }
    let pass = config.key_password.expose();
    store
        .identity(&config.alias, (!pass.is_empty()).then_some(pass))
        .map_err(|_| "StoreKeyError".into())
}

pub fn check_keystore(config: &pulse_core::CustomKeystore) -> std::result::Result<String, String> {
    custom_identity(config)
        .map(|key| hex_digest(&key.certificate().sha256_fingerprint()))
        .map_err(|e| e.to_string())
}

fn unsigned(input: &Path) -> Result<()> {
    let mut file = File::open(input)?;
    if ApkLayout::read(&mut file)?.signing_block.is_some() {
        return Err("AlreadySigned".into());
    }
    let apk = apk::Apk::open(input)?;
    if !apk.contains("AndroidManifest.xml") {
        return Err("InvalidApk".into());
    }
    for entry in apk.entries() {
        let name = entry.to_ascii_uppercase();
        if name.starts_with("META-INF/")
            && [".RSA", ".DSA", ".EC", ".SF"]
                .iter()
                .any(|ext| name.ends_with(ext))
        {
            return Err("AlreadySigned".into());
        }
    }
    Ok(())
}

fn aligned(path: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(File::open(path)?)?;
    for i in 0..archive.len() {
        let f = archive.by_index_raw(i)?;
        if f.is_dir() || f.compression() != zip::CompressionMethod::Stored {
            continue;
        }
        let name = f.name()?;
        let boundary = if name.starts_with("lib/") && name.ends_with(".so") {
            16384
        } else {
            4
        };
        if f.data_start().ok_or("Missing ZIP entry offset")? % boundary != 0 {
            return Err("Invalid APK alignment".into());
        }
    }
    Ok(())
}

fn perform(
    input: &Path,
    output: &Path,
    profile: &Path,
    android: &Path,
    compatibility: Option<&Path>,
    custom: Option<&pulse_core::CustomKeystore>,
) -> Result<String> {
    unsigned(input)?;
    let id = match (custom, compatibility) {
        (Some(config), _) => custom_identity(config)?,
        (None, Some(path)) => compatible_identity(profile, path)?,
        (None, None) => identity(profile, android)?,
    };
    let digest = id.certificate().sha256_fingerprint();
    let signer = Signer::new(id).native_library_page_size(apk::native::PageSize::SixteenKiB);
    signer.sign(input, output)?;
    aligned(output)?;
    let verified = verify(output)?;
    if verified.certificate().sha256_fingerprint() != digest {
        return Err("Unexpected signing certificate".into());
    }
    let hex = hex_digest(&digest);
    Ok(format!(
        "PulseAPK • {:?} • SHA-256 {hex}\n",
        verified.schemes
    ))
}

/// Output belongs to an unpublished job directory. Await the worker even when
/// cancelled to prevent a late write after directory cleanup.
pub async fn sign(
    settings: &pulse_core::Settings,
    input: PathBuf,
    output: PathBuf,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> std::result::Result<(), String> {
    if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Err("Cancelled".into());
    }
    let custom = settings.custom_keystore.clone();
    let compatibility = settings
        .use_uber_debug_key
        .then(|| PathBuf::from(&settings.ubersign_path));
    let result = tokio::task::spawn_blocking(move || -> Result<String> {
        let android = dirs::home_dir()
            .ok_or("Home directory unavailable")?
            .join(".android/debug.keystore");
        perform(
            &input,
            &output,
            &crate::profile::root()?,
            &android,
            compatibility.as_deref(),
            custom.as_ref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Err("Cancelled".into());
    }
    let _ = log.try_send(result.map_err(|e| e.to_string())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_compatibility_input_never_creates_a_key() {
        let root = tempfile::tempdir().unwrap();
        let archive = root.path().join("signer.jar");
        assert_eq!(
            compatible_identity(root.path(), &archive)
                .err()
                .unwrap()
                .to_string(),
            "UberKeyMissing"
        );
        fs::write(&archive, b"not a pinned archive").unwrap();
        assert_eq!(
            compatible_identity(root.path(), &archive)
                .err()
                .unwrap()
                .to_string(),
            "UberKeyInvalid"
        );
        assert!(!root.path().join("rust").exists());
    }

    #[test]
    #[ignore = "requires the pinned Uber APK Signer 1.3.0 JAR"]
    fn pinned_key_is_isolated_and_checked_on_reuse() {
        let root = tempfile::tempdir().unwrap();
        let source = PathBuf::from(std::env::var_os("PULSE_TEST_UBER_DEBUG").unwrap());
        let missing = root.path().join("absent");
        let local = identity(root.path(), &missing).unwrap();
        let imported = compatible_identity(root.path(), &source).unwrap();
        assert_ne!(imported.certificate().der(), local.certificate().der());
        assert_eq!(
            hex_digest(&imported.certificate().sha256_fingerprint()),
            UBER_CERT
        );
        assert_eq!(
            compatible_identity(root.path(), &missing)
                .unwrap()
                .certificate()
                .der(),
            imported.certificate().der()
        );
        fs::write(root.path().join(CACHE), b"corrupted").unwrap();
        assert_eq!(
            compatible_identity(root.path(), &source)
                .err()
                .unwrap()
                .to_string(),
            "UberKeyInvalid"
        );
        assert_eq!(
            identity(root.path(), &missing).unwrap().certificate().der(),
            local.certificate().der()
        );
    }

    #[test]
    fn stable_identity_and_no_silent_key_change() {
        let dir = tempfile::tempdir().unwrap();
        let android = dir.path().join("debug.keystore");
        let one = identity(dir.path(), &android).unwrap();
        fs::write(&android, b"invalid").unwrap();
        let two = identity(dir.path(), &android).unwrap();
        assert_eq!(one.certificate().der(), two.certificate().der());
        assert!(identity(&dir.path().join("another"), &android).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                dir.path()
                    .join("rust/debug-identity.pem")
                    .metadata()
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o077,
                0
            );
        }
    }

    #[test]
    fn existing_debug_certificate_survives_profile_upgrade() {
        let root = tempfile::tempdir().unwrap();
        let android = root.path().join("debug.keystore");
        let original = identity(root.path(), &android).unwrap();
        fs::rename(root.path().join("rust"), root.path().join("rust-preview")).unwrap();
        fs::write(&android, b"invalid").unwrap();
        let loaded = identity(root.path(), &android).unwrap();
        assert_eq!(original.certificate().der(), loaded.certificate().der());
        assert!(!root.path().join("rust/debug-identity.pem").exists());
    }

    #[test]
    fn invalid_custom_store_cannot_fall_back_to_debug() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input.apk");
        let output = root.path().join("output.apk");
        let mut zip = zip::ZipWriter::new(File::create(&input).unwrap());
        zip.start_file(
            "AndroidManifest.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"fixture").unwrap();
        zip.finish().unwrap();
        let store = pulse_core::CustomKeystore {
            path: root.path().join("missing.jks").display().to_string(),
            ..Default::default()
        };
        let err = perform(
            &input,
            &output,
            root.path(),
            &root.path().join("none"),
            None,
            Some(&store),
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "StorePathError");
        assert!(!output.exists() && !root.path().join("rust").exists());
    }

    #[test]
    fn invalid_input_creates_no_key_or_output() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("bad.apk");
        let dest = root.path().join("output.apk");
        fs::write(&path, b"broken").unwrap();
        assert!(
            perform(
                &path,
                &dest,
                root.path(),
                &root.path().join("none"),
                None,
                None
            )
            .is_err()
        );
        assert!(!dest.exists() && !root.path().join("rust").exists());
    }

    #[tokio::test]
    async fn isolated_signing_reuses_certificate_and_detects_tampering() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join("app");
        fs::create_dir_all(dir.join("lib/arm64-v8a")).unwrap();
        fs::write(dir.join("lib/arm64-v8a/libdemo.so"), b"library payload").unwrap();
        fs::write(dir.join("AndroidManifest.xml"),r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.pulse.demo" android:versionCode="1"><uses-sdk android:minSdkVersion="23"/><application/></manifest>"#).unwrap();
        let input = root.join("unsigned.apk");
        let (log, _rx) = tokio::sync::mpsc::channel(8);
        let (_stop, mut cancel) = tokio::sync::oneshot::channel();
        crate::project::run(dir, input.clone(), None, &log, &mut cancel)
            .await
            .unwrap();
        let sign =
            |src: &Path, dest: &Path| perform(src, dest, root, &root.join("missing"), None, None);
        let first = root.join("signed.apk");
        let second = root.join("second.apk");
        sign(&input, &first).unwrap();
        sign(&input, &second).unwrap();
        aligned(&first).unwrap();
        let fingerprint = |path: &Path| verify(path).unwrap().certificate().sha256_fingerprint();
        assert_eq!(fingerprint(&first), fingerprint(&second));
        let duplicate = root.join("duplicate.apk");
        assert!(sign(&first, &duplicate).is_err());
        assert!(!duplicate.exists());
        let mut bytes = fs::read(&first).unwrap();
        bytes[10] ^= 1;
        fs::write(&first, bytes).unwrap();
        assert!(verify(&first).is_err());
        unsigned(&input).unwrap();
    }

    #[test]
    #[ignore = "requires a generated Android SDK fixture"]
    fn native_fixture() {
        let root = tempfile::tempdir().unwrap();
        let input = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let output = PathBuf::from(std::env::var_os("PULSE_TEST_SIGNED").unwrap());
        assert!(!output.exists());
        let missing = root.path().join("missing");
        perform(&input, &output, root.path(), &missing, None, None).unwrap();
        assert!(unsigned(&output).is_err());
        let tampered = root.path().join("tampered.apk");
        let mut data = fs::read(output).unwrap();
        data[10] ^= 1;
        fs::write(&tampered, data).unwrap();
        assert!(verify(&tampered).is_err());
    }
}
