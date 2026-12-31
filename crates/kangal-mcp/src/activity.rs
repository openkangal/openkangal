// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the session thread is doing, readable from the transport threads
//! (audit T14-c, T14-n; docs/design/mcp.md §8 "Long operations").
//!
//! The thread that owns the session handles one call at a time. A long one
//! (an update of a large part) keeps every other call waiting, and a client
//! could not tell "busy" from "hung". The [`Handler`](crate::Handler) marks
//! the tool call it runs here, and keeps the last `get_state` answer. A
//! transport thread ([`Mailbox::call`](crate::mailbox::Mailbox::call)) then
//! answers a plain `get_state` at once while a call runs, from that answer
//! marked stale, with `activity.busy` true and the running tool; and a tool
//! call that runs past the answer time is answered "still running" instead
//! of with an error. The answer of such a call is kept for `running_work`,
//! which tells how the work goes without the state.

use crate::late::{Late, LateAnswers, Wait};
use kangal_core::i18n::Lang;
use kangal_core::progress::{self, Progress};
use kangal_core::progress_words;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// The shared record: cheap to clone, one per session thread.
#[derive(Clone, Default)]
pub struct Activity(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// Who made the call that is handled, and whether they still wait.
    caller: (String, Wait),
    /// The tool call being handled.
    running: Option<Running>,
    /// Through which it is told to stop.
    progress: Option<Arc<Progress>>,
    /// What the window works on, for the person or for a call.
    window: Option<InWindow>,
    /// The last tool call that finished.
    last: Option<Last>,
    /// The answers that came too late for who made the call.
    late: LateAnswers,
    /// The text of the last `get_state` answer (of the active document), and
    /// the client it was given to.
    state: Option<(String, String)>,
    tools: Tools,
}

struct Running {
    tool: String,
    start: Option<u64>,
    caller: (String, Wait),
}

struct InWindow {
    lang: Lang,
    name: String,
    progress: Arc<Progress>,
    start: Option<u64>,
}

/// What is worked on.
struct On {
    words: String,
    seconds: Option<u64>,
    /// In thousandths, where the whole is known.
    done: Option<u16>,
    /// How much was found so far, and the last of it.
    found: Vec<String>,
}

impl On {
    fn of(lang: Lang, progress: &Progress, name: &str, seconds: Option<u64>) -> On {
        let status = progress.status();
        On {
            words: progress_words::doing(lang, &status, name),
            seconds,
            done: status.done(),
            found: progress_words::found(lang, &status),
        }
    }
}

struct Last {
    tool: String,
    seconds: Option<u64>,
    is_error: bool,
}

