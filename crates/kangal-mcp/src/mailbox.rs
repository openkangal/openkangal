// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hands messages from transport threads to the one thread that owns the
//! session, and the answers back.
//!
//! A `Session` lives on one thread (in the GUI, egui's UI thread). Transport
//! threads [`Mailbox::post`] each message as a [`Call`] and wait for its
//! answer; the owner takes calls from the [`Receiver`] when it is ready (the
//! GUI once per frame), handles them and sends the answer through
//! [`Call::reply`]. The answer may be sent later from anywhere (the GUI sends a
//! screenshot from egui's screenshot callback). Only so much waits at once
//! ([`MOST_WAITING`]): what comes beyond is refused at once.

use crate::activity::{self, Activity};
use crate::asked::{Asked, Entry, Teller};
use crate::late::Wait;
use kangal_core::progress::{self, Progress};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

/// How long a plain `get_state` waits for the owner before it is answered
/// from the last state, marked stale (T14-n).
#[cfg(not(target_arch = "wasm32"))]
pub const STATE_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// How many bytes of messages wait at the most, those being handled too.
/// Calls answered `still_running` stay in it: a slow one does not let the
/// clients fill the memory.
pub const MOST_WAITING: usize = 128 << 20;
/// A short message counts as this much: 256 calls wait at the most.
const LEAST: usize = MOST_WAITING / 256;

/// The room the waiting messages take, shared by all that post.
#[derive(Clone, Default)]
struct Room(Arc<AtomicUsize>);

/// What one message takes of the room, until it is dropped.
struct Space(Room, usize);

impl Room {
    /// Room for `bytes`, when there is; a single message always has it.
    fn take(&self, bytes: usize) -> Option<Space> {
        let bytes = bytes.max(LEAST);
        let fits = |now: usize| {
            let then = now.checked_add(bytes)?;
            (now == 0 || then <= MOST_WAITING).then_some(then)
        };
        let order = Ordering::SeqCst;
        // The new name, `try_update`, is not in Rust 1.85.
        #[allow(deprecated)]
        let taken = self.0.fetch_update(order, order, fits);
        taken.ok().map(|_| Space(self.clone(), bytes))
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        self.0 .0.fetch_sub(self.1, Ordering::SeqCst);
    }
}

/// One message waiting to be handled.
pub struct Call {
    pub message: String,
    /// The session of the client it is from, empty without one.
    pub client: String,
    /// The name of the client it is from; none: of the one client there is,
    /// which told the handler itself.
    pub from: Option<String>,
    /// Where the answer goes: the response, or `None` for nothing to answer.
    /// Dropping it unanswered tells the waiting transport that it failed.
    pub reply: Sender<Option<String>>,
    /// Where it stands, and whether its client stopped it.
    pub progress: Arc<Progress>,
    /// It can be cancelled until the call is dropped, also when nobody waits
    /// for its answer any more.
    _entry: Option<Entry>,
    _space: Space,
    /// Nobody needs its answer any more: it is not begun.
    left: Arc<AtomicBool>,
    /// Whether somebody waits for its answer, or it is kept for its client.
    pub wait: Wait,
    /// When it was posted.
    #[cfg(not(target_arch = "wasm32"))]
    pub posted: std::time::Instant,
}

impl Call {
    /// Handles the call with `handle` on this thread and answers it. A call
    /// its client stopped before it began is not begun; one it stops while
    /// it runs ends as the window's Cancel ends it.
    pub fn run(self, handle: impl FnOnce(&str) -> Option<String>) {
        let reply = match self.stopped() {
            Some(reply) => reply,
            None => {
                let _shown = progress::install(self.progress.clone());
                handle(&self.message)
            }
        };
        let _ = self.reply.send(reply);
    }

    /// The answer to a call that was cancelled before it began.
    pub fn stopped(&self) -> Option<Option<String>> {
        let text = "the request was cancelled before it began";
        let over = self.progress.is_stopping() || self.left.load(Ordering::SeqCst);
        over.then(|| crate::failure_response(&self.message, CANCELLED, text))
    }
}

