// Local debug signing only. No release credentials or private key bytes in logs.
use apk::{
    archive::ApkLayout,
    sign::{Keystore, Signer, SigningIdentity, verify},
};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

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

fn perform(input: &Path, output: &Path, profile: &Path, android: &Path) -> Result<String> {
    unsigned(input)?;
    let id = identity(profile, android)?;
    let digest = id.certificate().sha256_fingerprint();
    let signer = Signer::new(id).native_library_page_size(apk::native::PageSize::SixteenKiB);
    signer.sign(input, output)?;
    aligned(output)?;
    let verified = verify(output)?;
    if verified.certificate().sha256_fingerprint() != digest {
        return Err("Unexpected signing certificate".into());
    }
    let hex = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok(format!("Rust • {:?} • SHA-256 {hex}\n", verified.schemes))
}

/// Output belongs to an unpublished job directory. Await the worker even when
/// cancelled to prevent a late write after directory cleanup.
pub async fn sign(
    input: PathBuf,
    output: PathBuf,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> std::result::Result<(), String> {
    if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Err("Cancelled".into());
    }
    let result = tokio::task::spawn_blocking(move || -> Result<String> {
        let android = dirs::home_dir()
            .ok_or("Home directory unavailable")?
            .join(".android/debug.keystore");
        perform(&input, &output, &crate::profile::root()?, &android)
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
    fn invalid_input_creates_no_key_or_output() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("bad.apk");
        let dest = root.path().join("output.apk");
        fs::write(&path, b"broken").unwrap();
        assert!(perform(&path, &dest, root.path(), &root.path().join("none")).is_err());
        assert!(!dest.exists() && !root.path().join("rust").exists());
    }

    #[test]
    #[ignore = "requires a generated Android SDK fixture"]
    fn native_fixture() {
        let root = tempfile::tempdir().unwrap();
        let input = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let output = PathBuf::from(std::env::var_os("PULSE_TEST_SIGNED").unwrap());
        assert!(!output.exists());
        let missing = root.path().join("missing");
        perform(&input, &output, root.path(), &missing).unwrap();
        assert!(unsigned(&output).is_err());
        let tampered = root.path().join("tampered.apk");
        let mut data = fs::read(output).unwrap();
        data[10] ^= 1;
        fs::write(&tampered, data).unwrap();
        assert!(verify(&tampered).is_err());
    }
}
