//! Raytracing takes precedence over repeatable background work. The generation
//! also catches short traces that start and finish inside a blocking I/O call.
//! Only dedicated workers wait here. The UI and Rayon pool must stay available.
use crate::job_log::Job;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{
    atomic::{AtomicU64, AtomicUsize, Ordering},
    Arc, Condvar, LazyLock, Mutex, Weak,
};

trait Connection: Send + Sync {
    fn interrupt(&self);
}

impl Connection for ureq::Agent {
    fn interrupt(&self) {
        // Clones share the pool, including sockets waiting for headers or body data.
        self.clone().shutdown();
    }
}

impl Connection for TcpStream {
    fn interrupt(&self) {
        let _ = self.shutdown(Shutdown::Both);
    }
}

#[derive(Default)]
struct State {
    count: usize,
    connections: Vec<Weak<dyn Connection>>,
}

#[derive(Default)]
struct Gate {
    state: Mutex<State>,
    epoch: AtomicU64,
    workers: AtomicUsize,
    ready: Condvar,
}

#[must_use]
pub(crate) struct Guard<'a>(&'a Gate);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.count -= 1;
        if state.count == 0 {
            self.0.epoch.fetch_add(1, Ordering::Release);
            self.0.ready.notify_all();
        }
    }
}

/// A dedicated thread may still be unwinding a cancelled operation (for
/// example a blocking read). Never time a benchmark until these have drained.
struct Attempt<'a> {
    gate: &'a Gate,
    epoch: u64,
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        self.gate.workers.fetch_sub(1, Ordering::Release);
    }
}

impl Gate {
    fn enter(&self) -> Guard<'_> {
        let mut state = self.state.lock().unwrap();
        state.count += 1;
        if state.count == 1 {
            self.epoch.fetch_add(1, Ordering::Release);
            let connections = std::mem::take(&mut state.connections);
            drop(state);
            for connection in connections.into_iter().filter_map(|c| c.upgrade()) {
                connection.interrupt();
            }
        }
        Guard(self)
    }

    // Never wait here. Requests can run on Rayon, or inside a registered
    // worker that must unwind before a benchmark can start. The owner retries.
    fn register<T: Connection + 'static>(&self, client: T) -> Result<Arc<T>, String> {
        let mut state = self.state.lock().unwrap();
        if state.count != 0 {
            return Err("Download interrupted.".into());
        }
        let client = Arc::new(client);
        let weak = Arc::downgrade(&client);
        state.connections.retain(|c| c.strong_count() != 0);
        state.connections.push(weak);
        Ok(client)
    }

    fn begin(&self) -> Attempt<'_> {
        let _lock = self
            .ready
            .wait_while(self.state.lock().unwrap(), |s| s.count != 0)
            .unwrap();
        // Register before releasing the lock shared with enter(), so no
        // worker can slip in after the benchmark observes an idle gate.
        self.track()
    }

    fn track(&self) -> Attempt<'_> {
        self.workers.fetch_add(1, Ordering::Relaxed);
        Attempt {
            gate: self,
            epoch: self.epoch.load(Ordering::Acquire),
        }
    }

    fn idle(&self) -> bool {
        self.workers.load(Ordering::Acquire) == 0
    }

    fn active(&self) -> bool {
        self.epoch.load(Ordering::Acquire) % 2 == 1
    }

    fn retry<T>(&self, mut work: impl FnMut() -> T, mut interrupted: impl FnMut(T)) -> T {
        loop {
            let attempt = self.begin();
            let result = work();
            if self.epoch.load(Ordering::Acquire) == attempt.epoch {
                return result;
            }
            interrupted(result);
        }
    }
}

static BACKGROUND: LazyLock<Gate> = LazyLock::new(Gate::default);
static VERIFICATION: LazyLock<Gate> = LazyLock::new(Gate::default);

/// Live Verify pauses other downloads but needs its own WSPR request until
/// a foreground raytrace takes priority. Keep the handle through body reads.
pub(crate) fn http(agent: ureq::Agent) -> Result<Arc<ureq::Agent>, String> {
    BACKGROUND.register(agent)
}

pub(crate) fn verify_http(agent: ureq::Agent) -> Result<Arc<ureq::Agent>, String> {
    VERIFICATION.register(agent)
}

pub(crate) fn stream(socket: TcpStream) -> Result<Arc<TcpStream>, String> {
    BACKGROUND.register(socket)
}

pub(crate) type Trace = (Guard<'static>, Guard<'static>);

pub(crate) fn trace() -> Trace {
    (BACKGROUND.enter(), VERIFICATION.enter())
}

pub(crate) fn tracing() -> bool {
    VERIFICATION.active()
}

pub(crate) fn active() -> bool {
    BACKGROUND.active()
}

