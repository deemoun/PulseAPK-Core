use crate::{Error, Inspector, Report};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

/// Latest stage and completed/total work in stage-specific units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Progress {
    /// File bytes, initially unknown.
    Reading(u64, u64),
    /// ZIP entries.
    Inventory(usize, usize),
    /// Framework and SDK probes by file.
    Frameworks(usize, usize),
    /// ELF files.
    Native(usize, usize),
    /// Graph and size aggregation.
    Summarizing,
    /// Analysis finished.
    Complete,
}
/// Background worker. Dropping the handle requests cooperative cancellation.
pub struct Job {
    cancelled: Arc<AtomicBool>,
    state: Arc<Mutex<Progress>>,
    handle: Option<thread::JoinHandle<Result<Report, Error>>>,
}
impl Inspector {
    /// Start one worker without requiring an async runtime.
    pub fn spawn(&self, path: impl Into<PathBuf>) -> std::io::Result<Job> {
        let inspector = *self;
        let path = path.into();
        let cancelled = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(Progress::Reading(0, 0)));
        let stop = cancelled.clone();
        let stage = state.clone();
        let handle = thread::Builder::new()
            .name("pulse-inspect".into())
            .spawn(move || {
                inspector.inspect_with(path, |p| {
                    if stop.load(Ordering::Acquire) {
                        return false;
                    }
                    *stage.lock().unwrap() = p;
                    true
                })
            })?;
        Ok(Job {
            cancelled,
            state,
            handle: Some(handle),
        })
    }
}
impl Job {
    /// Read a snapshot without queuing intermediate events.
    pub fn progress(&self) -> Progress {
        *self.state.lock().unwrap()
    }
    /// Request cancellation at the next checkpoint.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    /// Check before joining from a UI.
    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().unwrap().is_finished()
    }
    /// Wait for the final report or error.
    pub fn join(mut self) -> Result<Report, Error> {
        self.handle
            .take()
            .unwrap()
            .join()
            .map_err(|_| Error::Invalid("worker panicked"))?
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}
