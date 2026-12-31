// SPDX-License-Identifier: AGPL-3.0-or-later
//! The requests that wait for their answer (docs/design/mcp.md §8): a client
//! can stop one (`notifications/cancelled`), also while the thread that owns
//! the session is busy with it, and is told how far it is when it asked to be
//! (`progressToken`). Both go through the [`Progress`] the window's own long
//! operations have.

use kangal_core::i18n::Lang;
use kangal_core::progress::{Progress, Status};
use kangal_core::progress_words;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, MutexGuard};

/// A client and the id of its request, as text (1 and "1" differ).
type Key = (String, String);

struct One {
    key: Key,
    progress: Arc<Progress>,
    /// It calls a tool; the others (`initialize`, a list) are over at once.
    calls: bool,
}

/// The requests that wait, shared by the transports' threads. A list: a
/// client may use an id twice, and those without a session are told apart by
/// nothing.
#[derive(Clone, Default)]
pub struct Asked(Arc<Mutex<Vec<One>>>);

impl Asked {
    fn all(&self) -> MutexGuard<'_, Vec<One>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `message` of `client` begins to wait, when it is a request.
    pub fn begin(&self, client: &str, message: &Value, progress: &Arc<Progress>) -> Entry {
        let id = message.get("id").filter(|i| i.is_string() || i.is_number());
        let key = id.map(|id| (client.to_owned(), id.to_string()));
        let waits = key.is_some();
        self.all().extend(key.map(|key| One {
            key,
            progress: progress.clone(),
            calls: message["method"] == "tools/call",
        }));
        Entry {
            asked: self.clone(),
            progress: waits.then(|| progress.clone()),
        }
    }

    /// Stops the request `message` (a `notifications/cancelled`) of
    /// `client` names; one that is answered already is no error. Of several
    /// with this id none is stopped: nobody can tell which is meant.
    pub fn cancel(&self, client: &str, message: &Value) -> bool {
        let id = &message["params"]["requestId"];
        let key = (client.to_owned(), id.to_string());
        let all = self.all();
        let mut found = all.iter().filter(|o| o.key == key);
        let (Some(one), None) = (found.next(), found.next()) else {
            return false;
        };
        one.progress.cancel();
        true
    }

    /// Stops every tool call of `client`, or of every client without one,
    /// that runs or waits; how many.
    pub fn cancel_all(&self, client: Option<&str>) -> usize {
        let all = self.all();
        let meant = |o: &&One| o.calls && client.is_none_or(|c| o.key.0 == c);
        all.iter()
            .filter(meant)
            .map(|o| o.progress.cancel())
            .count()
    }
}

/// A waiting request; it is forgotten when this is dropped.
pub struct Entry {
    asked: Asked,
    /// Its own, whatever id it has; none: no request, nothing waits.
    progress: Option<Arc<Progress>>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        if let Some(own) = &self.progress {
            self.asked.all().retain(|o| !Arc::ptr_eq(&o.progress, own));
        }
    }
}

/// Makes the notifications of one request from what its progress says.
pub struct Teller {
    token: Value,
    told: Status,
    /// What was told last: progress only grows.
    last: f64,
}

impl Teller {
    /// `None`: the client did not ask.
    pub fn of(message: &Value) -> Option<Teller> {
        let token = &message["params"]["_meta"]["progressToken"];
        (token.is_string() || token.is_number()).then(|| Teller {
            token: token.clone(),
            told: Status::default(),
            last: 0.0,
        })
    }

