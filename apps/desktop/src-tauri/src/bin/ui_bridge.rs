//! The UI bridge: the app's calls and updates, served to a browser on this computer.
//!
//! It exists for the click tests (`scripts/ui-gate.sh`) and for working on the UI in a browser:
//! the page is the real UI, the calls reach the real core, and the devices are the simulated
//! ones, always. It is not an HTTP gateway to a board, and no bundle contains it (it needs the
//! `sim` feature).
//!
//! - `GET /...` serves the built UI from `--dist`.
//! - `POST /call` with `{"name": .., "args": ..}` answers `{"ok": ..}` or `{"error": ".."}`.
//! - `GET /updates?after=N` answers the updates after number N, waiting up to twenty seconds for
//!   one. `{"resync": true}` means N is older than what is kept: read `snapshot` again.
//! - `POST /ready` with `{"answered": {"call": .., "id": .., "count": N}, "board": ID}` (both
//!   optional) answers `{"ok": {"answered": {..}}}` once the app is ready for a test to look: the
//!   page's calls named `call` (on the device `id`) answered N times, and the open board `ID` read
//!   again after that, answering, with the page holding that read (with `"log": WORDS`, a read whose
//!   log lines hold a line with those words; with `"install_ended": true`, a
//!   read whose install has ended, as it ended, or that has none). With
//!   `"flash": {..}` it waits for the flash page's state instead (see `FlashReady`). It waits as long as that takes: the click
//!   tests' waits key off the app, not off a time (a test's own timeout is the only bound). `answered`
//!   is every call's count so far, by name and device (`board.open simulated:..`).
//!
//! With `--retry-scale N` every wait between tries (a job's backoff, the update feed's) is N
//! times shorter, doubling to a cap N times lower: the click tests see a whole retry sequence
//! without waiting for the app's real seconds. The app itself always runs with 1.
//!
//! With `--request-log PATH` it writes one line when a request is read and one when it has been
//! answered (wall time in ms, the connection, the method and path, and for a call its name), so a
//! request that never ends is seen on the server's side too.
//!
//! Each connection is its own task on the runtime (hyper), and each answer is worked out on a
//! blocking thread: a call blocks on the core, and `/updates` waits up to twenty seconds. There is
//! no fixed pool of connection threads. tiny_http's pool (0.12) could leave a new connection queued
//! with no thread to read it while the browser kept its other connections open, so a page's load
//! never finished (docs/flakes.md, flash-goto-load).
//!
//! It listens on 127.0.0.1 only, and answers a call only to a page it served itself (the
//! `Origin` header), so another site open in the same browser cannot drive it.

use std::collections::{BTreeMap, VecDeque};
use std::convert::Infallible;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atlas_app::paths::Dirs;
use atlas_app::view::Update;
use atlas_app::{Core, Mode, Options};
use atlas_jobs::ScanConfig;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{CACHE_CONTROL, CONTENT_TYPE, ORIGIN};
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{Value, json};

/// Updates kept for a page that polls.
const KEPT: usize = 512;
const POLL_WAIT: Duration = Duration::from_secs(20);
/// The largest call body read.
const MAX_CALL: usize = 4 << 20;

#[derive(Default)]
struct Feed {
    state: Mutex<FeedState>,
    changed: Condvar,
}

#[derive(Default)]
struct FeedState {
    /// The number of the last update.
    last: u64,
    kept: VecDeque<(u64, Update)>,
    /// The highest number a page asked for updates after: the page holds every update up to it.
    held: u64,
}

