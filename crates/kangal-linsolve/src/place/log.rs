// SPDX-License-Identifier: AGPL-3.0-or-later
//! What was solved where and how long it took, for the result to tell. Each
//! thread has its own list: a study takes that of the thread it runs on.

use super::Declined;
use std::cell::RefCell;

/// One solution of a large system by iteration.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    pub unknowns: usize,
    /// The name of the card; `None`: the processor.
    pub card: Option<String>,
    /// 0: not counted.
    pub rounds: usize,
    /// With its share of the preparation; 0 where there is no clock.
    pub seconds: f64,
    /// Why the card did not do it, where it was to.
    pub declined: Option<Declined>,
}

thread_local! {
    static LIST: RefCell<Vec<Solved>> = const { RefCell::new(Vec::new()) };
}

pub fn add(solved: impl IntoIterator<Item = Solved>) {
    LIST.with_borrow_mut(|l| l.extend(solved));
}

/// Everything since the last call, on this thread.
pub fn take() -> Vec<Solved> {
    LIST.take()
}

/// The list in one sentence for each place; empty when nothing was iterated.
pub fn told(list: &[Solved]) -> Vec<String> {
    let mut out = Vec::new();
    let mut cards: Vec<&Option<String>> = Vec::new();
    for s in list {
        if !cards.contains(&&s.card) {
            cards.push(&s.card);
        }
    }
    for card in cards {
        let own: Vec<&Solved> = list.iter().filter(|s| s.card == *card).collect();
        let most = own.iter().map(|s| s.unknowns).max().unwrap_or(0);
        let rounds = own.iter().map(|s| s.rounds).max().unwrap_or(0);
        let seconds: f64 = own.iter().map(|s| s.seconds).sum();
        let place = match card {
            Some(name) => format!("on the graphics card ({name})"),
            None => "on the processor".to_owned(),
        };
        let times = match own.len() {
            1 => "solved".to_owned(),
            n => format!("solved {n} times"),
        };
        let mut line = format!("{most} equations {times} by iteration {place} in {seconds:.1} s");
        if rounds > 0 {
            line += &format!(", at most {rounds} rounds");
        }
        let mut why: Vec<String> = Vec::new();
        for d in own.iter().filter_map(|s| s.declined.as_ref()) {
            let d = d.to_string();
            if !why.contains(&d) {
                why.push(d);
            }
        }
        if !why.is_empty() {
            line += &format!("; not on the graphics card: {}", why.join("; "));
        }
        out.push(line);
    }
    out
}

/// Seconds since it was made; always 0 in a browser, where the standard
/// library has no clock.
pub(super) struct Clock {
    #[cfg(not(target_arch = "wasm32"))]
    start: std::time::Instant,
}

impl Clock {
    pub fn start() -> Clock {
        Clock {
            #[cfg(not(target_arch = "wasm32"))]
            start: std::time::Instant::now(),
        }
    }

    pub fn seconds(&self) -> f64 {
        #[cfg(not(target_arch = "wasm32"))]
        return self.start.elapsed().as_secs_f64();
        #[cfg(target_arch = "wasm32")]
        0.0
    }
}
