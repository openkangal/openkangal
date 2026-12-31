// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who may use the HTTP port, and how fast (docs/design/mcp.md, "Security"):
//! an optional token every request must carry, a limit of requests a second,
//! and the sessions given out to the clients that asked for one.

use crate::http::{Request, Response};
use std::collections::VecDeque;
use std::hint::black_box;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

/// The environment variable with the token; unset or empty: none is asked.
/// A variable, not an option: other programs can read a command line.
pub const TOKEN_VARIABLE: &str = kangal_core::name::variable!("MCP_TOKEN");
/// The environment variable with the requests a second; 0: no limit.
pub const RATE_VARIABLE: &str = kangal_core::name::variable!("MCP_RATE");
/// Requests a second without [`RATE_VARIABLE`]: far above what an agent
/// needs, it stops a client gone wild from taking the window from its user.
const RATE: f64 = 100.0;
/// So many seconds of [`RATE`] may come at once.
const BURST: f64 = 5.0;
/// Sessions remembered; the one used longest ago goes when there are more.
const SESSIONS: usize = 256;
/// The longest name of a client that is kept, in characters.
const LONGEST_NAME: usize = 100;
/// The header that names a session.
pub const SESSION: &str = "mcp-session-id";

/// The checks of one port.
#[derive(Debug, Default)]
pub struct Guard {
    token: Option<String>,
    /// Requests a second; none: no limit.
    rate: Option<f64>,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// Of those that may use the program.
    clients: Allowance,
    /// Of everybody else and of what needs no token: they take nothing from
    /// the clients.
    strangers: Allowance,
    /// Used last at the back.
    sessions: VecDeque<Session>,
}

/// Requests that may come now, and when that was counted.
#[derive(Debug, Default)]
struct Allowance(Option<(f64, Instant)>);

impl Allowance {
    /// One request of it, at `rate` a second.
    fn take(&mut self, rate: Option<f64>, now: Instant) -> bool {
        let Some(rate) = rate else {
            return true;
        };
        let most = (rate * BURST).max(1.0);
        let left = self.0.map_or(most, |(left, at)| {
            (left + now.saturating_duration_since(at).as_secs_f64() * rate).min(most)
        });
        let ok = left >= 1.0;
        self.0 = Some((if ok { left - 1.0 } else { left }, now));
        ok
    }
}

#[derive(Debug)]
struct Session {
    id: String,
    /// The name its client gave.
    name: Option<String>,
}

/// Is `given` the `token` (not empty)? Every byte given is looked at whatever
/// the ones before were, so that the time taken tells nothing of the token,
/// its length neither.
fn same(given: &str, token: &str) -> bool {
    let (given, token) = (given.as_bytes(), token.as_bytes());
    let mut off = given.len() ^ token.len();
    for (i, byte) in given.iter().enumerate() {
        off |= usize::from(black_box(byte ^ token[i % token.len()]));
    }
    black_box(off) == 0
}

fn too_fast() -> Response {
    let text = "Too Many Requests: slow down";
    Response::text(429, text).with("Retry-After", "1".to_owned())
}

impl Guard {
    /// No token, no limit (tests, a port of one's own making).
    pub fn open() -> Guard {
        Guard::default()
    }

    pub fn new(token: Option<String>, rate: Option<f64>) -> Guard {
        Guard {
            token: token.filter(|t| !t.is_empty()),
            rate: rate.filter(|r| r.is_finite() && *r > 0.0),
            state: Mutex::default(),
        }
    }

    /// What the environment asks for. Err: a rate that is no number.
    pub fn from_environment() -> Result<Guard, String> {
        let read = |name| std::env::var(name).ok();
        Guard::from_values(read(TOKEN_VARIABLE), read(RATE_VARIABLE))
    }

