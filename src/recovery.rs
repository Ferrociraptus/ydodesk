//! Request-local receipts survive cancellation of a timed dispatch.
use serde_json::{Value, json};
use std::cell::Cell;

#[derive(Default, Clone, Copy)]
struct Progress {
    completed: usize,
    last: Option<[i32; 2]>,
}

tokio::task_local! { static PATHS: Cell<Option<Progress>>; }

pub fn stroke(completed: usize, verified: Option<[i32; 2]>) {
    PATHS.with(|p| {
        let last = verified.or_else(|| p.get()?.last);
        p.set(Some(Progress { completed, last }));
    });
}

pub fn reset() {
    let _ = PATHS.try_with(|p| p.set(None));
}

pub async fn track(work: impl Future<Output = Result<Value, Value>>) -> Result<Value, Value> {
    PATHS
        .scope(Cell::new(None), async {
            work.await.map_err(|mut err| {
                if err == "outcome_unknown" || err["error"] == "outcome_unknown" {
                    if !err.is_object() {
                        err = json!({"error":"outcome_unknown"});
                    }
                    err["retry_safe"] = json!(false);
                    err["recovery_required"] = json!(true);
                    if let Some(p) = PATHS.with(Cell::get) {
                        err["completed"] = json!(p.completed);
                        err["interrupted"] = json!(p.completed + 1);
                        err["last_verified"] = json!(p.last);
                    }
                }
                err
            })
        })
        .await
}