/// What `tools/list` depends on, for the clients that ask while the session
/// thread is busy.
#[derive(Clone, Default)]
pub struct Tools {
    /// The sets a new client begins with, and those of the others.
    pub start: Vec<&'static str>,
    pub of_clients: Vec<(String, Vec<&'static str>)>,
    /// Answers carry their structured content too (`--output-schemas`).
    pub schemas: bool,
    /// The host takes pictures of its window.
    pub screenshots: bool,
}

/// Asking how it goes is no work.
fn looks(tool: &str) -> bool {
    matches!(tool, "get_state" | crate::tools::RUNNING_WORK)
}

impl Activity {
    pub fn new() -> Self {
        Activity::default()
    }

    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        // A panic while the lock was held leaves plain data: go on with it.
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut state)
    }

    /// The session thread turns to a call of `client`; `wait` says whether
    /// somebody waits for its answer.
    pub fn works_for(&self, client: &str, wait: &Wait) {
        self.with(|s| s.caller = (client.to_owned(), wait.clone()));
    }

    /// The session thread starts the tool call `tool`.
    pub fn begin(&self, tool: &str) {
        let now = kangal_core::platform::now_secs();
        self.with(|s| {
            s.running = Some(Running {
                tool: tool.to_owned(),
                start: now,
                caller: s.caller.clone(),
            });
            s.progress = progress::current();
        });
    }

    /// What the answers given from here depend on.
    pub fn know_tools(&self, tools: Tools) {
        self.with(|s| s.tools = tools);
    }

    /// The list of tools of `client`.
    pub fn tools_of(&self, client: &str) -> Value {
        let tools = self.with(|s| s.tools.clone());
        let own = tools.of_clients.iter().find(|c| c.0 == client);
        let on = own.map_or(&tools.start, |c| &c.1);
        crate::tools::list_for(on, tools.schemas, tools.screenshots)
    }

    /// `client` makes another call: the answers kept for it are of the past.
    pub fn goes_on(&self, client: &str, tool: &str) {
        if !looks(tool) {
            self.with(|s| s.late.forget(client));
        }
    }

    /// The tool call ended with the text `answer`; `note` belongs to it.
    pub fn end(&self, is_error: bool, answer: Option<&str>, note: Option<&str>) {
        let now = kangal_core::platform::now_secs();
        self.with(|s| {
            let Some(done) = s.running.take() else {
                return;
            };
            let seconds = done.start.zip(now).map(|(a, b)| b.saturating_sub(a));
            let (client, wait) = done.caller;
            if !looks(&done.tool) {
                s.last = Some(Last {
                    tool: done.tool.clone(),
                    seconds,
                    is_error,
                });
            }
            if !wait.answer() && done.tool != crate::tools::RUNNING_WORK {
                s.late.keep(Late {
                    client,
                    tool: done.tool,
                    seconds,
                    is_error,
                    text: answer.unwrap_or_default().to_owned(),
                    note: note.map(str::to_owned),
                });
            }
        });
    }

    /// The window gave its documents to work called `name`.
    pub fn window_works(&self, lang: Lang, name: &str, progress: &Arc<Progress>) {
        let work = InWindow {
            lang,
            name: name.to_owned(),
            progress: progress.clone(),
            start: kangal_core::platform::now_secs(),
        };
        self.with(|s| s.window = Some(work));
    }

    pub fn window_rests(&self) {
        self.with(|s| s.window = None);
    }

    /// Keeps `text`, a `get_state` answer, for answers while busy.
    pub fn keep_state(&self, text: &str) {
        self.with(|s| s.state = Some((s.caller.0.clone(), text.to_owned())));
    }

    /// Was the call that runs told to stop?
    pub fn running_stops(&self) -> bool {
        let told = |p: &Arc<Progress>| p.is_stopping();
        self.with(|s| s.running.is_some() && s.progress.as_ref().is_some_and(told))
    }

    /// Is a tool call being handled, and which?
    pub fn running(&self) -> Option<String> {
        self.with(|s| s.running.as_ref().map(|r| r.tool.clone()))
    }

    /// The `activity` block of a stale `get_state` answer given while a call
    /// runs: `busy` and `running` name that call.
    pub fn json(&self) -> Value {
        self.block(false)
    }

    /// The `activity` block of the `get_state` answer the session thread
    /// gives itself: it is free to give it, so `busy` is false and nothing
    /// is running; the call it runs is this `get_state` (audit T16-f: an
    /// agent polling until `busy` turned false waited for ever).
    pub fn own_json(&self) -> Value {
        self.block(true)
    }

    /// The answer of `running_work` to `client`: the activity, and the answers
    /// of its calls that came too late for it. `own_answer`: the session
    /// thread gives it.
    pub fn work(&self, client: &str, own_answer: bool) -> Value {
        self.with(|s| {
            let mut work = s.block(own_answer);
            s.late.tell(client, &mut work);
            if !own_answer {
                if let Some(on) = s.doing() {
                    work["doing"] = json!(on.words);
                    work["seconds"] = json!(on.seconds);
                    // Only where the whole is known.
                    if let Some(done) = on.done {
                        work["percent"] = json!(done / 10);
                    }
                    if !on.found.is_empty() {
                        work["found"] = json!(on.found);
                    }
                }
            }
            work
        })
    }

    fn block(&self, own_answer: bool) -> Value {
        self.with(|s| s.block(own_answer))
    }

    /// The `get_state` answer to `client` while the session thread is busy:
    /// the last state it gave, marked `stale`, with the activity.
    pub fn busy_state(&self, client: &str) -> Value {
        let (kept, activity) = self.with(|s| (s.state.clone(), s.block(false)));
        let own = kept.as_ref().is_some_and(|(of, _)| of == client);
        let mut state = kept
            .and_then(|(_, t)| serde_json::from_str::<Value>(&t).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        if !own && state["left_out"].is_object() {
            // The whole answer is kept for the client it was given to.
            state["left_out"] = json!({
                "places": state["left_out"]["places"],
                "read_on": "get_state again when busy is false",
            });
        }
        state["activity"] = activity;
        // Busy even with no tool call marked: the owner may be busy with
        // the user's own work (the window), or not have taken the call yet.
        state["activity"]["busy"] = json!(true);
        state["stale"] = json!(true);
        state["note"] = json!(
            "the application is busy with another call: this is the state of the last get_state \
             it answered; poll running_work until busy is false"
        );
        state
    }

    /// A tool call's result with `text` as its content (a JSON-RPC response
    /// with the message's id), `None` for a notification.
    pub fn tool_result(&self, message: &str, text: &str, is_error: bool) -> Option<String> {
        let v: Value = serde_json::from_str(message).ok()?;
        let id = v.get("id").filter(|id| id.is_string() || id.is_number())?;
        let name = v["params"]["name"].as_str().unwrap_or_default().to_owned();
        let structured = self.with(|s| s.tools.schemas);
        Some(
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": crate::output::tool_result(&name, text, is_error, structured),
            })
            .to_string(),
        )
    }
}

