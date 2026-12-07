//! Coalescing background writer for atomic settings and session persistence.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use crate::session::Waker;

use super::{Blobs, write_blobs};

struct Slot {
    pending: Option<(PathBuf, Blobs)>,
    writing: bool,
    closed: bool,
    failed: Option<String>,
    waker: Option<Waker>,
}

/// Coalescing off-thread writer so atomic fsyncs never stall the UI frame.
pub(super) struct Writer {
    shared: Arc<(Mutex<Slot>, Condvar)>,
    handle: Option<JoinHandle<()>>,
}

impl fmt::Debug for Writer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Writer")
    }
}

fn lock(mutex: &Mutex<Slot>) -> std::sync::MutexGuard<'_, Slot> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Writer {
    pub(super) fn spawn() -> Self {
        let shared = Arc::new((
            Mutex::new(Slot {
                pending: None,
                writing: false,
                closed: false,
                failed: None,
                waker: None,
            }),
            Condvar::new(),
        ));
        let worker = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("mareader-save".into())
            .spawn(move || run(&worker))
            .ok();
        Self { shared, handle }
    }

    pub(super) fn enqueue(&mut self, dir: PathBuf, blobs: Blobs, waker: Option<&Waker>) {
        if self.handle.is_none() {
            let err = write_blobs(&dir, &blobs).err();
            lock(&self.shared.0).failed = err;
            return;
        }
        let (mutex, cvar) = &*self.shared;
        let mut slot = lock(mutex);
        slot.pending = Some((dir, blobs));
        if let Some(waker) = waker {
            slot.waker = Some(Arc::clone(waker));
        }
        cvar.notify_one();
    }

    pub(super) fn take_failure(&mut self) -> Option<String> {
        lock(&self.shared.0).failed.take()
    }

    pub(super) fn drain(&mut self, drop_pending: bool) {
        let (mutex, cvar) = &*self.shared;
        let mut slot = lock(mutex);
        if drop_pending {
            slot.pending = None;
        }
        while slot.writing || (!drop_pending && slot.pending.is_some()) {
            slot = cvar.wait(slot).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let (mutex, cvar) = &*self.shared;
        {
            let mut slot = lock(mutex);
            slot.closed = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run(shared: &(Mutex<Slot>, Condvar)) {
    let (mutex, cvar) = shared;
    loop {
        let job = {
            let mut slot = lock(mutex);
            while slot.pending.is_none() && !slot.closed {
                slot = cvar.wait(slot).unwrap_or_else(PoisonError::into_inner);
            }
            match slot.pending.take() {
                Some(job) => {
                    slot.writing = true;
                    job
                }
                None => return,
            }
        };
        let err = write_blobs(&job.0, &job.1).err();
        let wake = {
            let mut slot = lock(mutex);
            let wake = err.as_ref().and_then(|_| slot.waker.clone());
            if err.is_some() {
                slot.failed = err;
            }
            wake
        };
        if let Some(wake) = wake {
            wake();
        }
        let mut slot = lock(mutex);
        slot.writing = false;
        cvar.notify_all();
    }
}
