//! Process-local accounting. Never log request bodies or desktop data.
use serde_json::{Value, json};
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::{Duration, Instant};

static LIMIT: OnceLock<Duration> = OnceLock::new();
static TOTALS: OnceLock<Totals> = OnceLock::new();

#[derive(Default)]
struct Totals {
    calls: AtomicU64,
    operations: AtomicU64,
    errors: AtomicU64,
    input: AtomicU64,
    output: AtomicU64,
    micros: AtomicU64,
    queries: AtomicU64,
    diffs: AtomicU64,
}

pub fn enabled() -> bool {
    TOTALS.get().is_some()
}

pub fn query(diff: bool) {
    if let Some(t) = TOTALS.get() {
        t.queries.fetch_add(1, Relaxed);
        if diff {
            t.diffs.fetch_add(1, Relaxed);
        }
    }
}

pub fn configure(stats: bool, limit: Option<u64>) {
    if stats {
        TOTALS.get_or_init(Totals::default);
    }
    if let Some(ms) = limit {
        LIMIT.get_or_init(|| Duration::from_millis(ms));
    }
}

tokio::task_local! { static DEADLINE: Instant; }

pub fn check_input() -> crate::Result<()> {
    if DEADLINE
        .try_with(|end| Instant::now() >= *end)
        .unwrap_or(false)
    {
        return Err("outcome_unknown");
    }
    Ok(())
}

pub async fn timed<T>(
    seconds: u64,
    gesture: bool,
    work: impl Future<Output = T>,
) -> Result<T, tokio::time::error::Elapsed> {
    if let Some(totals) = TOTALS.get() {
        totals.operations.fetch_add(1, Relaxed);
    }
    let default = Duration::from_secs(seconds);
    let limit = default.min(LIMIT.get().copied().unwrap_or(default));
    // Let in-flight gestures release held keys at the next guard.
    let hard = if gesture { default } else { limit };
    DEADLINE
        .scope(Instant::now() + limit, tokio::time::timeout(hard, work))
        .await
}

pub fn record(start: Instant, input: Option<usize>, output: &Value, failed: bool) {
    let Some(totals) = TOTALS.get() else {
        return;
    };
    let us = start.elapsed().as_micros() as u64;
    let bytes = output.to_string().len() as u64;
    let request = input.unwrap_or_default() as u64;
    let incoming = totals.input.fetch_add(request, Relaxed) + request;
    let outgoing = totals.output.fetch_add(bytes, Relaxed) + bytes;
    let total = incoming + outgoing;
    let stats = json!({
        "calls": totals.calls.fetch_add(1, Relaxed) + 1,
        "operations": totals.operations.load(Relaxed),
        "errors": totals.errors.fetch_add(u64::from(failed), Relaxed) + u64::from(failed),
        "elapsed_ms": us/1000,
        "total_elapsed_us":totals.micros.fetch_add(us,Relaxed)+us,
        "ui_queries":totals.queries.load(Relaxed),
        "ui_diffs":totals.diffs.load(Relaxed),
        "estimated_input_tokens":incoming.div_ceil(3),
        "estimated_output_tokens":outgoing.div_ceil(3),
        "input_bytes": input,
        "output_bytes": bytes,
        "estimated_tokens": total.div_ceil(3),
    });
    eprintln!("{stats}");
}
