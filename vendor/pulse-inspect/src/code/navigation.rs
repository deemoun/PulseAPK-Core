use super::*;
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};
/// A persistable location in an APK.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
pub struct Location {
    /// APK-relative library path.
    pub member: String,
    /// Byte offset within the library.
    pub offset: u64,
    /// Instruction set.
    pub isa: Isa,
}
/// Per-APK history. Serialize bookmarks with the application's session.
#[derive(Default, Serialize, serde::Deserialize)]
pub struct Navigation {
    /// Saved positions.
    pub bookmarks: BTreeSet<Location>,
    history: VecDeque<Location>,
    index: usize,
}
impl Navigation {
    /// Push a distinct location, discarding the forward history.
    pub fn visit(&mut self, p: Location) {
        if self.history.get(self.index) == Some(&p) {
            return;
        }
        self.history.truncate(self.index.saturating_add(1));
        self.history.push_back(p);
        if self.history.len() > 256 {
            self.history.pop_front();
        }
        self.index = self.history.len() - 1;
    }
    /// Previous position.
    pub fn back(&mut self) -> Option<&Location> {
        self.index = self.index.checked_sub(1)?;
        self.history.get(self.index)
    }
    /// Next position.
    pub fn forward(&mut self) -> Option<&Location> {
        let next = self.index.checked_add(1)?;
        let p = self.history.get(next)?;
        self.index = next;
        Some(p)
    }
}
/// One cancellable page request. Dropping it abandons stale work.
pub struct PageJob {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<Result<Arc<Page>>>>,
}
impl Native {
    /// Schedule decoding on a worker with a bounded page size.
    pub fn spawn(
        self: &Arc<Self>,
        offset: u64,
        mode: Option<Isa>,
        count: usize,
    ) -> Result<PageJob> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let lib = self.clone();
        let worker = thread::Builder::new()
            .name("native-page".into())
            .spawn(move || {
                if flag.load(Ordering::Acquire) {
                    return Err(Diagnostic::Cancelled);
                }
                lib.page_inner(offset, mode, count, Some(&flag))
            })
            .map_err(|_| Diagnostic::Io)?;
        Ok(PageJob {
            stop,
            thread: Some(worker),
        })
    }
}
impl PageJob {
    /// Request cancellation.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release)
    }
    /// Poll from a GUI thread.
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().unwrap().is_finished()
    }
    /// Wait for the result and discard it if cancelled.
    pub fn join(mut self) -> Result<Arc<Page>> {
        let result = self
            .thread
            .take()
            .unwrap()
            .join()
            .map_err(|_| Diagnostic::Invalid)?;
        if self.stop.load(Ordering::Acquire) {
            return Err(Diagnostic::Cancelled);
        }
        result
    }
}
impl Drop for PageJob {
    fn drop(&mut self) {
        self.cancel()
    }
}
