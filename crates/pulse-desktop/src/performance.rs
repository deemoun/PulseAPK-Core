use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Monitor {
    start: Option<Instant>,
    elapsed: Duration,
    peak: u64,
    pub enabled: bool,
}
impl Monitor {
    pub fn update(&mut self, busy: bool) {
        if busy {
            self.start.get_or_insert_with(Instant::now);
        } else if let Some(start) = self.start.take() {
            self.elapsed = start.elapsed();
            self.peak = peak_bytes();
        }
    }
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        if self.enabled {
            self.peak = peak_bytes()
        }
    }
    pub fn label(&self, apk: Option<(u64, u64)>, classes: &str) -> String {
        let duration = self.start.map_or(self.elapsed, |s| s.elapsed());
        let usage = format!("{} ms  ·  ↑ {} MiB", duration.as_millis(), self.peak >> 20);
        if let Some((bytes, count)) = apk {
            format!(
                "{usage}\nAPK {:.1} MiB · {classes} {count}",
                bytes as f64 / 1048576.
            )
        } else {
            usage
        }
    }
}
#[cfg(unix)]
fn peak_bytes() -> u64 {
    let mut usage = std::mem::MaybeUninit::uninit();
    // SAFETY: getrusage initializes the output on success.
    unsafe {
        if libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) != 0 {
            return 0;
        }
        usage.assume_init().ru_maxrss as u64 * if cfg!(target_os = "macos") { 1 } else { 1024 }
    }
}
#[cfg(windows)]
fn peak_bytes() -> u64 {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&counters) as u32;
    // SAFETY: current process pseudo-handle and a writable buffer of size cb.
    unsafe {
        GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size);
    }
    counters.PeakWorkingSetSize as u64
}
#[test]
fn records_completed_jobs() {
    let mut m = Monitor::default();
    m.update(true);
    m.update(false);
    assert!(
        m.label(Some((1572864, 42)), "Classes")
            .contains("APK 1.5 MiB · Classes 42")
    );
    assert!(m.start.is_none() && m.peak > 0);
}