impl State {
    /// What is worked on, as the window tells the person, and for how long.
    fn doing(&self) -> Option<On> {
        let now = kangal_core::platform::now_secs();
        let since = |start: Option<u64>| start.zip(now).map(|(a, b)| b.saturating_sub(a));
        if let Some(w) = &self.window {
            return Some(On::of(w.lang, &w.progress, &w.name, since(w.start)));
        }
        let call = self.running.as_ref()?;
        let progress = self.progress.as_ref()?;
        Some(On::of(Lang::En, progress, &call.tool, since(call.start)))
    }

    fn block(&self, own_answer: bool) -> Value {
        let now = kangal_core::platform::now_secs();
        let running = self.running.as_ref().filter(|_| !own_answer);
        let running = running.map(|r| {
            json!({
                "tool": r.tool,
                "seconds": r.start.zip(now).map(|(a, b)| b.saturating_sub(a)),
            })
        });
        json!({
            "busy": running.is_some(),
            "running": running,
            "last_call": self.last.as_ref().map(|l| json!({
                "tool": l.tool,
                "seconds": l.seconds,
                "is_error": l.is_error,
            })),
        })
    }
}

/// A `tools/call` request's tool name and whether it acts on the active
/// document (no `document` argument), from the raw message.
pub fn tool_call(message: &str) -> Option<(String, bool)> {
    let v: Value = serde_json::from_str(message).ok()?;
    if v.get("method")?.as_str()? != "tools/call" {
        return None;
    }
    let params = v.get("params")?;
    let name = params.get("name")?.as_str()?.to_owned();
    let active = params
        .get("arguments")
        .and_then(|a| a.get("document"))
        .is_none_or(Value::is_null);
    Some((name, active))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_of_the_window_is_told_in_its_words() {
        let a = Activity::new();
        assert!(a.work("a", false)["doing"].is_null());
        let progress = Arc::new(Progress::new());
        a.window_works(Lang::En, "Compute", &progress);
        assert_eq!(a.work("a", false)["doing"], "Compute");
        progress.step("progress_clash", "A - B", 1, 9);
        assert_eq!(a.work("a", false)["doing"], "Checking A - B (2 of 9)");
        assert_eq!(a.work("a", false)["percent"], 11);
        assert!(a.work("a", false)["found"].is_null());
        progress.found("clash_kind_contact", "A - B, 0");
        assert_eq!(a.work("a", false)["found"][0], "Found so far: 1");
        assert_eq!(a.work("a", false)["found"][1], "Contact: A - B, 0");
        // The nine were not all.
        progress.step("progress_clash", "A - C", 9, 12);
        assert_eq!(a.work("a", false)["doing"], "Checking A - C, 10 so far");
        assert!(a.work("a", false)["percent"].is_null());
        a.window_rests();
        assert!(a.work("a", false)["doing"].is_null());
    }

    #[test]
    fn a_running_call_shows_as_busy_and_its_end_as_the_last_call() {
        let a = Activity::new();
        assert_eq!(a.json()["busy"], false);
        a.keep_state(r#"{"tree":[1]}"#);
        a.begin("set_parameter");
        assert_eq!(a.running().as_deref(), Some("set_parameter"));
        let busy = a.busy_state("");
        assert_eq!(busy["tree"], json!([1]), "the last state");
        assert_eq!(busy["stale"], true);
        assert_eq!(busy["activity"]["busy"], true);
        assert_eq!(busy["activity"]["running"]["tool"], "set_parameter");
        a.end(false, None, None);
        let idle = a.json();
        assert_eq!(idle["busy"], false);
        assert_eq!(idle["last_call"]["tool"], "set_parameter");
        assert_eq!(idle["last_call"]["is_error"], false);
    }

    /// T16-f: the session thread's own get_state answer is idle, though the
    /// call it runs (this get_state) is marked; the stale answer of a
    /// transport thread still names the call that keeps it busy.
    #[test]
    fn the_own_get_state_answer_is_not_busy_with_itself() {
        let a = Activity::new();
        a.begin("get_state");
        let own = a.own_json();
        assert_eq!(own["busy"], false);
        assert!(own["running"].is_null());
        a.end(false, None, None);
        a.keep_state(&json!({"activity": own}).to_string());
        assert_eq!(a.json()["busy"], false, "idle after the call");
        a.begin("set_parameter");
        let busy = a.busy_state("");
        assert_eq!(busy["activity"]["busy"], true);
        assert_eq!(busy["activity"]["running"]["tool"], "set_parameter");
    }

    /// Two clients: each gets the answer of its own call, and an error that
    /// came late is told however often one asks.
    #[test]
    fn a_late_answer_waits_for_the_client_it_is_for() {
        let a = Activity::new();
        for (client, tool, is_error) in [("a", "ok", false), ("b", "ok", true)] {
            let wait = Wait::default();
            a.works_for(client, &wait);
            a.begin(tool);
            assert!(wait.leave());
            a.end(is_error, Some(client), None);
        }
        a.works_for("a", &Wait::default());
        a.begin("get_state");
        a.end(false, Some("{}"), None);
        for _ in 0..2 {
            assert_eq!(a.work("a", true)["answer"], "a");
            let of_b = a.work("b", true);
            assert_eq!(of_b["answer"], "b");
            assert_eq!(of_b["answer_of"]["is_error"], true);
            assert_eq!(of_b["last_call"]["is_error"], true);
        }
        assert!(a.work("c", true)["answer"].is_null());
        a.goes_on("a", "get_state");
        assert_eq!(a.work("a", true)["answer"], "a", "that is no work");
        a.goes_on("a", "ok");
        assert!(a.work("a", true)["answer"].is_null());
        assert_eq!(a.work("b", true)["answer"], "b");
    }

    /// What is left out of one client's state is not kept for another.
    #[test]
    fn a_state_of_another_client_names_no_answer_to_read_on_in() {
        let a = Activity::new();
        a.works_for("a", &Wait::default());
        a.keep_state(r#"{"left_out":{"answer":"a7","places":[]}}"#);
        assert_eq!(a.busy_state("a")["left_out"]["answer"], "a7");
        assert!(a.busy_state("b")["left_out"]["answer"].is_null());
    }

    #[test]
    fn tool_calls_are_read_from_the_raw_message() {
        let m = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_state"}}"#;
        assert_eq!(tool_call(m), Some(("get_state".into(), true)));
        let other = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_state","arguments":{"document":2}}}"#;
        assert_eq!(tool_call(other), Some(("get_state".into(), false)));
        assert_eq!(
            tool_call(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
            None
        );
        let told = Activity::new().tool_result(m, "{}", false).unwrap();
        let r: Value = serde_json::from_str(&told).unwrap();
        assert_eq!(r["id"], 3);
        assert_eq!(r["result"]["isError"], false);
    }
}
