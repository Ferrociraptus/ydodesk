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
    bytes: AtomicU64,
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
    let bytes = output.to_string().len();
    let size = (input.unwrap_or_default() + bytes) as u64;
    let total = totals.bytes.fetch_add(size, Relaxed) + size;
    let stats = json!({
        "calls": totals.calls.fetch_add(1, Relaxed) + 1,
        "operations": totals.operations.load(Relaxed),
        "errors": totals.errors.fetch_add(u64::from(failed), Relaxed) + u64::from(failed),
        "elapsed_ms": start.elapsed().as_millis(),
        "input_bytes": input,
        "output_bytes": bytes,
        "estimated_tokens": total.div_ceil(3),
    });
    eprintln!("{stats}");
}
