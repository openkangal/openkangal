// SPDX-License-Identifier: AGPL-3.0-or-later
//! `running_work`: how a long call goes, in a few words instead of the whole
//! state (docs/design/mcp.md §7, "Long operations"). While one runs it is
//! answered where calls are posted ([`crate::mailbox`]); else here.

use super::*;
use kangal_core::runs::State;

pub(crate) const RUNNING_WORK: &str = "running_work";

pub(super) fn definitions() -> Vec<Value> {
    vec![tool(
        RUNNING_WORK,
        "How a long call goes, briefly and at once while the program is busy; ask it after an answer \
         still_running, not the longer get_state. 'busy', 'running' with the tool and its seconds so \
         far, 'last_call' with the tool that ended last, its seconds and is_error; 'answer' is what \
         a call of yours answered when it came too late for you, 'answer_of' which call that was, \
         'answer_note' how to read on in it, 'earlier_answers' those before; they are kept until you \
         call another tool. 'found' is what a running clash check found so far. 'runs' is the run list of studies \
         computed beside the calls (ana_compute with f_ana_in_list, or ana_run_list), with their state, their \
         seconds and those foretold from earlier runs (told_seconds) and the other computer it goes to, if it does; 'runs_go' is false once nothing of it is left to do.",
        schema(json!({}), &[]),
    )]
}

pub(super) fn call(h: &Handler, ws: &mut Workspace) -> Reply {
    let activity = h.activity.clone().unwrap_or_default();
    let mut work = activity.work(h.clients.name(), true);
    ws.follow_runs();
    let lang = ws.lang;
    let list = ws.cx.runs.list();
    let runs = list.runs.iter().map(|r| {
        json!({
            "study": r.name,
            "analysis": r.of,
            "state": state_key(&r.state),
            "text": r.text(lang),
            "seconds": r.seconds().map(|s| s.round()),
            "told_seconds": r.told.map(|s| s.round()),
            "process": r.process(),
            "computer": r.on,
        })
    });
    if !list.runs.is_empty() {
        work["runs"] = runs.collect();
        work["runs_go"] = json!(list.goes());
    }
    Reply::ok(work.to_string())
}

fn state_key(state: &State) -> &'static str {
    match state {
        State::Waiting => "waiting",
        State::Running => "running",
        State::Done => "done",
        State::Failed(_) => "failed",
        State::Stopped => "stopped",
    }
}