/// The JSON-RPC code of a request its client cancelled.
const CANCELLED: i64 = -32800;

/// A request that waits for its answer.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct Waiting {
    answer: Receiver<Option<String>>,
    progress: Arc<Progress>,
    /// Tells the client how far it is, when it asked for that.
    teller: Option<Teller>,
    message: String,
    /// Marks the call as left ([`Call::stopped`]).
    left: Arc<AtomicBool>,
    wait: Wait,
}

/// How often a client is told how far its call is.
#[cfg(not(target_arch = "wasm32"))]
const TELL: std::time::Duration = std::time::Duration::from_millis(200);
/// How often a client that was told nothing is asked whether it is there.
#[cfg(not(target_arch = "wasm32"))]
const BEAT: std::time::Duration = std::time::Duration::from_secs(10);

#[cfg(not(target_arch = "wasm32"))]
impl Waiting {
    /// Waits for the answer, however long it takes; `tell` takes the progress
    /// the client asked for, or nothing now and then to see whether the
    /// client is there. False: it is not, and nobody waits any more; the call
    /// goes on, for a broken connection is no cancellation.
    pub fn answer(self, tell: &mut dyn FnMut(Option<&str>) -> bool) -> Option<String> {
        self.answer_every(BEAT, tell)
    }

    fn answer_every(
        mut self,
        beat: std::time::Duration,
        tell: &mut dyn FnMut(Option<&str>) -> bool,
    ) -> Option<String> {
        let mut told = std::time::Instant::now();
        loop {
            let wait = match self.teller {
                Some(_) => self.answer.recv_timeout(TELL),
                None => (self.answer.recv()).map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            match wait {
                Ok(reply) => return reply,
                Err(mpsc::RecvTimeoutError::Disconnected) => return gone(&self.message),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let note = self.teller.as_mut().map(|t| t.tell(self.progress.status()));
                    let note = note.flatten();
                    if note.is_none() && told.elapsed() < beat {
                        continue;
                    }
                    told = std::time::Instant::now();
                    if !tell(note.as_deref()) {
                        self.wait.leave();
                        return None;
                    }
                }
            }
        }
    }
}

/// The answer to `message` when the owner of the session is gone.
#[cfg(not(target_arch = "wasm32"))]
fn gone(message: &str) -> Option<String> {
    crate::failure_response(
        message,
        crate::code::INTERNAL_ERROR,
        "the application could not answer this request",
    )
}

/// The sending side: cheap to clone, usable from any thread.
#[derive(Clone)]
pub struct Mailbox {
    calls: Sender<Call>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    /// What the owner is doing; its handler marks its calls there
    /// ([`Handler::activity`](crate::Handler::activity)).
    activity: Activity,
    /// The requests that wait, for their clients to stop.
    asked: Asked,
    room: Room,
}

/// A mailbox and the receiver its calls arrive at.
pub fn mailbox() -> (Mailbox, Receiver<Call>) {
    let (calls, inbox) = mpsc::channel();
    (
        Mailbox {
            calls,
            wake: None,
            activity: Activity::new(),
            asked: Asked::default(),
            room: Room::default(),
        },
        inbox,
    )
}

impl Mailbox {
    /// Calls `wake` after posting every call (the GUI asks for a repaint, so an
    /// idle window handles the call at once).
    pub fn with_wake(mut self, wake: impl Fn() + Send + Sync + 'static) -> Self {
        self.wake = Some(Arc::new(wake));
        self
    }

    /// The record the owner's handler keeps of its calls: give it to the
    /// handler (`handler.activity = Some(mailbox.activity())`).
    pub fn activity(&self) -> Activity {
        self.activity.clone()
    }

    /// Queues `message`; its answer arrives at the returned receiver. If the
    /// owner is gone, the receiver reports disconnection at once.
    pub fn post(&self, message: &str) -> Receiver<Option<String>> {
        let marks = (Arc::default(), Wait::default());
        self.post_call(message, ("", None), Arc::default(), None, marks)
    }