impl Feed {
    fn push(&self, update: Update) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last += 1;
        let number = state.last;
        state.kept.push_back((number, update));
        while state.kept.len() > KEPT {
            state.kept.pop_front();
        }
        self.changed.notify_all();
    }

    fn after(&self, after: u64) -> Value {
        let deadline = Instant::now() + POLL_WAIT;
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if after > state.held && after <= state.last {
            state.held = after;
            self.changed.notify_all();
        }
        loop {
            let FeedState { last, kept, .. } = &*state;
            let oldest = kept.front().map_or(*last + 1, |(number, _)| *number);
            if after > *last || after + 1 < oldest {
                return json!({ "resync": true, "last": last });
            }
            if after < *last {
                let updates: Vec<&Update> = kept
                    .iter()
                    .filter(|(number, _)| *number > after)
                    .map(|(_, update)| update)
                    .collect();
                return json!({ "last": last, "updates": updates });
            }
            let now = Instant::now();
            if now >= deadline {
                return json!({ "last": last, "updates": [] });
            }
            state = self
                .changed
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn last(&self) -> u64 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).last
    }

    /// Waits until the page holds an update of `topic` that `ready` accepts: the topic's newest
    /// update is looked at each time the feed changes, so an older state never answers for the
    /// present one.
    fn wait_held(&self, topic: &str, ready: impl Fn(&Value) -> bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        // The accepted update's number, once there is one.
        let mut number = None;
        loop {
            if number.is_none() {
                number = state
                    .kept
                    .iter()
                    .rev()
                    .find(|(_, update)| update.topic == topic)
                    .filter(|(_, update)| ready(&update.data))
                    .map(|(number, _)| *number);
            }
            if number.is_some_and(|number| state.held >= number) {
                return;
            }
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }
}

struct Args {
    dist: PathBuf,
    port: u16,
    data: Option<PathBuf>,
    scene: String,
    retry_scale: u32,
    request_log: Option<PathBuf>,
}

/// The request log (`--request-log`): each line is written and flushed as it happens, so a run
/// that is killed keeps every line before it.
struct RequestLog(Mutex<File>);

impl RequestLog {
    fn line(&self, text: &str) {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis());
        let mut file = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(file, "{ms} {text}");
        let _ = file.flush();
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        dist: PathBuf::from("dist"),
        port: 0,
        data: None,
        scene: "demo".into(),
        retry_scale: 1,
        request_log: None,
    };
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or_else(|| format!("{word} needs a value"));
        match word.as_str() {
            "--dist" => args.dist = PathBuf::from(value()?),
            "--port" => {
                args.port = value()?
                    .parse()
                    .map_err(|_| "--port needs a number".to_string())?
            }
            "--data" => args.data = Some(PathBuf::from(value()?)),
            "--scene" => args.scene = value()?,
            "--retry-scale" => {
                args.retry_scale = value()?
                    .parse()
                    .ok()
                    .filter(|&scale| scale >= 1)
                    .ok_or_else(|| "--retry-scale needs a whole number from 1".to_string())?
            }
            "--request-log" => args.request_log = Some(PathBuf::from(value()?)),
            _ => return Err(format!("unknown argument {word}")),
        }
    }
    Ok(args)
}

