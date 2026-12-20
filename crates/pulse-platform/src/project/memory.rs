use pulse_core::DexMode;
pub fn resolve_mode(mode: DexMode) -> DexMode {
    if mode == DexMode::Auto {
        choose(available())
    } else {
        mode
    }
}
fn choose(bytes: Option<u64>) -> DexMode {
    match bytes {
        Some(n) if n < 3 << 30 => DexMode::LowMemory,
        Some(n) if n >= 8 << 30 => DexMode::Fast,
        _ => DexMode::Balanced,
    }
}
#[cfg(target_os = "linux")]
fn available() -> Option<u64> {
    std::fs::read_to_string("/proc/meminfo")
        .ok()?
        .lines()
        .find_map(|s| {
            s.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()?
                .checked_mul(1024)
        })
}
#[cfg(target_os = "macos")]
fn available() -> Option<u64> {
    let out = std::process::Command::new("/usr/bin/vm_stat")
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let text = std::str::from_utf8(&out.stdout).ok()?;
    let page = text
        .lines()
        .next()?
        .split("page size of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    let count = |label: &str| {
        text.lines().find_map(|s| {
            s.strip_prefix(label)?
                .trim()
                .trim_end_matches('.')
                .parse::<u64>()
                .ok()
        })
    };
    page.checked_mul(count("Pages free:")?.checked_add(count("Pages inactive:")?)?)
}
#[cfg(windows)]
fn available() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: status is writable and dwLength describes the complete struct.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.ullAvailPhys)
}
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn available() -> Option<u64> {
    None
}
#[test]
fn thresholds() {
    assert_eq!(choose(None), DexMode::Balanced);
    assert_eq!(choose(Some(2 << 30)), DexMode::LowMemory);
    assert_eq!(choose(Some(3 << 30)), DexMode::Balanced);
    assert_eq!(choose(Some(8 << 30)), DexMode::Fast);
}