    /// Queues `message` of `client` (its session, empty without one), which
    /// may cancel it and is told how far it is. A cancellation takes effect
    /// here, at once: the owner may be busy with the very call.
    pub fn start(&self, client: &str, message: &str) -> Waiting {
        self.start_from(client, None, message)
    }

    /// [`Mailbox::start`] of a client that said its name is `from`.
    fn start_from(&self, client: &str, from: Option<&str>, message: &str) -> Waiting {
        let direct = crate::tools::direct(message);
        let message = &*direct;
        let read: Value = serde_json::from_str(message).unwrap_or_default();
        let progress: Arc<Progress> = Arc::default();
        if read["method"] == "notifications/cancelled" {
            self.asked.cancel(client, &read);
        }
        let (left, wait): (Arc<AtomicBool>, Wait) = Default::default();
        let answer = match self.at_once(client, message, &read) {
            Some(told) => {
                let (reply, answer) = mpsc::channel();
                let _ = reply.send(told);
                answer
            }
            None => {
                if let Some((tool, _)) = activity::tool_call(message) {
                    self.activity.goes_on(client, &tool);
                }
                let entry = self.asked.begin(client, &read, &progress);
                let marks = (left.clone(), wait.clone());
                let of = (client, from);
                self.post_call(message, of, progress.clone(), Some(entry), marks)
            }
        };
        Waiting {
            answer,
            progress,
            teller: Teller::of(&read),
            message: message.to_owned(),
            left,
            wait,
        }
    }

    /// What is answered here, whether the owner is busy or not: messages that
    /// ask for nothing, and the stop; and what needs nothing of the session
    /// while the owner is at a call.
    fn at_once(&self, client: &str, message: &str, read: &Value) -> Option<Option<String>> {
        if crate::greeting::asks_nothing(read) {
            return Some(None);
        }
        let tool = activity::tool_call(message);
        let named = |name: &str| tool.as_ref().is_some_and(|t| t.0 == name);
        if named(crate::tools::STOP_CALLS) {
            return Some(self.stop_calls(client, message, read));
        }
        self.activity.running()?;
        if named(crate::tools::RUNNING_WORK) {
            let work = self.activity.work(client, false);
            return Some(self.told(message, &work));
        }
        if tool.is_some_and(|(name, active)| name == "get_state" && active) {
            return Some(self.told(message, &self.activity.busy_state(client)));
        }
        let tools = || self.activity.tools_of(client);
        crate::greeting::while_busy(read, tools).map(Some)
    }

    fn told(&self, message: &str, answer: &Value) -> Option<String> {
        self.activity
            .tool_result(message, &answer.to_string(), false)
    }

    fn post_call(
        &self,
        message: &str,
        (client, from): (&str, Option<&str>),
        progress: Arc<Progress>,
        entry: Option<Entry>,
        (left, wait): (Arc<AtomicBool>, Wait),
    ) -> Receiver<Option<String>> {
        let (reply, answer) = mpsc::channel();
        let Some(space) = self.room.take(message.len()) else {
            let text = "too many requests wait for the application: ask again when some are done";
            let busy = crate::failure_response(message, crate::code::INTERNAL_ERROR, text);
            let _ = reply.send(busy);
            return answer;
        };
        let _ = self.calls.send(Call {
            message: message.to_owned(),
            client: client.to_owned(),
            from: from.map(str::to_owned),
            reply,
            progress,
            _entry: entry,
            _space: space,
            left,
            wait,
            #[cfg(not(target_arch = "wasm32"))]
            posted: std::time::Instant::now(),
        });
        if let Some(wake) = &self.wake {
            wake();
        }
        answer
    }

