// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pairs of a clash computation, side by side (docs/design/clash.md,
//! "Many pairs"): boxes first, then every pair left on its own thread, each
//! reported to the progress of the operation. The exact way has a time limit
//! for each pair, after which the triangles answer, so a slow one holds
//! nothing up. A pair neither way decided goes on once the others are done,
//! with more time; only one that was cancelled, or that takes longer still, is
//! left open ([`Kind::Unknown`]). The rows do not depend on how many threads
//! there are.

use super::one_axis::by_rounds;
use super::pair::{face_by_face, near_boxes, near_drawn, work_of, Body, Met};
use super::rules::Ask;
use super::thread::{on_part, pair_in_threads_by as pair_in_threads, Threads};
use super::{Conflict, Kind, Options, Status};
use crate::build::Shape;
use crate::product::ComponentId;
use crate::progress;
use crate::progress_beside::Beside;
use kangal_kernel::{interrupt, parallel};
use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// The conflicts among `pairs`, in their order (pairs with nothing to
/// report are left out).
pub fn compute(
    shapes: &[Shape],
    pairs: &[(ComponentId, ComponentId)],
    options: &Options,
) -> Vec<Conflict> {
    compute_named(shapes, pairs, options, &|_| String::new())
}

/// [`compute`], the progress naming the parts by `name`.
pub fn compute_named(
    shapes: &[Shape],
    pairs: &[(ComponentId, ComponentId)],
    options: &Options,
    name: &(dyn Fn(ComponentId) -> String + Sync),
) -> Vec<Conflict> {
    let asked: Vec<Ask> = pairs.iter().copied().map(Ask::plain).collect();
    compute_asked(shapes, &asked, options, &Threads::new(), name).0
}

/// The conflicts among the pairs `asked`, each checked as it says, and how
/// many of them are a screw in its thread (`threads`), which is none.
pub(super) fn compute_asked(
    shapes: &[Shape],
    asked: &[Ask],
    options: &Options,
    threads: &Threads,
    name: &(dyn Fn(ComponentId) -> String + Sync),
) -> (Vec<Conflict>, usize) {
    let mut parts: HashMap<ComponentId, (Vec<Body>, Vec<_>)> = HashMap::new();
    for ask in asked {
        for c in [ask.a, ask.b] {
            parts
                .entry(c)
                .or_insert_with(|| (super::pair::bodies(shapes, c), on_part(threads, c)));
        }
    }
    let operation = progress::current();
    // The boxes of free-form faces take a while: side by side, and until
    // Cancel.
    let boxed = interrupt::run(check(None, operation.clone()), || {
        let all: Vec<&Body> = parts.values().flat_map(|p| &p.0).collect();
        parallel::map(all.len(), |k| all[k].extents().is_some());
    });
    let near = |of: &dyn Fn(&[Body], &[Body], f64) -> bool| -> Vec<Ask> {
        let all = asked.iter().copied();
        all.filter(|k| of(&parts[&k.a].0, &parts[&k.b].0, as_asked(options, k).reach()))
            .collect()
    };
    if boxed.is_err() {
        let open = near(&near_drawn);
        let open = open.into_iter().map(|k| of_pair(unknown(), (k.a, k.b)));
        return (open.collect(), 0);
    }
    let near = near(&near_boxes);
    // The largest first: what takes longest does not start last.
    let size = |c: ComponentId| -> usize { parts[&c].0.iter().map(Body::size).sum() };
    let mut order: Vec<usize> = (0..near.len()).collect();
    order.sort_by_key(|&k| {
        let Ask { a, b, .. } = near[k];
        (Reverse(size(a).saturating_mul(size(b))), k)
    });
    let long = options.pair_limit.map(|t| t.saturating_mul(ALONE));
    let works = Beside::new(operation.clone(), "progress_clash", near.len());
    let look = |k: usize, turn: Turn| {
        let ask = near[k];
        let pair = || format!("{} - {}", name(ask.a), name(ask.b));
        works.begin(k, pair);
        let limit = match turn {
            Turn::Rounds => options.pair_limit,
            Turn::Faces(limit) => limit,
        };
        // Cancel leaves the pair wherever it is, also in loops that cannot
        // say that they were cut short.
        let row = interrupt::run(check(None, operation.clone()), || {
            let late = check(limit, operation.clone());
            let side = |c: &ComponentId| (&parts[c].0[..], &parts[c].1[..]);
            let options = Options {
                pair_limit: limit,
                ..as_asked(options, &ask)
            };
            let (a, b) = (side(&ask.a), side(&ask.b));
            if turn != Turn::Rounds {
                return pair_in_threads(a, b, &options, &|a, b, limits| {
                    face_by_face(a, b, limits, late.as_ref())
                });
            }
            let open = Cell::new(false);
            let told = pair_in_threads(a, b, &options, &|a, b, limits| {
                by_rounds(a, b, limits).or_else(|| {
                    open.set(true);
                    Some((Met::Open(None), None))
                })
            });
            match open.get() {
                true => (Some(goes_on()), false),
                false => told,
            }
        });
        let (row, thread) = row.unwrap_or_else(|_| (Some(unknown()), false));
        // Meant to touch: only what crosses deeper is told.
        let meant = |r: &Conflict| ask.fit.is_some() && r.kind == Kind::Contact;
        let row = row.filter(|r| !meant(r));
        // One left open goes on later: it is not done.
        if turn != Turn::Faces(long) && row.as_ref().is_some_and(|r| r.late) {
            works.rest(k);
        } else {
            if let (Some(p), Some(r)) = (&operation, &row) {
                p.found(
                    r.type_key(),
                    &format!("{}, {}", pair(), super::value_text(r)),
                );
            }
            works.end(k);
        }
        (row.map(|r| of_pair(r, (ask.a, ask.b))), thread)
    };
    // By radius and height first, which is quick and most of an engine. Of what
    // is left it is known only then that it is the slow part: among the others
    // one of these began last and was waited for alone.
    let mut found = parallel::map_in_order(&order, |k| look(k, Turn::Rounds));
    // A pair checked alone has the time of several. Those still open for want of
    // time go on when the others are done, with the time each would have alone;
    // Cancel ends that and keeps the rest. A row that says only "check this pair
    // alone" left the work to the person, two dozen times over in an engine
    // whose parts all touch.
    let limits = match near.len() == 1 || options.pair_limit == long {
        true => vec![long],
        false => vec![options.pair_limit, long],
    };
    for limit in limits {
        let is_late = |f: &(Option<Conflict>, bool)| f.0.as_ref().is_some_and(|r| r.late);
        let open: Vec<usize> = (0..found.len()).filter(|k| is_late(&found[*k])).collect();
        let work = parallel::map(open.len(), |n| {
            let ask = &near[open[n]];
            let reach = as_asked(options, ask).reach();
            work_of(&parts[&ask.a].0, &parts[&ask.b].0, reach)
        });
        let mut order: Vec<usize> = (0..open.len()).collect();
        order.sort_by_key(|&n| (Reverse(work[n]), n));
        let again = parallel::map_in_order(&order, |n| look(open[n], Turn::Faces(limit)));
        for (k, row) in open.into_iter().zip(again) {
            found[k] = row;
        }
    }
    let threads = found.iter().filter(|f| f.1).count();
    (found.into_iter().filter_map(|f| f.0).collect(), threads)
}