fn main() {
    atlas_app::started();
    let args = match parse_args() {
        Ok(args) => args,
        Err(error) => {
            eprintln!(
                "atlas-ui-bridge: {error}\nusage: atlas-ui-bridge [--dist DIR] [--port N] [--data DIR] [--scene demo|empty] [--retry-scale N]"
            );
            std::process::exit(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("atlas-ui-bridge: the runtime cannot start: {error}");
            std::process::exit(1);
        }
    };
    let data = args.data.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("atlas-ui-bridge-{}", std::process::id()))
    });
    let mut options = Options::new(Some(Dirs::under(data)), Mode::Sim);
    options.scene = args.scene.clone();
    options.retry_scale = args.retry_scale;
    // The simulated world answers from memory, so the bridge scans it often: a test waits for
    // what the scan sees, and a two-second scan made every test wait seconds for each change.
    options.scan = ScanConfig {
        tick: Duration::from_millis(50),
        interval: Duration::from_millis(250),
        ..ScanConfig::default()
    };
    let core = runtime.block_on(Core::open(options));

    let feed = Arc::new(Feed::default());
    {
        let feed = Arc::clone(&feed);
        let core = core.clone();
        let mut updates = core.subscribe();
        runtime.spawn(async move {
            loop {
                match updates.recv().await {
                    Ok(update) => feed.push(update),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        for (topic, data) in core.topics() {
                            feed.push(Update { topic, data });
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        });
    }

    let listener = match std::net::TcpListener::bind(("127.0.0.1", args.port)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!(
                "atlas-ui-bridge: cannot listen on 127.0.0.1:{}: {error}",
                args.port
            );
            std::process::exit(1);
        }
    };
    let port = listener.local_addr().map_or(args.port, |addr| addr.port());
    let origin = format!("http://127.0.0.1:{port}");
    println!("atlas-ui-bridge: listening on {origin}");

    let log = match &args.request_log {
        Some(path) => match File::create(path) {
            Ok(file) => Some(Arc::new(RequestLog(Mutex::new(file)))),
            Err(error) => {
                eprintln!(
                    "atlas-ui-bridge: cannot write the request log {}: {error}",
                    path.display()
                );
                std::process::exit(1);
            }
        },
        None => None,
    };
    let shared = Arc::new(Shared {
        core,
        handle: runtime.handle().clone(),
        feed,
        dist: args.dist.clone(),
        origin,
        log,
        answered: Mutex::default(),
        answered_changed: Condvar::new(),
    });
    runtime.block_on(accept(listener, shared));
}

/// What every connection's requests are answered from.
struct Shared {
    core: Core,
    handle: tokio::runtime::Handle,
    feed: Arc<Feed>,
    dist: PathBuf,
    origin: String,
    log: Option<Arc<RequestLog>>,
    /// How many times each call was answered, by name and device (see [`answered_key`]).
    answered: Mutex<BTreeMap<String, u64>>,
    answered_changed: Condvar,
}

/// A call's name, and the device it names (its `id`) after a space when it names one.
fn answered_key(name: &str, id: Option<&str>) -> String {
    match id {
        Some(id) => format!("{name} {id}"),
        None => name.to_owned(),
    }
}

/// What `POST /ready` waits for (see the module's words).
#[derive(serde::Deserialize)]
struct Ready {
    answered: Option<Answered>,
    board: Option<String>,
    log: Option<String>,
    #[serde(default)]
    install_ended: bool,
    flash: Option<FlashReady>,
}

/// What a `/ready` waits for on the flash page: the run's step `step` in one of `states` (by
/// default any state it rests in: not pending or running) with at least `attempt` tries, the run's
/// status in `status`, and the disk write's status in `disk` and its phase in `phase`. Each that is
/// given must hold.
#[derive(serde::Deserialize)]
struct FlashReady {
    step: Option<String>,
    states: Option<Vec<String>>,
    attempt: Option<u64>,
    status: Option<Vec<String>>,
    disk: Option<Vec<String>>,
    phase: Option<Vec<String>>,
}

impl FlashReady {
    fn accepts(&self, view: &Value) -> bool {
        let among = |value: &Value, words: &[String]| {
            value
                .as_str()
                .is_some_and(|value| words.iter().any(|word| word == value))
        };
        let step_ok = self.step.as_deref().is_none_or(|key| {
            let steps = view["run"]["flow"]["steps"].as_array();
            let Some(step) = steps.and_then(|steps| steps.iter().find(|step| step["key"] == key))
            else {
                return false;
            };
            let state_ok = match &self.states {
                Some(states) => among(&step["state"], states),
                None => !matches!(step["state"].as_str(), Some("pending" | "running") | None),
            };
            state_ok
                && self
                    .attempt
                    .is_none_or(|at_least| step["attempt"].as_u64() >= Some(at_least))
        });
        step_ok
            && self
                .status
                .as_deref()
                .is_none_or(|words| among(&view["run"]["status"], words))
            && self
                .disk
                .as_deref()
                .is_none_or(|words| among(&view["disk"]["status"], words))
            && self
                .phase
                .as_deref()
                .is_none_or(|words| among(&view["disk"]["phase"], words))
    }
}

#[derive(serde::Deserialize)]
struct Answered {
    call: String,
    id: Option<String>,
    count: u64,
}

/// Waits until the app is ready as `ready` asks (see the module's words).
fn wait_ready(ready: &Ready, shared: &Shared) -> Result<Value, String> {
    if let Some(answered) = &ready.answered {
        let key = answered_key(&answered.call, answered.id.as_deref());
        let mut counts = shared.answered.lock().unwrap_or_else(|e| e.into_inner());
        while counts.get(&key).copied().unwrap_or(0) < answered.count {
            counts = shared
                .answered_changed
                .wait(counts)
                .unwrap_or_else(|e| e.into_inner());
        }
    }
    if let Some(board) = &ready.board {
        let read = shared
            .handle
            .block_on(atlas_app::call::call(
                &shared.core,
                "sim.board_read",
                json!({ "id": board }),
            ))
            .map_err(|error| error.0)?;
        let topic = read["topic"].as_str().unwrap_or_default();
        let number = read["read"].as_u64().unwrap_or(u64::MAX);
        shared.feed.wait_held(topic, |view| {
            view.get("read").and_then(Value::as_u64) >= Some(number)
                && ready.log.as_deref().is_none_or(|words| {
                    view["logs"].as_array().is_some_and(|lines| {
                        lines.iter().any(|line| {
                            line["text"]
                                .as_str()
                                .is_some_and(|text| text.contains(words))
                        })
                    })
                })
                && (!ready.install_ended
                    || view["install"].is_null()
                    || view["install"]["final"] == Value::Bool(true))
        });
    }
    if let Some(flash) = &ready.flash {
        shared
            .feed
            .wait_held(atlas_app::flash::TOPIC, |view| flash.accepts(view));
    }
    let counts = shared.answered.lock().unwrap_or_else(|e| e.into_inner());
    Ok(json!({ "answered": *counts }))
}

/// Takes connections for as long as the bridge runs: each one is its own task.
async fn accept(listener: std::net::TcpListener, shared: Arc<Shared>) {
    let listener = listener
        .set_nonblocking(true)
        .and_then(|()| tokio::net::TcpListener::from_std(listener));
    let listener = match listener {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("atlas-ui-bridge: cannot take connections: {error}");
            std::process::exit(1);
        }
    };
    let next = AtomicU64::new(0);
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            // A connection that failed before it was taken (reset, out of files): the next one is
            // taken as usual.
            Err(error) => {
                eprintln!("atlas-ui-bridge: a connection could not be taken: {error}");
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
        };
        let connection = next.fetch_add(1, Ordering::Relaxed);
        let shared = Arc::clone(&shared);
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |request| {
                let shared = Arc::clone(&shared);
                async move { Ok::<_, Infallible>(answer(request, connection, shared).await) }
            });
            // A connection the browser drops mid-request ends here; nothing else depends on it.
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await;
        });
    }
}

