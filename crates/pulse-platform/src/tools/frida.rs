// Only the desktop SDK. Never install an agent or a service on a device.
use super::{Asset, fetch};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use tokio::sync::mpsc;

macro_rules! sdk {
    ($platform:literal,$digest:literal) => {
        Asset {
            file: concat!("frida-core-devkit-17.9.5-", $platform, ".tar.xz"),
            url: concat!(
                "https://github.com/frida/frida/releases/download/17.9.5/frida-core-devkit-17.9.5-",
                $platform,
                ".tar.xz"
            ),
            digest: $digest,
        }
    };
}

fn host() -> io::Result<Asset> {
    use std::env::consts::{ARCH, OS};
    Ok(match (OS, ARCH) {
        ("macos", "aarch64") => sdk!(
            "macos-arm64",
            "9b2e4e420604c7c9929cf7e4dd4b4cdb4c1cd10e619c0b8290ea21a118ce82ee"
        ),
        ("macos", "x86_64") => sdk!(
            "macos-x86_64",
            "cbf2181fea84b608858317466753bd274d446033931ae7b63b75fb53977c7bc1"
        ),
        ("linux", "aarch64") => sdk!(
            "linux-arm64",
            "87854f75f8b3f9ad7799521a2f86184f1842b1525987fbb5b7d7e1193f797bb3"
        ),
        ("linux", "x86_64") => sdk!(
            "linux-x86_64",
            "e98803f6cad21c41a1b67eaa495963955afab6ed7ae95a18dc485ab2188bb021"
        ),
        ("windows", "aarch64") => sdk!(
            "windows-arm64",
            "6e155411bd3932974421dfcfbed73b4632fde36626419f03eb2dbe16cc1714cd"
        ),
        ("windows", "x86_64") => sdk!(
            "windows-x86_64",
            "21316e63575ca8af3d9baacebc849f8127929645f4522395c947bd52951ca903"
        ),
        _ => return Err(io::Error::other("Unsupported Frida Core platform")),
    })
}

const LIB: &str = if cfg!(windows) {
    "frida-core.lib"
} else {
    "libfrida-core.a"
};
const HEADER: &str = "frida-core.h";

fn unpack(input: impl Read, dir: &Path) -> io::Result<()> {
    let mut archive = tar::Archive::new(input.take(512 * 1024 * 1024));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?;
        let path = path.strip_prefix(".").unwrap_or(&path);
        let Some(name) = [HEADER, LIB].into_iter().find(|n| path == Path::new(n)) else {
            continue;
        };
        if !entry.header().entry_type().is_file() || entry.size() == 0 {
            return Err(io::Error::other("Invalid Frida SDK entry"));
        }
        let mut file = fs::File::create_new(dir.join(name))?;
        if io::copy(&mut entry, &mut file)? != entry.size() {
            return Err(io::Error::other("Incomplete SDK"));
        }
        file.sync_all()?;
    }
    for name in [HEADER, LIB] {
        if !dir.join(name).is_file() {
            return Err(io::Error::other(format!("Missing {name}")));
        }
    }
    Ok(())
}

fn same_files(src: &Path, dst: &Path) -> io::Result<bool> {
    if !dst.symlink_metadata()?.is_dir() {
        return Ok(false);
    }
    for file in [HEADER, LIB] {
        let to = dst.join(file);
        if !to.symlink_metadata()?.is_file() {
            return Ok(false);
        }
        let mut a = fs::File::open(src.join(file))?;
        let mut b = fs::File::open(to)?;
        if a.metadata()?.len() != b.metadata()?.len() {
            return Ok(false);
        }
        let mut buf = [0u8; 32768];
        let mut actual = [0u8; 32768];
        loop {
            let n = a.read(&mut buf)?;
            if n == 0 {
                break;
            }
            b.read_exact(&mut actual[..n])?;
            if buf[..n] != actual[..n] {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) async fn install(
    client: &reqwest::Client,
    dir: &Path,
    log: &mpsc::Sender<String>,
) -> io::Result<PathBuf> {
    let asset = host()?;
    let archive = fetch(client, dir, &asset, log).await?;
    let dest = dir.join(asset.file.trim_end_matches(".tar.xz"));
    let _ = log.try_send("Frida Core 17.9.5 • SDK\n".into());
    let staging = tempfile::Builder::new().prefix(".sdk-").tempdir_in(dir)?;
    let target = dest.clone();
    let stage = tokio::task::spawn_blocking(move || {
        use sha2::{Digest, Sha256};
        let mut file = fs::File::open(archive)?;
        if file.metadata()?.len() > 64 * 1024 * 1024 {
            return Err(io::Error::other("Invalid archive size"));
        }
        let mut data = Vec::new();
        (&mut file)
            .take(64 * 1024 * 1024 + 1)
            .read_to_end(&mut data)?;
        if format!("{:x}", Sha256::digest(&data)) != asset.digest {
            return Err(io::Error::other("Archive changed"));
        }
        unpack(lzma_rust2::XzReader::new(&data[..], false), staging.path())?;
        if target.try_exists()? {
            if !same_files(staging.path(), &target)? {
                return Err(io::Error::other(format!(
                    "Conflicting SDK at {}",
                    target.display()
                )));
            }
            Ok(None)
        } else {
            Ok(Some(staging))
        }
    })
    .await??;
    // Publish only on the uncancelled task, after full validation.
    if let Some(stage) = stage {
        fs::rename(stage.path(), &dest)?;
    }
    let _ = log.try_send(format!("Frida Core SDK • {}\n", dest.display()));
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_expected_files_are_published() {
        let dir = tempfile::tempdir().unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        for name in [HEADER, LIB, "other"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(1);
            header.set_mode(0o600);
            header.set_cksum();
            tar.append_data(&mut header, name, &b"x"[..]).unwrap();
        }
        let data = tar.into_inner().unwrap();
        unpack(&data[..], dir.path()).unwrap();
        assert!(!dir.path().join("other").exists());
        assert!(unpack(&data[..], dir.path()).is_err());
        assert!(unpack(io::empty(), tempfile::tempdir().unwrap().path()).is_err());
    }
    #[test]
    fn corrupted_install_is_detected_without_replacing_files() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        for d in [src.path(), dst.path()] {
            for name in [LIB, HEADER] {
                fs::write(d.join(name), b"abc").unwrap();
            }
        }
        assert!(same_files(src.path(), dst.path()).unwrap());
        fs::write(dst.path().join(LIB), b"xyz").unwrap();
        assert!(!same_files(src.path(), dst.path()).unwrap());
        assert_eq!(fs::read(dst.path().join(LIB)).unwrap(), b"xyz");
    }

    #[tokio::test]
    #[ignore = "downloads the pinned host SDK"]
    async fn install_host_sdk() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::env::var_os("PULSE_TEST_SDK_ROOT")
            .map(PathBuf::from)
            .unwrap_or(tmp.path().into());
        let (tx, mut rx) = mpsc::channel(16);
        let path = super::super::install_one(&root, super::super::Tool::Frida, &tx)
            .await
            .unwrap();
        assert!(path.join(LIB).is_file());
        assert_eq!(
            super::super::install_one(&root, super::super::Tool::Frida, &tx)
                .await
                .unwrap(),
            path
        );
        let mut cached = false;
        while let Ok(line) = rx.try_recv() {
            print!("{line}");
            cached |= line.contains("Verified cached");
        }
        assert!(cached);
    }
}
