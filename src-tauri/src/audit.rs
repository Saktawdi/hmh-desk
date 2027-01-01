use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

// Opt-in diagnostics never include IPC arguments, paths or error strings.
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static TRACE: LazyLock<Option<std::sync::mpsc::SyncSender<String>>> = LazyLock::new(|| {
    if std::env::var_os("HMH_DESK_STARTUP_TRACE").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel::<String>(64);
    std::thread::spawn(move || {
        use std::io::Write;
        for line in rx {
            let _ = writeln!(std::io::stderr(), "{line}");
        }
    });
    Some(tx)
});
fn trace(event: &'static str, code: &'static str) {
    if let Some(tx) = TRACE.as_ref() {
        let line = json!({"time":chrono::Utc::now().to_rfc3339(), "channel":"system",
            "elapsed_ms":START.elapsed().as_millis(), "event":event, "result":code});
        let _ = tx.try_send(line.to_string());
    }
}
pub fn phase(event: &'static str) {
    LazyLock::force(&START);
    trace(event, "OK");
}
pub fn startup_error(event: &'static str, code: &'static str) {
    system(event, START.elapsed().as_millis(), code);
    trace(event, code);
}

static LOG: LazyLock<Mutex<VecDeque<Value>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(128)));
static ID: AtomicU64 = AtomicU64::new(1);
fn record(channel: &str, event: &str, trace: u64, ms: u128, code: &str) {
    if let Ok(mut buf) = LOG.lock() {
        if buf.len() >= 128 {
            buf.pop_front();
        }
        buf.push_back(json!({"time":chrono::Utc::now().to_rfc3339(),"channel":channel,"event":event,"trace_id":trace,"request_id":trace,"duration_ms":ms,"result":code,"level":if code=="OK"&&ms<1000{"info"}else{"warn"}}));
    }
}
pub fn system(name: &str, ms: u128, code: &str) {
    record("system", name, ID.fetch_add(1, Ordering::Relaxed), ms, code)
}
pub fn call<T, E: std::fmt::Display>(
    name: &'static str,
    mutation: bool,
    task: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let trace = ID.fetch_add(1, Ordering::Relaxed);
    let start = Instant::now();
    let out = task();
    let ms = start.elapsed().as_millis();
    let code = out
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_else(|| "OK".into());
    if mutation {
        record("business", name, trace, ms, &code)
    }
    if ms >= 1000 || out.is_err() {
        record("system", name, trace, ms, &code)
    }
    out
}
