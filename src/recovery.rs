//! Request-local receipts survive cancellation of a timed dispatch.
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::BTreeMap;

use crate::wm::{Axis, Rectangle};

type FrameDifference = (BTreeMap<Axis, i64>, Rectangle);
tokio::task_local! { static DIFFERENCE: Cell<Option<FrameDifference>>; }

pub fn geometry_mismatch(requested: BTreeMap<Axis, i64>, actual: Rectangle) {
    DIFFERENCE.with(|d| d.set(Some((requested, actual))));
}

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
    DIFFERENCE.scope(Cell::new(None), receipt(work)).await
}

async fn receipt(work: impl Future<Output = Result<Value, Value>>) -> Result<Value, Value> {
    PATHS
        .scope(Cell::new(None), async {
            work.await.map_err(|mut err| {
                if let Some((requested, actual)) = DIFFERENCE.with(Cell::take) {
                    if !err.is_object() {
                        err = json!({"error":err});
                    }
                    err["requested"] = json!(requested);
                    err["actual"] = json!(actual);
                    err["verified"] = json!(false);
                    err["retry_safe"] = json!(false);
                }
                let fill = err == "fill_unverified" || err["error"] == "fill_unverified";
                let launch = matches!(
                    err.as_str().or(err["error"].as_str()),
                    Some("launch_ambiguous" | "launch_unverified")
                );
                if launch || fill || err == "outcome_unknown" || err["error"] == "outcome_unknown" {
                    if !err.is_object() {
                        err = json!({"error":err});
                    }
                    if fill {
                        err["accepted"] = json!(true);
                        err["effect_verified"] = json!(false);
                    }
                    err["retry_safe"] = json!(false);
                    if launch {
                        err["requested"] = json!(true);
                    }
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