    pub fn from_values(token: Option<String>, rate: Option<String>) -> Result<Guard, String> {
        let rate = match rate.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            None => RATE,
            Some(text) => text
                .parse::<f64>()
                .ok()
                .filter(|r| r.is_finite() && *r >= 0.0)
                .ok_or_else(|| {
                    format!("{RATE_VARIABLE}: '{text}' is not a number of requests a second")
                })?,
        };
        let token = token.map(|t| t.trim().to_owned());
        Ok(Guard::new(token, Some(rate)))
    }

    pub fn asks_token(&self) -> bool {
        self.token.is_some()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The refusal of a request that needs no token (the source, a wrong
    /// path), when too many of them come.
    pub fn refuse_stranger(&self, now: Instant) -> Option<Response> {
        let ok = self.state().strangers.take(self.rate, now);
        (!ok).then(too_fast)
    }

    /// The refusal of `request` at time `now`, if it is refused.
    pub fn refuse(&self, request: &Request, now: Instant) -> Option<Response> {
        if let Some(token) = &self.token {
            let given = request.header("authorization").and_then(|v| {
                let (kind, token) = v.split_once(' ')?;
                kind.eq_ignore_ascii_case("bearer").then(|| token.trim())
            });
            if !given.is_some_and(|g| same(g, token)) {
                // Guesses are slowed down like everything else.
                if let Some(refused) = self.refuse_stranger(now) {
                    return Some(refused);
                }
                let text = "Unauthorized: send Authorization: Bearer with the token of this server";
                return Some(
                    Response::text(401, text).with("WWW-Authenticate", "Bearer".to_owned()),
                );
            }
        }
        if !self.state().clients.take(self.rate, now) {
            return Some(too_fast());
        }
        // A session this run did not give: the client starts a new one.
        let session = request.header(SESSION)?;
        (!self.uses(session))
            .then(|| Response::text(404, "Not Found: no such session; initialize again"))
    }

    /// Is `session` one of those given? It is the one used last then.
    fn uses(&self, session: &str) -> bool {
        let mut state = self.state();
        let at = state.sessions.iter().position(|s| s.id == session);
        let used = at.and_then(|i| state.sessions.remove(i));
        state.sessions.extend(used);
        at.is_some()
    }

    /// The name the client of `session` gave.
    pub fn name_of(&self, session: &str) -> Option<String> {
        let state = self.state();
        let found = state.sessions.iter().find(|s| s.id == session);
        found.and_then(|s| s.name.clone())
    }

    /// A session for a client that initialized, and gave its `name`. Its id
    /// tells clients apart and lets nobody in: that is the token's part.
    pub fn begin(&self, name: Option<&str>) -> String {
        let id = kangal_core::platform::new_uuid();
        let mut state = self.state();
        if state.sessions.len() >= SESSIONS {
            state.sessions.pop_front();
        }
        state.sessions.push_back(Session {
            id: id.clone(),
            name: name.map(|n| n.chars().take(LONGEST_NAME).collect()),
        });
        id
    }

    /// The client ended its session; false when there was none.
    pub fn end(&self, session: &str) -> bool {
        let mut state = self.state();
        let before = state.sessions.len();
        state.sessions.retain(|s| s.id != session);
        state.sessions.len() < before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn request(headers: &[(&str, &str)]) -> Request {
        Request {
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
            ..Request::default()
        }
    }

    #[test]
    fn a_token_is_asked_of_every_request() {
        let g = Guard::new(Some("s3cret".into()), None);
        let now = Instant::now();
        let status = |h: &[(&str, &str)]| g.refuse(&request(h), now).map(|r| r.status);
        assert_eq!(status(&[]), Some(401));
        assert_eq!(status(&[("authorization", "Bearer s3cres")]), Some(401));
        assert_eq!(status(&[("authorization", "s3cret")]), Some(401));
        assert_eq!(status(&[("authorization", "bearer s3cret")]), None);
        for wrong in [
            "Bearer ",
            "Bearer s3cret0",
            "Bearer s3crets3cret",
            "Bearer s",
        ] {
            assert_eq!(status(&[("authorization", wrong)]), Some(401), "{wrong}");
        }
        assert!(!Guard::new(Some(String::new()), None).asks_token());
    }

    /// Who has no token is slowed down and takes nothing from who has.
    #[test]
    fn guesses_are_counted_apart() {
        let g = Guard::new(Some("s3cret".into()), Some(2.0));
        let now = Instant::now();
        let status = |h: &str| {
            g.refuse(&request(&[("authorization", h)]), now)
                .map(|r| r.status)
        };
        let guesses: Vec<_> = (0..12).map(|_| status("Bearer x")).collect();
        assert_eq!((guesses[0], guesses[11]), (Some(401), Some(429)));
        assert_eq!(g.refuse_stranger(now).map(|r| r.status), Some(429));
        assert_eq!(status("Bearer s3cret"), None);
    }

    #[test]
    fn the_session_used_longest_ago_goes_first() {
        let g = Guard::open();
        let long = "n".repeat(1000);
        let (mine, idle) = (g.begin(Some("probe")), g.begin(Some(&long)));
        assert_eq!(g.name_of(&idle).map(|n| n.len()), Some(LONGEST_NAME));
        for _ in 0..SESSIONS {
            assert!(g.uses(&mine));
            g.begin(None);
        }
        assert!(g.uses(&mine) && !g.uses(&idle));
        assert_eq!(g.name_of(&mine).as_deref(), Some("probe"));
        assert_eq!(g.name_of("other"), None);
    }

    #[test]
    fn requests_beyond_the_rate_wait() {
        let g = Guard::new(None, Some(2.0));
        let start = Instant::now();
        let status = |s: f64| {
            g.refuse(&request(&[]), start + Duration::from_secs_f64(s))
                .map(|r| r.status)
        };
        for _ in 0..10 {
            assert_eq!(status(0.0), None);
        }
        assert_eq!(status(0.0), Some(429));
        assert_eq!(status(0.5), None, "one more after half a second");
        assert_eq!(status(0.5), Some(429));
        let g = Guard::from_values(None, Some("0".into())).unwrap();
        assert!((0..10_000).all(|_| g.refuse(&request(&[]), start).is_none()));
        assert!(Guard::from_values(None, Some("fast".into())).is_err());
    }

    #[test]
    fn a_session_is_known_until_it_ends() {
        let g = Guard::open();
        let id = g.begin(None);
        let status = |id: &str| {
            g.refuse(&request(&[(SESSION, id)]), Instant::now())
                .map(|r| r.status)
        };
        assert_eq!(status(&id), None);
        assert_eq!(status("other"), Some(404));
        assert!(g.end(&id) && !g.end(&id));
        assert_eq!(status(&id), Some(404));
    }
}
