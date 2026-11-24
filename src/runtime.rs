//! The core thread's event loop.
//!
//! On Linux this is the GLib main loop (it also carries the D-Bus service,
//! GApplication and the Mutter/UPower proxies). Windows and macOS have no use
//! for GLib, so there a small loop of its own runs closures sent from other
//! threads, the results of blocking work and timers. Both offer the same
//! functions, so the controller and the dimmers do not care which one runs.

use std::time::Duration;

#[cfg(target_os = "linux")]
use glib_loop::{spawn_blocking_impl, timeout_add_impl};
#[cfg(not(target_os = "linux"))]
use own_loop::{spawn_blocking_impl, timeout_add_impl};
#[cfg(not(target_os = "linux"))]
pub use own_loop::{new, quit, run, Handle, Loop};

/// Runs `work` on a new thread and then `done` with its result on the core
/// thread. A panic in `work` hands `T::default()` to `done`.
pub fn spawn_blocking<T, W, D>(work: W, done: D)
where
    T: Default + Send + 'static,
    W: FnOnce() -> T + Send + 'static,
    D: FnOnce(T) + 'static,
{
    spawn_blocking_impl(work, done);
}

/// Calls `f` on the core thread every `interval` until it returns `false`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn timeout_add<F: FnMut() -> bool + 'static>(interval: Duration, f: F) {
    timeout_add_impl(interval, f);
}

#[cfg(target_os = "linux")]
mod glib_loop {
    use std::time::Duration;

    pub(super) fn spawn_blocking_impl<T, W, D>(work: W, done: D)
    where
        T: Default + Send + 'static,
        W: FnOnce() -> T + Send + 'static,
        D: FnOnce(T) + 'static,
    {
        glib::spawn_future_local(async move {
            done(gio::spawn_blocking(work).await.unwrap_or_default());
        });
    }