/// One request: read, logged, and answered on a blocking thread.
async fn answer(
    request: Request<Incoming>,
    connection: u64,
    shared: Arc<Shared>,
) -> Response<Full<Bytes>> {
    let what = format!("c{connection} {} {}", request.method(), request.uri());
    if let Some(log) = &shared.log {
        log.line(&format!("begin {what}"));
    }
    let started = Instant::now();
    let method = request.method().clone();
    let url = request.uri().path_and_query().map_or_else(
        || request.uri().path().to_owned(),
        |pq| pq.as_str().to_owned(),
    );
    let from = request
        .headers()
        .get(ORIGIN)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = if method == Method::POST {
        match Limited::new(request.into_body(), MAX_CALL).collect().await {
            Ok(collected) => Some(collected.to_bytes()),
            Err(_) => None,
        }
    } else {
        Some(Bytes::new())
    };
    let worked = Arc::clone(&shared);
    let (reply, call) =
        tokio::task::spawn_blocking(move || serve(&method, &url, from.as_deref(), body, &worked))
            .await
            .unwrap_or_else(|_| {
                (
                    json_reply(
                        500,
                        &json!({ "error": "the bridge failed while answering" }),
                    ),
                    None,
                )
            });
    if let Some(log) = &shared.log {
        let took = started.elapsed().as_millis();
        let call = call.map(|name| format!(" call {name}")).unwrap_or_default();
        log.line(&format!("end {what} {took} ms{call}"));
    }
    reply
}

