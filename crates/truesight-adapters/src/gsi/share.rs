//! Sends redacted GSI payloads to the developers while the user agrees to it.
//!
//! Nothing here may slow the listener down: payloads are thinned out, wait in a small bounded queue
//! and are dropped when the network cannot keep up.

use super::json::JsonVal;
use super::redact::{Redactor, random_code};
use crate::platform::post_json;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use truesight_core::ports::PortError;

/// Where shared payloads go. The source of the service is in `services/telemetry`.
pub const SHARE_ENDPOINT: &str = "https://truesight-api.kozz.dev/v1/gsi";

/// Payloads that can wait for the sending thread.
const QUEUE: usize = 16;
/// Distinct payload structures that are remembered.
const MAX_SHAPES: usize = 256;

/// Pace of the sharing.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pace {
    /// Least time between two payloads.
    pub(super) sample: Duration,
    /// Least time before a payload with a structure not seen before.
    pub(super) novel: Duration,
    /// Payloads are sent together this often.
    pub(super) batch: Duration,
    /// Pause after the service failed or refused.
    pub(super) retry: Duration,
    /// Most bytes in one batch; the service refuses more than 256 KiB.
    pub(super) max_bytes: usize,
}

const PACE: Pace = Pace {
    sample: Duration::from_secs(3),
    novel: Duration::from_millis(500),
    batch: Duration::from_secs(120),
    retry: Duration::from_secs(300),
    max_bytes: 200 * 1024,
};

type Upload = Box<dyn Fn(&str) -> Result<(), PortError> + Send>;

/// Off until enabled.
#[derive(Default)]
pub(super) struct GsiShare(Mutex<Option<Active>>);

struct Active {
    queue: SyncSender<String>,
    stop: Arc<AtomicBool>,
    pace: Pace,
    redactor: Redactor,
    shapes: HashSet<u64>,
    last: Option<(Instant, String)>,
}

impl GsiShare {
    pub(super) fn set_enabled(&self, on: bool) {
        let running = self.lock().is_some();
        if on && !running {
            let upload = |body: &str| post_json(SHARE_ENDPOINT, body, "GSI test data");
            self.start(PACE, Box::new(upload));
        } else if !on && running {
            // The thread sees the flag before its next upload and drops what it holds.
            if let Some(active) = self.lock().take() {
                active.stop.store(true, Ordering::Release);
            }
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Active>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn start(&self, pace: Pace, upload: Upload) {
        let (queue, waiting) = sync_channel(QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("truesight-gsi-share".into())
            .spawn(move || run(&waiting, &stopped, pace, &upload));
        // Without a thread there is nothing to send with, so sharing simply stays off.
        if thread.is_ok() {
            *self.lock() = Some(Active {
                queue,
                stop,
                pace,
                redactor: Redactor::default(),
                shapes: HashSet::new(),
                last: None,
            });
        }
    }

    /// Queues a redacted copy of `root` when sharing is on and it adds something.
    pub(super) fn offer(&self, root: &JsonVal) {
        if let Some(active) = self.lock().as_mut() {
            active.offer(root);
        }
    }
}

impl Active {
    fn offer(&mut self, root: &JsonVal) {
        let mut hasher = DefaultHasher::new();
        shape(root, &mut hasher);
        let shape = hasher.finish();
        let is_new = self.shapes.len() < MAX_SHAPES && !self.shapes.contains(&shape);
        let wait = if is_new {
            self.pace.novel
        } else {
            self.pace.sample
        };
        if self
            .last
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() < wait)
        {
            return;
        }
        let body = self.redactor.redact(root);
        if self.last.as_ref().is_some_and(|(_, last)| *last == body) {
            return;
        }
        if self.queue.try_send(body.clone()).is_ok() {
            if is_new {
                self.shapes.insert(shape);
            }
            self.last = Some((Instant::now(), body));
        }
    }
}

/// Hashes the keys of a payload without its values.
fn shape(value: &JsonVal, hasher: &mut DefaultHasher) {
    match value {
        JsonVal::Obj(entries) => {
            for (key, value) in entries {
                key.hash(hasher);
                shape(value, hasher);
            }
            1_u8.hash(hasher);
        }
        JsonVal::Arr(values) => values.iter().for_each(|value| shape(value, hasher)),
        JsonVal::Str(_) | JsonVal::Num(_) | JsonVal::Word(_) => {}
    }
}

/// Everything in one request. `run` only groups the batches of one session of the app.
fn envelope(run: &str, messages: &[String]) -> String {
    format!(
        r#"{{"v":1,"app":"{}","os":"{}","run":"{run}","messages":[{}]}}"#,
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        messages.join(",")
    )
}

fn run(waiting: &Receiver<String>, stop: &AtomicBool, pace: Pace, upload: &Upload) {
    let run = random_code();
    let mut messages: Vec<String> = Vec::new();
    let mut bytes = 0;
    let mut due = Instant::now() + pace.batch;
    let mut paused_until: Option<Instant> = None;
    loop {
        let next = waiting.recv_timeout(due.saturating_duration_since(Instant::now()));
        if stop.load(Ordering::Acquire) || matches!(next, Err(RecvTimeoutError::Disconnected)) {
            return;
        }
        if paused_until.is_some_and(|until| Instant::now() >= until) {
            paused_until = None;
        }
        let message = next.ok().filter(|_| paused_until.is_none());
        let overflows = message
            .as_ref()
            .is_some_and(|message| bytes + message.len() > pace.max_bytes);
        if Instant::now() >= due || overflows {
            if !messages.is_empty() && upload(&envelope(&run, &messages)).is_err() {
                paused_until = Some(Instant::now() + pace.retry);
            }
            messages.clear();
            bytes = 0;
            due = Instant::now() + pace.batch;
        }
        if let Some(message) = message.filter(|_| paused_until.is_none()) {
            bytes += message.len() + 1;
            messages.push(message);
        }
    }
}
