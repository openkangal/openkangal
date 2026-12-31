// SPDX-License-Identifier: AGPL-3.0-or-later
//! `stop_calls`: the calls of a client end as the window's Cancel ends its
//! long operations (docs/design/mcp.md §7, "Long operations"). It is answered
//! where calls are posted ([`crate::mailbox`]), for the thread that owns the
//! session is busy with the very call; when it comes as far as the handler,
//! nothing runs.

use super::*;

pub(crate) const STOP_CALLS: &str = "stop_calls";

pub(super) fn definitions() -> Vec<Value> {
    vec![tool(
        STOP_CALLS,
        "Stop the calls of yours that still run or wait, as Cancel in the window does: after an \
         answer still_running, or when a picture or a computation takes too long. Answered at once \
         while the program is busy: 'stopping' says how many were told to stop, 'running' which call \
         the program is at and 'running_stops' whether that one is among them. If it is not, it is of \
         another client, or of yours before you connected again: 'all' true stops every client's \
         calls. A call that waited is not begun; one that runs ends at the next place it \
         can (updates, previews, meshes, results, pictures) and leaves the document as it was. Poll \
         running_work until busy is false.",
        schema(
            json!({"all": {
                "type": "boolean",
                "description": "Also the calls of other clients (default false)"
            }}),
            &[],
        ),
    )]
}

/// Does the call `message` of this tool mean the calls of every client?
pub(crate) fn means_all(message: &str) -> bool {
    let read: Value = serde_json::from_str(message).unwrap_or_default();
    read["params"]["arguments"]["all"] == true
}

/// The answer when `count` calls were told to stop while `running` ran (the
/// `running` of `activity`), which `stops` when it is one of them.
pub(crate) fn stopping(count: usize, running: Value, stops: bool) -> Value {
    let goes_on = !running.is_null() && !stops;
    let mut told = json!({"stopping": count, "running": running, "running_stops": stops});
    if goes_on {
        told["note"] = json!(
            "the call that runs is not one of yours, or you connected again since: it goes on. \
             stop_calls {\"all\": true} stops it"
        );
    }
    told
}

/// The tool where nothing runs.
pub(super) fn call() -> Reply {
    Reply::ok(stopping(0, Value::Null, false).to_string())
}
