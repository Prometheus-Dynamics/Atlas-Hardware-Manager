//! A HeliOS board's live result topics, every sample as it comes (HeliOS api/board.toml at aad1ad1b):
//! `<resource>.detections` (`detections:*`, one `pipeline_detections` per tag result of the running graph) and
//! `<resource>.calibration` (`calibration:*`, one `calibration_update` per calibration frame message or solve
//! result). Each sample is published to the page as the core topic `<name>:<board id>` the moment the session takes
//! it in, on the session's own thread (`Handle::on_each_pump`), so a viewer draws a result on the preview frame of
//! the same `timestamp_ns` and counts the results' own rate. Nothing is read on a timer: the board pushes.
//!
//! A page asks with `board.live.watch {id, topic}` and asks again while it shows the data; a stream nobody asked
//! for in [`KEEP_FOR`] stops and its subscription goes, so the board stops sending what nothing shows.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atlas_session::{Handle, Watcher};
use orion::topics::{FieldId, Next, Subscriber};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::board::{connected, target};
use crate::call::{CallError, CallResult, args};
use crate::core::{Core, now_ms};

/// The topics a page may follow, by their names after the board's resource.
pub const TOPICS: [&str; 5] = ["detections", "calibration", "map", "depth", "imu"];
/// A stream nobody asked for in this long stops.
const KEEP_FOR: Duration = Duration::from_secs(12);
/// How long a stream waits between tries to reach a board it cannot reach now (the failure rule: never give up,
/// at most 5 s apart).
const RETRY: Duration = Duration::from_secs(2);
/// The most samples taken from one topic in one pump: its whole history and more (helios-api keeps 8).
const PER_PUMP: usize = 64;

/// The core topic a board's live topic `name` is published as: `detections:<id>`, `calibration:<id>`.
#[must_use]
pub fn topic(name: &str, id: &str) -> String {
    format!("{name}:{id}")
}

/// When each stream was last asked for (ms), by its core topic; a stream runs while its entry is here.
static ASKED: Mutex<BTreeMap<String, Arc<AtomicU64>>> = Mutex::new(BTreeMap::new());

thread_local! {
    /// The subscription of each live topic followed on this session thread, by node address, session and topic.
    static SUBSCRIBED: std::cell::RefCell<BTreeMap<(String, u64, String), Subscriber>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

#[derive(Deserialize)]
struct Watch {
    id: String,
    topic: String,
}

/// `board.live.watch {id, topic}`: follows the board's live topic `topic` ([`TOPICS`]) for [`KEEP_FOR`] more,
/// starting it when it does not run. Answers the core topic its samples come on.
///
/// # Errors
/// When the topic is not one of [`TOPICS`] or the board is not a device here.
pub fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    let Watch { id, topic: which } = args(name, arguments)?;
    let which = TOPICS
        .iter()
        .find(|known| **known == which)
        .ok_or_else(|| {
            CallError(format!(
                "`{which}` is not a live topic: {}",
                TOPICS.join(" or ")
            ))
        })?;
    target(core, &id)?;
    let key = topic(which, &id);
    let start = {
        let mut asked = lock(&ASKED);
        match asked.get(&key) {
            Some(at) => {
                at.store(now_ms(), Ordering::Relaxed);
                false
            }
            None => {
                asked.insert(key.clone(), Arc::new(AtomicU64::new(now_ms())));
                true
            }
        }
    };
    if start {
        tokio::spawn(stream(core.clone(), id, which, key.clone()));
    }
    Ok(json!({ "topic": key }))
}

/// Follows one board's live topic while it is asked for: each sample, parsed, is published as `key`.
async fn stream(core: Core, id: String, which: &'static str, key: String) {
    let full = format!("{}.{which}", crate::helios::resource_name(&id));
    let wanted = || {
        lock(&ASKED).get(&key).is_some_and(|at| {
            now_ms().saturating_sub(at.load(Ordering::Relaxed)) < KEEP_FOR.as_millis() as u64
        })
    };
    while wanted() {
        let handle = target(&core, &id).and_then(|target| connected(&core, &target));
        let Ok(handle) = handle else {
            // The last sample of a lost link is not what the board says now.
            core.retire(&key);
            tokio::time::sleep(RETRY).await;
            continue;
        };
        let (samples, mut taken) = mpsc::unbounded_channel::<Vec<u8>>();
        let stop = Arc::new(AtomicBool::new(false));
        if handle
            .on_each_pump(watcher(&handle, &full, samples, Arc::clone(&stop)))
            .is_err()
        {
            tokio::time::sleep(RETRY).await;
            continue;
        }
        // The watch ends with its session (the monitor drops it, and with it the sender): watched again on the next.
        loop {
            match tokio::time::timeout(Duration::from_secs(1), taken.recv()).await {
                Ok(Some(bytes)) => {
                    if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                        core.publish(&key, value);
                    }
                }
                Ok(None) => break,
                Err(_) if !wanted() => break,
                Err(_) => {}
            }
        }
        stop.store(true, Ordering::Relaxed);
        core.retire(&key);
    }
    lock(&ASKED).remove(&key);
    core.retire(&key);
}

/// The session-thread side: subscribes `full` on the first pump, and after each pump hands every new sample of its
/// one field to `samples`. Ends (its subscription dropped) once `stop` is set or nobody takes the samples.
fn watcher(
    handle: &Handle,
    full: &str,
    samples: mpsc::UnboundedSender<Vec<u8>>,
    stop: Arc<AtomicBool>,
) -> Watcher {
    let key = (
        handle.address().to_string(),
        handle.session(),
        full.to_owned(),
    );
    Box::new(move |orion| {
        SUBSCRIBED.with(|subscribed| {
            let mut subscribed = subscribed.borrow_mut();
            // Subscriptions of an earlier session of the node went with it.
            subscribed.retain(|(address, session, _), _| *address != key.0 || *session == key.1);
            if stop.load(Ordering::Relaxed) || samples.is_closed() {
                subscribed.remove(&key);
                return false;
            }
            if !subscribed.contains_key(&key) {
                match orion.subscribe(&key.2) {
                    Ok(subscriber) => {
                        subscribed.insert(key.clone(), subscriber);
                    }
                    // Tried again after the next pump.
                    Err(_) => return true,
                }
            }
            let Some(subscriber) = subscribed.get_mut(&key) else {
                return true;
            };
            for _ in 0..PER_PUMP {
                match subscriber.next() {
                    Next::Sample(sample) => {
                        if sample.field == FieldId(0)
                            && samples.send(sample.payload.to_vec()).is_err()
                        {
                            subscribed.remove(&key);
                            return false;
                        }
                    }
                    Next::Skipped(_) => {}
                    Next::Empty => break,
                }
            }
            true
        })
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
