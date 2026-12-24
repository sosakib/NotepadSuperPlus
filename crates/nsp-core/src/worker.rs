//! A background thread that only ever cares about the newest request. Typing produces a
//! request per key press; anything the thread hasn't started yet is simply replaced.

use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

struct Slot<R> {
    state: Mutex<State<R>>,
    wake: Condvar,
}

struct State<R> {
    pending: Option<R>,
    closed: bool,
}

impl<R> Slot<R> {
    fn lock(&self) -> MutexGuard<'_, State<R>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Worker<R> {
    slot: Arc<Slot<R>>,
}

/// Lets a long job notice that its result is no longer wanted.
pub struct Interrupt<'a, R> {
    slot: &'a Slot<R>,
}

impl<R> Interrupt<'_, R> {
    pub fn raised(&self) -> bool {
        let s = self.slot.lock();
        s.closed || s.pending.is_some()
    }
}

impl<R: Send + 'static> Worker<R> {
    pub fn spawn(
        name: &str,
        mut run: impl FnMut(R, &Interrupt<'_, R>) + Send + 'static,
    ) -> io::Result<Self> {
        let slot = Arc::new(Slot {
            state: Mutex::new(State {
                pending: None,
                closed: false,
            }),
            wake: Condvar::new(),
        });
        let inner = Arc::clone(&slot);
        thread::Builder::new().name(name.into()).spawn(move || {
            loop {
                let mut state = inner.lock();
                let request = loop {
                    if state.closed {
                        return;
                    }
                    if let Some(r) = state.pending.take() {
                        break r;
                    }
                    state = inner
                        .wake
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                };
                drop(state);
                run(request, &Interrupt { slot: &inner });
            }
        })?;
        Ok(Self { slot })
    }

    /// Queues a request. One that has not started makes way and is handed back, because
    /// it will never be answered.
    pub fn submit(&self, request: R) -> Option<R> {
        let replaced = self.slot.lock().pending.replace(request);
        self.slot.wake.notify_one();
        replaced
    }
}

impl<R> Drop for Worker<R> {
    fn drop(&mut self) {
        self.slot.lock().closed = true;
        self.slot.wake.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn newer_requests_replace_waiting_ones() {
        let (started_tx, started) = mpsc::channel();
        let (go, wait) = mpsc::channel::<()>();
        let (done, results) = mpsc::channel();
        let w = Worker::spawn("test", move |n: u32, interrupt| {
            started_tx.send(n).unwrap();
            wait.recv().unwrap();
            done.send((n, interrupt.raised())).unwrap();
        })
        .unwrap();
        assert_eq!(w.submit(1), None);
        assert_eq!(started.recv(), Ok(1));
        assert_eq!(w.submit(2), None);
        assert_eq!(w.submit(3), Some(2), "2 is handed back");
        go.send(()).unwrap();
        go.send(()).unwrap();
        assert_eq!(results.recv(), Ok((1, true)), "the running job is told");
        assert_eq!(results.recv(), Ok((3, false)), "2 was never run");
    }
}