    /// Posts `message` and waits up to `timeout` for its answer. When there is
    /// none (the owner is gone, busy for too long, or dropped the call), a
    /// JSON-RPC error with the message's id says so; but a tool call that
    /// runs past `timeout` is answered `still_running` (it goes on), and a
    /// plain `get_state` is answered at once while the owner runs a call,
    /// or after [`STATE_WAIT`], from the last state marked stale (T14-c,
    /// T14-n).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn call(&self, message: &str, timeout: std::time::Duration) -> Option<String> {
        self.call_as("", None, message, timeout)
    }

    /// The answer to what an HTTP client asks: as [`Mailbox::call`], but one
    /// that is told how far its call is waits as long as it takes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ask(&self, ask: crate::http::Ask<'_>, timeout: std::time::Duration) -> Option<String> {
        let (client, from) = (ask.client, Some(ask.name));
        match ask.tell {
            Some(tell) => self.start_from(client, from, ask.message).answer(tell),
            None => self.call_as(client, from, ask.message, timeout),
        }
    }

    /// The answer to the tool that stops the calls of `client`, or of all
    /// when it says so, given here: the owner is busy with the very call.
    fn stop_calls(&self, client: &str, message: &str, read: &Value) -> Option<String> {
        if let Err(why) = crate::tools::wrong_arguments(crate::tools::STOP_CALLS, read) {
            return self.activity.tool_result(message, &why, true);
        }
        let running = self.activity.json()["running"].clone();
        let whose = (!crate::tools::means_all(message)).then_some(client);
        let stopped = self.asked.cancel_all(whose);
        let told = crate::tools::stopping(stopped, running, self.activity.running_stops());
        self.told(message, &told)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn call_as(
        &self,
        client: &str,
        from: Option<&str>,
        message: &str,
        timeout: std::time::Duration,
    ) -> Option<String> {
        let direct = crate::tools::direct(message);
        let message = &*direct;
        let tool = activity::tool_call(message);
        let plain_state = tool
            .as_ref()
            .is_some_and(|(name, active)| name == "get_state" && *active);
        let asks_work = tool
            .as_ref()
            .is_some_and(|t| t.0 == crate::tools::RUNNING_WORK);
        // What it is told when the owner is at the person's own work, which is
        // no call: from here, after a short while.
        let from_here = || {
            if plain_state {
                return self.told(message, &self.activity.busy_state(client));
            }
            if asks_work {
                let mut work = self.activity.work(client, false);
                work["busy"] = true.into();
                if work["running"].is_null() && work["doing"].is_null() {
                    work["note"] = "no call runs: the application itself is at work, for the \
                                    person or on its window; ask again"
                        .into();
                }
                return self.told(message, &work);
            }
            let read = serde_json::from_str(message).ok()?;
            crate::greeting::while_busy(&read, || self.activity.tools_of(client))
        };
        let short = match &tool {
            Some(_) => plain_state || asks_work,
            None => from_here().is_some(),
        };
        let wait = if short {
            timeout.min(STATE_WAIT)
        } else {
            timeout
        };
        let waiting = self.start_from(client, from, message);
        match waiting.answer.recv_timeout(wait) {
            Ok(reply) => reply,
            Err(mpsc::RecvTimeoutError::Timeout) if short => {
                // Who polls does not fill the queue with questions of old.
                waiting.left.store(true, Ordering::SeqCst);
                from_here()
            }
            Err(mpsc::RecvTimeoutError::Timeout) if tool.is_some() => {
                let (name, _) = tool.expect("a tool call");
                if !waiting.wait.leave() {
                    // It ended at this very moment.
                    if let Ok(reply) = waiting.answer.recv_timeout(STATE_WAIT) {
                        return reply;
                    }
                }
                let note = match name == crate::SCREENSHOT_TOOL {
                    true => {
                        "the window painted no picture in time: ask for it again when \
                             running_work says that busy is false"
                    }
                    false => {
                        "the call takes longer than the answer time and goes on in the \
                              application. Poll running_work: busy turns false and last_call \
                              names this tool when it ends, and 'answer' is what it answered, \
                              until you call another tool. stop_calls stops it."
                    }
                };
                let text = serde_json::json!({
                    "still_running": true,
                    "tool": name,
                    "waited_seconds": wait.as_secs(),
                    "note": note,
                });
                self.told(message, &text)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => crate::failure_response(
                message,
                crate::code::INTERNAL_ERROR,
                "the application did not answer in time (it may be busy or showing a modal dialog)",
            ),
            Err(mpsc::RecvTimeoutError::Disconnected) => gone(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn calls_are_answered_by_the_owner_and_failures_keep_the_id() {
        let (mailbox, inbox) = mailbox();
        let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = woken.clone();
        let mailbox = mailbox.with_wake(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let owner = std::thread::spawn(move || {
            // Answer the first, drop the second unanswered.
            let first = inbox.recv().unwrap();
            first
                .reply
                .send(Some(format!("answer to {}", first.message)))
                .unwrap();
            drop(inbox.recv().unwrap());
        });
        let t = Duration::from_secs(10);
        assert_eq!(mailbox.call("one", t).as_deref(), Some("answer to one"));
        let failed = mailbox
            .call(r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#, t)
            .unwrap();
        let failed: Value = serde_json::from_str(&failed).unwrap();
        assert_eq!(failed["id"], 7);
        assert_eq!(failed["error"]["code"], crate::code::INTERNAL_ERROR);
        owner.join().unwrap();
        // The owner is gone: answered at once, and a notification gets nothing.
        assert!(mailbox.call(r#"{"jsonrpc":"2.0","id":8}"#, t).is_some());
        assert_eq!(mailbox.call(r#"{"jsonrpc":"2.0","method":"x"}"#, t), None);
        assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    /// A client stops a call that runs and one that waits; the owner sees
    /// it in the progress of the call, and the second is never begun.
    #[test]
    fn a_running_and_a_waiting_call_are_cancelled() {
        let (mailbox, inbox) = mailbox();
        let ask = |id| {
            format!(
                r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"x"}}}}"#
            )
        };
        let stop = |id| {
            format!(
                r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":{id}}}}}"#
            )
        };
        let first = mailbox.start("a", &ask(1));
        let second = mailbox.start("a", &ask(2));
        let call = inbox.recv().unwrap();
        call.run(|_| {
            mailbox.start("b", &stop(1));
            assert!(!progress::cancelled(), "another client's");
            mailbox.start("a", &stop(1));
            mailbox.start("a", &stop(2));
            assert!(progress::cancelled());
            Some("stopped".into())
        });
        assert_eq!(first.answer(&mut |_| true).as_deref(), Some("stopped"));
        inbox.recv().unwrap().run(|_| panic!("it is not begun"));
        let reply: Value = serde_json::from_str(&second.answer(&mut |_| true).unwrap()).unwrap();
        assert_eq!(
            (&reply["id"], &reply["error"]["code"]),
            (&Value::from(2), &Value::from(CANCELLED))
        );
    }

    /// The tool does it for who cannot send the notification, and is answered
    /// though the owner is busy.
    #[test]
    fn a_tool_stops_the_calls_of_its_client() {
        let (mailbox, inbox) = mailbox();
        let ask = |id: i32, tool: &str| {
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": {"name": tool, "arguments": {}}})
            .to_string()
        };
        let slow = mailbox.start("", &ask(1, "render_shaded"));
        let behind = mailbox.start("", &ask(2, "list_subs"));
        let told = std::cell::Cell::new(0);
        inbox.recv().unwrap().run(|_| {
            let t = Duration::from_secs(10);
            let answer = mailbox.call(&ask(3, "stop_calls"), t).unwrap();
            let answer: Value = serde_json::from_str(&answer).unwrap();
            let text = answer["result"]["content"][0]["text"].as_str().unwrap();
            let text: Value = serde_json::from_str(text).unwrap();
            told.set(text["stopping"].as_u64().unwrap());
            assert!(progress::cancelled());
            Some("stopped".into())
        });
        assert_eq!(told.get(), 2);
        assert_eq!(slow.answer(&mut |_| true).as_deref(), Some("stopped"));
        inbox.recv().unwrap().run(|_| panic!("it is not begun"));
        assert!(behind.answer(&mut |_| true).unwrap().contains("cancelled"));
    }

    /// Who connects again while its call runs is told that this call goes on,
    /// and can stop it all the same.
    #[test]
    fn who_connected_again_stops_the_call_from_before() {
        use serde_json::json;
        let (mailbox, inbox) = mailbox();
        let ask = |method: &str, params: Value| {
            json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string()
        };
        let tool =
            |name: &str, given: Value| ask("tools/call", json!({"name": name, "arguments": given}));
        let activity = mailbox.activity();
        let slow = mailbox.start("before", &tool("ok", json!({})));
        inbox.recv().unwrap().run(|_| {
            activity.begin("ok");
            let t = Duration::from_secs(10);
            let greeted = mailbox.call(&ask("initialize", json!({})), t).unwrap();
            assert!(greeted.contains("serverInfo"), "at once: {greeted}");
            let stop = |given: Value| {
                let told = mailbox.call_as("after", None, &tool("stop_calls", given), t);
                let told: Value = serde_json::from_str(&told.unwrap()).unwrap();
                let text = told["result"]["content"][0]["text"].as_str().unwrap();
                serde_json::from_str::<Value>(text).unwrap()
            };
            let told = stop(json!({}));
            assert_eq!(
                (&told["stopping"], &told["running_stops"]),
                (&json!(0), &json!(false))
            );
            assert!(told["note"].as_str().unwrap().contains("all"));
            assert!(!progress::cancelled());
            let told = stop(json!({"all": true}));
            assert_eq!(
                (&told["stopping"], &told["running_stops"]),
                (&json!(1), &json!(true))
            );
            assert!(told["note"].is_null() && progress::cancelled());
            activity.end(true, None, None);
            Some("stopped".into())
        });
        assert_eq!(slow.answer(&mut |_| true).as_deref(), Some("stopped"));
    }

    /// While the owner is at a call, what asks for nothing and what needs
    /// nothing of the session is answered at once, by either way over a port.
    #[test]
    fn a_client_greets_and_lists_the_tools_while_the_owner_is_busy() {
        let (mailbox, inbox) = mailbox();
        let activity = mailbox.activity();
        let t = Duration::from_secs(60);
        let begun = std::time::Instant::now();
        let slow = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ok"}}"#;
        let slow = mailbox.start("a", slow);
        activity.begin("ok");
        for told in [
            "notifications/initialized",
            "notifications/roots/list_changed",
        ] {
            let told = format!(r#"{{"jsonrpc":"2.0","method":"{told}"}}"#);
            assert_eq!(mailbox.call(&told, t), None);
            assert_eq!(mailbox.start("b", &told).answer(&mut |_| true), None);
        }
        let answers = r#"{"jsonrpc":"2.0","id":9,"result":{}}"#;
        assert_eq!(mailbox.call(answers, t), None);
        for (method, holds) in [
            ("ping", "result"),
            ("initialize", "serverInfo"),
            ("tools/list", "running_work"),
            ("prompts/list", "prompts"),
            ("resources/templates/list", "resourceTemplates"),
        ] {
            let ask = format!(r#"{{"jsonrpc":"2.0","id":2,"method":"{method}","params":{{}}}}"#);
            let told = mailbox.call(&ask, t).unwrap();
            assert!(told.contains(holds), "{method}: {told}");
        }
        // One that is told how far it is, too.
        let state = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":
            {"name":"get_state","_meta":{"progressToken":1}}}"#;
        let state = mailbox.start("b", state).answer(&mut |_| true).unwrap();
        assert!(state.contains("stale"));
        // A notification stops its call and is over as well.
        let stop =
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#;
        mailbox.call_as("a", None, stop, t);
        assert!(begun.elapsed() < Duration::from_secs(20), "none waited");
        let call = inbox.recv().unwrap();
        assert!(call.stopped().is_some());
        drop(call);
        assert!(inbox.try_recv().is_err(), "nothing else came to the owner");
        drop(slow);
    }

    /// Two calls of the same name: only the one whose client stopped waiting
    /// has a late answer, and a wrong argument of the stop is said.
    #[test]
    fn a_late_answer_is_that_of_the_call_nobody_waits_for() {
        let (mailbox, inbox) = mailbox();
        let activity = mailbox.activity();
        let ask = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ok"}}"#;
        let short = Duration::from_millis(50);
        // It leaves while the call still stands in the queue.
        let still = mailbox.call_as("a", None, ask, short).unwrap();
        assert!(still.contains("still_running"));
        let other = mailbox.start("b", ask);
        for text in ["of a", "of b"] {
            let call = inbox.recv().unwrap();
            activity.works_for(&call.client, &call.wait);
            activity.begin("ok");
            activity.end(false, Some(text), None);
            let _ = call.reply.send(Some(text.into()));
        }
        assert_eq!(other.answer(&mut |_| true).as_deref(), Some("of b"));
        assert_eq!(activity.work("a", true)["answer"], "of a");
        assert!(activity.work("b", true)["answer"].is_null());

        let wrong = r#"{"jsonrpc":"2.0","id":4,"method":"tools/call",
            "params":{"name":"stop_calls","arguments":{"every":true}}}"#;
        let told = mailbox.call(wrong, Duration::from_secs(5)).unwrap();
        assert!(told.contains("unknown argument"), "{told}");
    }

    /// A client that asked for progress and went away gives its thread back
    /// though the call goes on, silent as it is.
    #[test]
    fn nobody_waits_for_a_client_that_is_gone() {
        let (mailbox, inbox) = mailbox();
        let ask = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"x","_meta":{"progressToken":"t"}}}"#;
        let mut beats = 0;
        let waiting = mailbox.start("a", ask);
        let answer = waiting.answer_every(Duration::from_millis(300), &mut |note| {
            assert_eq!(note, None, "nothing went on");
            beats += 1;
            beats < 2
        });
        assert_eq!((answer, beats), (None, 2));
        let call = inbox.recv().unwrap();
        assert!(call.stopped().is_none(), "it goes on");
    }

    #[test]
    fn only_so_much_waits_and_there_is_room_again_when_it_is_done() {
        let (mailbox, inbox) = mailbox();
        let ping = r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#;
        let waiting: Vec<_> = (0..256).map(|_| mailbox.post(ping)).collect();
        assert!(waiting.iter().all(|w| w.try_recv().is_err()));
        let refused: Value = serde_json::from_str(
            &(mailbox.post(ping).try_recv())
                .expect("told at once")
                .expect("an answer"),
        )
        .unwrap();
        assert_eq!(refused["id"], 3);
        assert!(refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("too many"));
        drop(inbox.recv().unwrap());
        assert!(mailbox.post(ping).try_recv().is_err(), "it waits");
        // By bytes: large documents fill the room sooner.
        let room = Room::default();
        let large = room.take(100 << 20).expect("room");
        assert!(room.take(32 << 20).is_none());
        drop(large);
        assert!(room.take(MOST_WAITING * 2).is_some(), "one always has room");
    }

    /// T14-c, T14-n: while the owner runs a long tool call, a plain
    /// get_state is answered at once from the last state, marked busy and
    /// stale; the long call itself is answered "still running" at the answer
    /// time, and goes on.
    #[test]
    fn a_long_call_answers_still_running_and_get_state_answers_busy_meanwhile() {
        let (mailbox, inbox) = mailbox();
        let activity = mailbox.activity();
        activity.keep_state(r#"{"tree":["Pad.1"]}"#);
        let (started, wait_started) = mpsc::channel();
        let owner = std::thread::spawn(move || {
            let long = inbox.recv().unwrap();
            activity.works_for(&long.client, &long.wait);
            activity.begin("set_parameter");
            started.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(600));
            activity.end(false, Some(r#"{"changed":["Pad.1"]}"#), None);
            let _ = long.reply.send(Some("too late".into()));
            // Free again: get_state reaches the owner.
            let state = inbox.recv().unwrap();
            let _ = state.reply.send(Some("fresh state".into()));
        });
        let long = mailbox.clone();
        let caller = std::thread::spawn(move || {
            long.call(
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"set_parameter","arguments":{}}}"#,
                Duration::from_millis(200),
            )
        });
        wait_started.recv().unwrap();
        let get_state =
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_state"}}"#;
        let busy: Value =
            serde_json::from_str(&mailbox.call(get_state, Duration::from_secs(10)).unwrap())
                .unwrap();
        assert_eq!(busy["id"], 2);
        assert_eq!(busy["result"]["isError"], false);
        let state: Value =
            serde_json::from_str(busy["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(state["tree"], serde_json::json!(["Pad.1"]));
        assert_eq!(state["stale"], true);
        assert_eq!(state["activity"]["busy"], true);
        assert_eq!(state["activity"]["running"]["tool"], "set_parameter");
        let still: Value = serde_json::from_str(&caller.join().unwrap().unwrap()).unwrap();
        assert_eq!(still["id"], 1);
        assert_eq!(still["result"]["isError"], false);
        let text: Value =
            serde_json::from_str(still["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text["still_running"], true);
        assert_eq!(text["tool"], "set_parameter");
        // The short answer, while it runs.
        let work = |id: i32| {
            let m = format!(
                r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"running_work"}}}}"#
            );
            let r = mailbox.call(&m, Duration::from_secs(10)).unwrap();
            let r: Value = serde_json::from_str(&r).unwrap();
            serde_json::from_str::<Value>(r["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap()
        };
        let running = work(3);
        assert_eq!(running["busy"], true);
        assert_eq!(running["running"]["tool"], "set_parameter");
        assert!(running["tree"].is_null() && running["answer"].is_null());
        // After the call: get_state is the owner's own answer again.
        while mailbox.activity().running().is_some() {
            std::thread::sleep(Duration::from_millis(20));
        }
        // What came too late is not lost.
        let done = mailbox.activity().work("", true);
        assert_eq!(done["busy"], false);
        assert_eq!(done["answer"]["changed"], serde_json::json!(["Pad.1"]));
        assert_eq!(
            mailbox.call(get_state, Duration::from_secs(10)).as_deref(),
            Some("fresh state")
        );
        owner.join().unwrap();
    }

    /// T16-f: the owner's own get_state answer, given through a handler that
    /// marks its calls, is not busy (the call it runs is that get_state), so
    /// an agent polling until `activity.busy` is false stops; the previous
    /// call shows as the last one.
    #[test]
    fn the_owners_get_state_answer_is_idle() {
        let (mailbox, _inbox) = mailbox();
        let mut handler = crate::Handler {
            activity: Some(mailbox.activity()),
            ..Default::default()
        };
        let mut ws = kangal_core::workspace::Workspace::new();
        let call = |h: &mut crate::Handler,
                    ws: &mut kangal_core::workspace::Workspace,
                    id,
                    name| {
            let m = format!(
                r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{name}"}}}}"#
            );
            let r: Value = serde_json::from_str(&h.handle(ws, &m).unwrap()).unwrap();
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        call(&mut handler, &mut ws, 1, "list_parameters");
        let state: Value =
            serde_json::from_str(&call(&mut handler, &mut ws, 2, "get_state")).unwrap();
        assert_eq!(state["activity"]["busy"], false, "{}", state["activity"]);
        assert!(state["activity"]["running"].is_null());
        assert_eq!(state["activity"]["last_call"]["tool"], "list_parameters");
        assert!(mailbox.activity().running().is_none());
    }
}
