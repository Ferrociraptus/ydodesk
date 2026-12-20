//! Process-local accounting. Never log request bodies or desktop data.
use serde_json::{Value, json};
use std::cell::Cell;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static LIMIT: OnceLock<Duration> = OnceLock::new();
static TOTALS: OnceLock<Mutex<Totals>> = OnceLock::new();

#[derive(Default)]
struct Totals {
    calls: u64,
    operations: u64,
    errors: u64,
    input: u64,
    output: u64,
    micros: u64,
    queries: u64,
    diffs: u64,
}

pub fn enabled() -> bool {
    TOTALS.get().is_some()
}

pub fn query(diff: bool) {
    let _ = CURRENT.try_with(|c| {
        let mut counts = c.get();
        counts.queries += 1;
        counts.diffs += u64::from(diff);
        c.set(counts);
    });
}

pub fn configure(stats: bool, limit: Option<u64>) {
    if stats {
        TOTALS.get_or_init(Mutex::default);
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
    let _ = CURRENT.try_with(|c| {
        let mut counts = c.get();
        counts.operations += 1;
        c.set(counts);
    });
    let default = Duration::from_secs(seconds);
    let limit = default.min(LIMIT.get().copied().unwrap_or(default));
    // Let in-flight gestures release held keys at the next guard.
    let hard = if gesture { default } else { limit };
    DEADLINE
        .scope(Instant::now() + limit, tokio::time::timeout(hard, work))
        .await
}

// One scope per outer request. Concurrent MCP calls cannot charge each other.
#[derive(Clone, Copy, Default)]
struct Counts {
    operations: u64,
    queries: u64,
    diffs: u64,
}

tokio::task_local! { static CURRENT: Cell<Counts>; }

pub struct Cost {
    pub cmd: &'static str,
    start: Instant,
    counts: Counts,
}

impl Cost {
    pub fn new(cmd: &'static str) -> Self {
        Self {
            cmd,
            start: Instant::now(),
            counts: Counts::default(),
        }
    }

    pub async fn measure<T>(&mut self, work: impl Future<Output = T>) -> T {
        if !enabled() {
            return work.await;
        }
        CURRENT
            .scope(Cell::default(), async {
                let output = work.await;
                self.counts = CURRENT.with(Cell::get);
                output
            })
            .await
    }

    pub fn record_result(self, bytes: usize, reply: &Result<Value, Value>) {
        let (Ok(data) | Err(data)) = reply;
        self.record(Some(bytes), data, reply.is_err());
    }

    pub fn record(self, input: Option<usize>, output: &Value, failed: bool) {
        let Some(totals) = TOTALS.get() else {
            return;
        };
        let us = self.start.elapsed().as_micros() as u64;
        let bytes = output.to_string().len() as u64;
        let request = input.unwrap_or_default() as u64;
        let errors = u64::from(failed);
        // Keep rounding additive across emitted rows, including concurrent readers.
        let mut t = totals.lock().unwrap_or_else(|e| e.into_inner());
        let before = (t.input + t.output).div_ceil(3);
        let incoming = t.input.div_ceil(3);
        let outgoing = t.output.div_ceil(3);
        t.calls += 1;
        t.errors += errors;
        t.input += request;
        t.output += bytes;
        t.micros += us;
        t.queries += self.counts.queries;
        t.diffs += self.counts.diffs;
        t.operations += self.counts.operations;
        let total = (t.input + t.output).div_ceil(3);
        let stats = json!({
            "calls": t.calls,
            "operations": t.operations,
            "errors": t.errors,
            "elapsed_ms": us / 1000,
            "total_elapsed_us": t.micros,
            "ui_queries": t.queries,
            "ui_diffs": t.diffs,
            "estimated_input_tokens": t.input.div_ceil(3),
            "estimated_output_tokens": t.output.div_ceil(3),
            "input_bytes": input,
            "output_bytes": bytes,
            "estimated_tokens": total,
            "delta": {
                "cmd": self.cmd,
                "operations": self.counts.operations,
                "errors": errors,
                "ui_queries": self.counts.queries,
                "ui_diffs": self.counts.diffs,
                "elapsed_us": us,
                "estimated_tokens": total - before,
                "estimated_input_tokens": t.input.div_ceil(3) - incoming,
                "estimated_output_tokens": t.output.div_ceil(3) - outgoing,
            },
        });
        eprintln!("{stats}");
    }
}

#[tokio::test]
async fn overlapping_requests_keep_separate_counts() {
    configure(true, None);
    let mut group = Cost::new("js");
    let mut other = Cost::new("ui");
    tokio::join!(
        group.measure(async {
            timed(1, false, async { query(true) }).await.unwrap();
            tokio::task::yield_now().await;
            timed(1, false, async {}).await.unwrap();
        }),
        other.measure(async {
            timed(1, false, async { query(false) }).await.unwrap();
        })
    );
    assert_eq!(group.counts.operations, 2);
    assert_eq!(other.counts.operations, 1);
    assert_eq!(group.counts.queries, 1);
    assert_eq!(group.counts.diffs, 1);
    assert_eq!(other.counts.diffs, 0);
}
