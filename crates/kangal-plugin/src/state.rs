// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which plugins the user turned on, and what each was allowed then. A
//! plugin is off until its user says otherwise; one that wants more than it
//! was allowed is off again.

use crate::loaded::all;
use crate::manifest::Manifest;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// What each plugin that is on was allowed, by its id.
#[derive(Default)]
struct State {
    on: BTreeMap<String, Vec<String>>,
    changed: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    on: BTreeMap::new(),
    changed: false,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn read(stored: Option<&str>) {
    let on = stored.and_then(|t| serde_json::from_str(t).ok());
    state().on = on.unwrap_or_default();
}

/// The text to store, once after a change.
pub fn take_change() -> Option<String> {
    let mut s = state();
    if !std::mem::take(&mut s.changed) {
        return None;
    }
    serde_json::to_string(&s.on).ok()
}

fn wants(m: &Manifest) -> impl Iterator<Item = &'static str> + '_ {
    m.may.iter().map(|m| m.key())
}

fn find(id: &str) -> Option<&'static Manifest> {
    let usable = all().iter().filter(|p| p.problem.is_none());
    usable
        .filter_map(|p| p.manifest.as_ref())
        .find(|m| m.id == id)
}

/// Is plugin `id` on, with no more wishes than it was allowed?
pub fn is_on(id: &str) -> bool {
    let s = state();
    let allowed = find(id).zip(s.on.get(id));
    allowed.is_some_and(|(m, allowed)| wants(m).all(|w| allowed.iter().any(|a| a == w)))
}

/// Was it on, and wants more now than it was allowed?
pub fn wants_again(id: &str) -> bool {
    let known = state().on.contains_key(id);
    known && !is_on(id)
}

/// Turns plugin `id` on, with what it says it does, or off.
pub fn set_on(id: &str, on: bool) {
    let allowed = find(id).filter(|_| on);
    let mut s = state();
    match allowed {
        Some(m) => {
            let wants = wants(m).map(str::to_owned).collect();
            s.on.insert(id.to_owned(), wants);
        }
        None => {
            s.on.remove(id);
        }
    }
    s.changed = true;
}