    /// The notification for `now`; `None` while nothing went on.
    pub fn tell(&mut self, now: Status) -> Option<String> {
        let place = |s: &Status| (s.index, s.part.map(|p| p.at));
        if place(&now) == place(&self.told) && now.document == self.told.document {
            return None;
        }
        self.told = now;
        let s = &self.told;
        if s.index == 0 {
            return None;
        }
        let inside = progress_words::inside(Lang::En, s.part);
        let what = match (s.document.is_empty(), s.feature.is_empty()) {
            (_, true) => s.document.clone(),
            (true, false) => format!("{}{inside}", s.feature),
            (false, false) => format!("{}: {}{inside}", s.document, s.feature),
        };
        // In percent with a total while the whole is known, else a count
        // without one.
        let done = s.done().map(|d| f64::from(d) / 10.0);
        self.last = match done {
            Some(d) if d > self.last => d,
            Some(_) => self.last + 0.001,
            None => self.last + 1.0,
        };
        let mut note = json!({
            "jsonrpc": "2.0",
            "method": "notifications/progress",
            "params": {
                "progressToken": self.token,
                "progress": self.last,
                "message": what,
            },
        });
        if done.is_some() {
            note["params"]["total"] = json!(100);
        }
        Some(note.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_stops_its_own_request_only() {
        let asked = Asked::default();
        let (mine, other) = (Arc::new(Progress::new()), Arc::new(Progress::new()));
        let m = json!({"id": 1, "method": "tools/call"});
        let entry = asked.begin("a", &m, &mine);
        let _other = asked.begin("b", &m, &other);
        let stop = json!({"method": "notifications/cancelled", "params": {"requestId": 1}});
        assert!(asked.cancel("a", &stop));
        assert!(mine.cancelled() && !other.cancelled());
        drop(entry);
        assert!(!asked.cancel("a", &stop), "answered: nothing to stop");
        let text = json!({"params": {"requestId": "1"}});
        assert!(!asked.cancel("b", &text), "another id");
    }

    #[test]
    fn a_client_stops_all_of_its_own() {
        let asked = Asked::default();
        let own: Vec<_> = (0..2).map(|_| Arc::new(Progress::new())).collect();
        let other = Arc::new(Progress::new());
        let m = |id: usize| json!({"id": id, "method": "tools/call"});
        let _own = [0, 1].map(|k| asked.begin("a", &m(k), &own[k]));
        let _other = asked.begin("b", &m(0), &other);
        let begins = Arc::new(Progress::new());
        let _begins = asked.begin("a", &json!({"id": 9, "method": "initialize"}), &begins);
        assert_eq!(asked.cancel_all(Some("a")), 2);
        assert!(own.iter().all(|p| p.cancelled()) && !other.cancelled());
        assert_eq!(asked.cancel_all(None), 3);
        assert!(other.cancelled() && !begins.cancelled());
    }

    /// The first of two requests with one id ends: the second can still be
    /// stopped, and before that neither, for it is not said which.
    #[test]
    fn two_requests_with_one_id_do_not_take_each_other_out() {
        let asked = Asked::default();
        let (one, two) = (Arc::new(Progress::new()), Arc::new(Progress::new()));
        let m = json!({"id": 1, "method": "tools/call"});
        let stop = json!({"method": "notifications/cancelled", "params": {"requestId": 1}});
        let first = asked.begin("a", &m, &one);
        let _second = asked.begin("a", &m, &two);
        assert!(!asked.cancel("a", &stop));
        assert!(!one.cancelled() && !two.cancelled());
        drop(first);
        assert!(asked.cancel("a", &stop));
        assert!(two.cancelled() && !one.cancelled());
    }

    #[test]
    fn progress_grows_over_several_updates() {
        let m = json!({"id": 1, "params": {"_meta": {"progressToken": "t"}}});
        let mut teller = Teller::of(&m).unwrap();
        assert!(Teller::of(&json!({"id": 1})).is_none());
        assert!(teller.tell(Status::default()).is_none());
        let p = Progress::new();
        let mut seen = Vec::new();
        let mut tell = |line, done, total| {
            p.step(line, "Pad.1", done, total);
            if let Some(text) = teller.tell(p.status()) {
                let v: Value = serde_json::from_str(&text).unwrap();
                assert_eq!(v["params"]["progressToken"], "t");
                let at = v["params"]["progress"].as_f64().unwrap();
                seen.push((at, v["params"]["total"].as_u64()));
            }
        };
        tell("progress_clash", 0, 4);
        tell("progress_clash", 0, 4);
        tell("progress_clash", 2, 4);
        // Another work after it: the whole was not known.
        tell("progress_compare", 0, 2);
        tell("progress_compare", 1, 2);
        let all = Some(100);
        let wanted = [(0.001, all), (50.0, all), (51.0, None), (52.0, None)];
        assert_eq!(seen, wanted);
    }
}