    #[allow(dead_code)] // Used on macOS only.
    pub(super) fn timeout_add_impl<F: FnMut() -> bool + 'static>(interval: Duration, mut f: F) {
        glib::timeout_add_local(interval, move || {
            if f() {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
    }
}

// Also built for the tests on Linux, so its own tests run there too.
#[cfg(any(not(target_os = "linux"), test))]
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod own_loop {
    use std::any::Any;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
    use std::thread;
    use std::time::{Duration, Instant};

    type Task = Box<dyn FnOnce() + Send>;
    type Result = Box<dyn Any + Send>;
    type Continuation = Box<dyn FnOnce(Result)>;

    /// Sends work to the loop from any thread.
    #[derive(Clone)]
    pub struct Handle {
        tx: Sender<Task>,
    }

    impl Handle {
        /// Runs `f` on the loop's thread. Does nothing once the loop has ended.
        pub fn invoke<F: FnOnce() + Send + 'static>(&self, f: F) {
            let _ = self.tx.send(Box::new(f));
        }
    }

    /// The receiving end, to be run on the core thread with [`run`].
    pub struct Loop {
        rx: Receiver<Task>,
        handle: Handle,
    }

    pub fn new() -> (Handle, Loop) {
        let (tx, rx) = mpsc::channel();
        let handle = Handle { tx };
        (handle.clone(), Loop { rx, handle })
    }

    struct Timer {
        due: Instant,
        interval: Duration,
        f: Box<dyn FnMut() -> bool>,
    }

    #[derive(Default)]
    struct State {
        handle: Option<Handle>,
        timers: Vec<Timer>,
        continuations: HashMap<u64, Continuation>,
        next_id: u64,
        quit: bool,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }

    /// Ends [`run`] after the current task. Call on the loop's thread.
    pub fn quit() {
        STATE.with(|s| s.borrow_mut().quit = true);
    }

    /// Runs tasks and timers until [`quit`] is called.
    pub fn run(lp: Loop) {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.handle = Some(lp.handle.clone());
            s.quit = false;
        });
        while !STATE.with(|s| s.borrow().quit) {
            run_due_timers();
            if STATE.with(|s| s.borrow().quit) {
                break;
            }
            let next = STATE.with(|s| s.borrow().timers.iter().map(|t| t.due).min());
            let task = match next {
                Some(due) => match lp.rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                    Ok(task) => Some(task),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match lp.rx.recv() {
                    Ok(task) => Some(task),
                    Err(_) => break,
                },
            };
            if let Some(task) = task {
                task();
            }
        }
        STATE.with(|s| *s.borrow_mut() = State::default());
    }

    fn run_due_timers() {
        let now = Instant::now();
        // Timers are taken out while they run, so they may add new ones.
        let due: Vec<Timer> = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let (due, later) = std::mem::take(&mut s.timers).into_iter().partition(|t| t.due <= now);
            s.timers = later;
            due
        });
        for mut t in due {
            if (t.f)() {
                t.due = now + t.interval;
                STATE.with(|s| s.borrow_mut().timers.push(t));
            }
        }
    }

    pub(super) fn timeout_add_impl<F: FnMut() -> bool + 'static>(interval: Duration, f: F) {
        STATE.with(|s| {
            s.borrow_mut().timers.push(Timer { due: Instant::now() + interval, interval, f: Box::new(f) })
        });
    }

    pub(super) fn spawn_blocking_impl<T, W, D>(work: W, done: D)
    where
        T: Default + Send + 'static,
        W: FnOnce() -> T + Send + 'static,
        D: FnOnce(T) + 'static,
    {
        let (id, handle) = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let id = s.next_id;
            s.next_id += 1;
            let done: Continuation = Box::new(move |r: Result| done(*r.downcast::<T>().unwrap_or_default()));
            s.continuations.insert(id, done);
            (id, s.handle.clone())
        });
        let Some(handle) = handle else {
            // Not on a running loop (tests): run in place.
            let done = STATE.with(|s| s.borrow_mut().continuations.remove(&id));
            if let Some(done) = done {
                done(Box::new(panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_default()));
            }
            return;
        };
        let spawned = thread::Builder::new().name("luminance-blocking".into()).spawn(move || {
            let result: Result = Box::new(panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_default());
            handle.invoke(move || {
                let done = STATE.with(|s| s.borrow_mut().continuations.remove(&id));
                if let Some(done) = done {
                    done(result);
                }
            });
        });
        if spawned.is_err() {
            let done = STATE.with(|s| s.borrow_mut().continuations.remove(&id));
            if let Some(done) = done {
                done(Box::<T>::default());
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::rc::Rc;
        use std::sync::atomic::{AtomicI32, Ordering};
        use std::sync::{Arc, Mutex};

        #[test]
        fn runs_tasks_blocking_work_and_timers_then_quits() {
            let (handle, lp) = new();
            let log = Arc::new(Mutex::new(Vec::<String>::new()));
            let ticks = Arc::new(AtomicI32::new(0));
            let (log2, ticks2) = (log.clone(), ticks.clone());
            handle.invoke(move || {
                // Not Send: the continuation must run on the loop's own thread.
                let local = Rc::new(String::from("work"));
                let log3 = log2.clone();
                spawn_blocking_impl(|| 21 * 2, move |v: i32| log3.lock().unwrap().push(format!("{local} {v}")));
                timeout_add_impl(Duration::from_millis(5), move || ticks2.fetch_add(1, Ordering::SeqCst) + 1 < 3);
                log2.lock().unwrap().push("task".into());
            });
            let h2 = handle.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(150));
                h2.invoke(quit);
            });
            run(lp);
            assert_eq!(*log.lock().unwrap(), vec!["task".to_string(), "work 42".to_string()]);
            assert_eq!(ticks.load(Ordering::SeqCst), 3, "timer stops when it returns false");
        }

        #[test]
        fn panicking_work_yields_default() {
            let (handle, lp) = new();
            let got = Arc::new(Mutex::new(None));
            let g = got.clone();
            handle.invoke(move || {
                spawn_blocking_impl(
                    || -> u8 { panic!("expected panic in test") },
                    move |v| {
                        *g.lock().unwrap() = Some(v);
                        quit();
                    },
                );
            });
            run(lp);
            assert_eq!(*got.lock().unwrap(), Some(0));
        }
    }
}