/// How a pair is looked at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// By radius and height ([`super::one_axis`]); what that does not tell goes
    /// on.
    Rounds,
    /// Face by face, within a time.
    Faces(Option<Duration>),
}

/// The options for one pair: its own clearance, and a band as wide as the
/// parts may cross.
fn as_asked(o: &Options, ask: &Ask) -> Options {
    Options {
        clearance: match ask.fit {
            Some(_) => None,
            None => ask.clearance.or(o.clearance),
        },
        sag: ask.fit.map_or(o.sag, |fit| o.sag.max(0.5 * fit)),
        ..*o
    }
}

fn of_pair(row: Conflict, (a, b): (ComponentId, ComponentId)) -> Conflict {
    Conflict { a, b, ..row }
}

/// How many times the limit of one pair among several a pair checked alone
/// may take.
pub(super) const ALONE: u32 = 6;

/// A pair nothing is known of, but that the boxes of the two come near each
/// other.
pub(super) fn unknown() -> Conflict {
    Conflict {
        a: 0,
        b: 0,
        kind: Kind::Unknown,
        value: 0.0,
        volume: 0.0,
        accuracy: None,
        points: None,
        common: Vec::new(),
        late: false,
        status: Status::NotInspected,
        comment: String::new(),
        place: None,
        change: None,
        was: Status::NotInspected,
    }
}

/// A pair that is to be looked at again.
fn goes_on() -> Conflict {
    Conflict {
        late: true,
        ..unknown()
    }
}

/// What stops work that begins now after `limit`, or with the operation it is
/// a part of (which a thread of its own knows by its check only).
pub(super) fn within(limit: Duration) -> Option<interrupt::Check> {
    let own = check(Some(limit), progress::current());
    match (own, interrupt::installed()) {
        (Some(own), Some(whole)) => Some(Arc::new(move || whole() || own())),
        (own, whole) => own.or(whole),
    }
}

/// What stops a pair: Cancel of the operation, and the time limit when there
/// is one.
fn check(
    limit: Option<Duration>,
    operation: Option<Arc<progress::Progress>>,
) -> Option<interrupt::Check> {
    let late = deadline(limit);
    if late.is_none() && operation.is_none() {
        return None;
    }
    Some(Arc::new(move || {
        operation.as_ref().is_some_and(|p| p.cancelled()) || late.as_ref().is_some_and(|f| f())
    }))
}

#[cfg(not(target_arch = "wasm32"))]
fn deadline(limit: Option<Duration>) -> Option<impl Fn() -> bool + Send + Sync> {
    let end = std::time::Instant::now().checked_add(limit?)?;
    Some(move || std::time::Instant::now() >= end)
}

/// The web build has no clock here: its pairs run to their end.
#[cfg(target_arch = "wasm32")]
fn deadline(_: Option<Duration>) -> Option<fn() -> bool> {
    None
}