// For work whose output is invalidated and requeued by its owner on the UI
// thread (for instance a propagation map whose selection can change).
pub(crate) fn interrupted_since_now() -> impl Fn() -> bool + Send + Sync {
    let start = BACKGROUND.epoch.load(Ordering::Acquire);
    move || start % 2 != 0 || BACKGROUND.epoch.load(Ordering::Acquire) != start
}

pub(crate) fn wait() {
    if active() {
        drop(BACKGROUND.begin());
    }
}

/// Poll from the UI only while holding trace priority.
pub(crate) fn background_idle() -> bool {
    BACKGROUND.idle() && VERIFICATION.idle()
}

/// Admit a one-shot task that either finishes its current work or handles
/// cancellation itself. Use only on dedicated threads, never on the UI.
pub(crate) fn background<T>(work: impl FnOnce() -> T) -> T {
    let _attempt = BACKGROUND.begin();
    work()
}

/// Local drawing work for the current view must keep up with the UI even
/// while a raytrace pauses downloads. Register on the UI thread before
/// spawning so a subsequent benchmark waits for outstanding draws to drain.
pub(crate) fn spawn_render<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> io::Result<std::thread::JoinHandle<T>> {
    let pending = BACKGROUND.track();
    std::thread::Builder::new().name(name.into()).spawn(move || {
        let _pending = pending;
        work()
    })
}

// Interrupt only buffered or staged I/O. Never replay a file commit.
pub(crate) struct Interruptible<T>(pub T);
impl<R: Read> Read for Interruptible<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if active() {
            return Err(io::Error::other("Read interrupted by a raytrace."));
        }
        self.0.read(buf)
    }
}
impl<W: Write> Write for Interruptible<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if active() {
            return Err(io::Error::other("Write interrupted by a raytrace."));
        }
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

pub(crate) fn verify<T>(mut work: impl FnMut() -> T) -> T {
    VERIFICATION.retry(
        || {
            let _priority = BACKGROUND.enter();
            work()
        },
        drop,
    )
}

/// Restart a computation before publishing its result. Move durable writes
/// outside this closure, so a partially executed attempt never replaces data.
pub(crate) fn retry<T>(work: impl FnMut() -> T) -> T {
    BACKGROUND.retry(work, drop)
}

/// A separate log entry for each interrupted attempt, even for workers whose
/// blocking calls only return after tracing is over.
pub(crate) fn run<T, E: std::fmt::Display>(
    label: impl Into<String>,
    mut work: impl FnMut() -> Result<T, E>,
) -> Result<T, E> {
    let name = label.into();
    let (job, result) = BACKGROUND.retry(
        || {
            let job = Job::background(&name);
            (job, work())
        },
        |(job, _)| job.cancel(),
    );
    job.result(&result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn pause_disconnects_a_live_spot_stream() {
        let gate = Gate::default();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(server.local_addr().unwrap()).unwrap();
        let stream = gate.register(client).unwrap();
        let (mut peer, _) = server.accept().unwrap();
        peer.set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let _pause = gate.enter();
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
        // The worker can still hold its handle when the server sees EOF.
        drop(stream);
    }

    #[test]
    fn interrupted_work_restarts_once_after_the_last_trace() {
        let gate = Gate::default();
        let (started, ready) = channel();
        let (finish, go) = channel();
        let (cancel, cancelled) = channel();
        std::thread::scope(|s| {
            let worker = s.spawn(|| {
                let mut n = 0;
                let go = go;
                gate.retry(
                    || {
                        n += 1;
                        started.send(n).unwrap();
                        if n == 1 {
                            go.recv().unwrap();
                        }
                        n
                    },
                    |_| cancel.send(()).unwrap(),
                )
            });
            assert_eq!(ready.recv().unwrap(), 1);
            let first = gate.enter();
            let second = gate.enter();
            assert!(!gate.idle());
            finish.send(()).unwrap();
            cancelled.recv().unwrap();
            // A benchmark may start timing while the interrupted worker
            // waits to retry. It must not resume between individual solvers.
            let start = std::time::Instant::now();
            while !gate.idle() {
                assert!(start.elapsed() < std::time::Duration::from_secs(2));
                std::thread::yield_now();
            }
            drop(first);
            assert!(gate.active() && ready.try_recv().is_err());
            drop(second);
            assert_eq!(worker.join().unwrap(), 2);
            assert!(gate.idle());
        });
    }

    #[test]
    fn short_trace_during_blocking_operation_discards_stale_result() {
        let gate = Gate::default();
        let mut calls = 0;
        let result = gate.retry(
            || {
                calls += 1;
                if calls == 1 {
                    drop(gate.enter());
                }
                calls
            },
            drop,
        );
        assert_eq!(result, 2);
    }
}