fn reply(status: u16, kind: &str, body: impl Into<Bytes>) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(body.into()));
    *response.status_mut() =
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    if let Ok(value) = kind.parse() {
        response.headers_mut().insert(CONTENT_TYPE, value);
    }
    response.headers_mut().insert(
        CACHE_CONTROL,
        hyper::header::HeaderValue::from_static("no-store"),
    );
    response
}

fn json_reply(status: u16, body: &Value) -> Response<Full<Bytes>> {
    reply(status, "application/json", body.to_string())
}

/// Answers one request. Gives the call's name for a `/call` whose body was read, for the log.
/// `body` is `None` for a call whose body could not be read (or was over [`MAX_CALL`]).
fn serve(
    method: &Method,
    url: &str,
    from: Option<&str>,
    body: Option<Bytes>,
    shared: &Shared,
) -> (Response<Full<Bytes>>, Option<String>) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    match (method, path) {
        (&Method::POST, "/call") => {
            if from != Some(shared.origin.as_str()) {
                return (
                    json_reply(
                        403,
                        &json!({ "error": "calls are answered only to the page this bridge serves" }),
                    ),
                    None,
                );
            }
            let Some(body) = body else {
                return (
                    json_reply(400, &json!({ "error": "the call could not be read" })),
                    None,
                );
            };
            let Ok(asked) = serde_json::from_slice::<Value>(&body) else {
                return (
                    json_reply(400, &json!({ "error": "the call is not JSON" })),
                    None,
                );
            };
            let name = asked
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let arguments = asked.get("args").cloned().unwrap_or(Value::Null);
            let key = answered_key(&name, arguments.get("id").and_then(Value::as_str));
            let mut answer =
                match shared
                    .handle
                    .block_on(atlas_app::call::call(&shared.core, &name, arguments))
                {
                    Ok(value) => json!({ "ok": value }),
                    Err(error) => json!({ "error": error.0 }),
                };
            if name == "snapshot" {
                // The page follows updates from the number its snapshot was taken at.
                answer["last"] = json!(shared.feed.last());
            }
            *shared
                .answered
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entry(key)
                .or_default() += 1;
            shared.answered_changed.notify_all();
            (json_reply(200, &answer), Some(name))
        }
        (&Method::POST, "/ready") => {
            if from != Some(shared.origin.as_str()) {
                return (
                    json_reply(
                        403,
                        &json!({ "error": "calls are answered only to the page this bridge serves" }),
                    ),
                    None,
                );
            }
            let ready = body
                .as_deref()
                .and_then(|body| serde_json::from_slice::<Ready>(body).ok());
            let Some(ready) = ready else {
                return (
                    json_reply(400, &json!({ "error": "the ready ask could not be read" })),
                    None,
                );
            };
            let answer = match wait_ready(&ready, shared) {
                Ok(value) => json!({ "ok": value }),
                Err(error) => json!({ "error": error }),
            };
            (json_reply(200, &answer), None)
        }
        (&Method::GET, "/updates") => {
            let after = query
                .split('&')
                .find_map(|pair| pair.strip_prefix("after="))
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            (json_reply(200, &shared.feed.after(after)), None)
        }
        (&Method::GET, _) => (serve_file(&shared.dist, path), None),
        _ => (
            json_reply(405, &json!({ "error": "not a call this bridge answers" })),
            None,
        ),
    }
}

fn serve_file(dist: &Path, path: &str) -> Response<Full<Bytes>> {
    let relative = path.trim_start_matches('/');
    let relative = if relative.is_empty() {
        "index.html"
    } else {
        relative
    };
    let inside = Path::new(relative)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    let file = dist.join(relative);
    let bytes = if inside {
        std::fs::read(&file).ok()
    } else {
        None
    };
    let Some(bytes) = bytes else {
        return reply(404, "text/plain; charset=utf-8", "not found");
    };
    let kind = match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    };
    reply(200, kind, bytes)
}
