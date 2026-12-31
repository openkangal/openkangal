// SPDX-License-Identifier: AGPL-3.0-or-later
//! A way by which a part gets out of a product, with moves and turns
//! (docs/design/way-out.md). It is found by trying, so that none was found is
//! no proof that there is none; one that is found holds between its places too,
//! not at some of them only.

mod motion;
mod openings;
mod search;
mod shorter;
mod smaller;
mod tree;

use super::{Step, Turn};
use crate::product::ComponentId;
use glam::{DQuat, DVec3};
use motion::{Move, Pose, Scene};
use search::Search;
use std::time::Duration;
use tree::{bounds, Tree, Tri};

/// How long a way is looked for.
pub const TIME: Duration = Duration::from_secs(30);
/// What is let through at contact, mm, where nothing else is asked: what the
/// triangles of a round may stand out by, and no more than a share of the
/// thinnest side of the part.
pub const CONTACT: f64 = 0.1;
const CONTACT_SHARE: f64 = 0.02;

/// What stands still.
pub struct Still {
    pub id: ComponentId,
    pub tris: Vec<Tri>,
}

/// What is asked.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// How deep parts may be in each other and still count as only touching, mm;
    /// `None`: by itself.
    pub contact: Option<f64>,
    /// How far from all others the part is left, mm; `None`: a tenth of the
    /// product.
    pub gap: Option<f64>,
    pub time: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The steps out, and what was let through at contact, mm.
    Way { steps: Vec<Step>, contact: f64 },
    /// None was found within the time.
    NotFound,
    /// Before it moves the part is already deeper than `contact` in these.
    Within {
        held: Vec<ComponentId>,
        contact: f64,
    },
}

/// Why nothing was looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The part, or all the rest, has no body.
    Nothing,
    Stopped,
}

impl Refusal {
    pub fn key(self) -> &'static str {
        match self {
            Refusal::Nothing => "err_apart_way_nothing",
            Refusal::Stopped => "err_apart_stopped",
        }
    }
}

/// The way of the body `part` (the ids `ids`, which go as one) out of `rest`,
/// all where they stand now.
pub fn way_out(
    ids: &[ComponentId],
    part: &[Tri],
    rest: Vec<Still>,
    asked: &Asked,
) -> Result<Answer, Refusal> {
    let rest: Vec<Still> = rest.into_iter().filter(|s| !s.tris.is_empty()).collect();
    if part.is_empty() || rest.is_empty() {
        return Err(Refusal::Nothing);
    }
    let (lo, hi) = bounds(part);
    let thin = (hi - lo).min_element();
    let own = CONTACT.min(CONTACT_SHARE * thin).max(1e-3);
    let contact = asked.contact.filter(|c| *c > 0.0).unwrap_or(own);
    let middle = (lo + hi) / 2.0;
    let small = smaller::smaller(part, contact);
    let small: Vec<Tri> = small.iter().map(|t| t.map(|p| p - middle)).collect();
    let reach = small.iter().flatten().map(|p| p.length());
    let reach = reach.fold(0.0, f64::max);
    let box_of_part = bounds(&small);
    let part = Tree::new(small);
    let start = Pose {
        at: middle,
        turn: DQuat::IDENTITY,
    };
    let least = 0.1 * contact;

    let mut held = Vec::new();
    let mut all = Vec::new();
    for s in rest {
        let tree = Tree::new(s.tris.clone());
        // One may lie inside the other without their faces meeting.
        let inside = |p: Option<DVec3>| p.is_some_and(|p| tree.holds(p));
        let holds_part = inside(part.point().map(|p| p + middle));
        let in_part = tree.point().is_some_and(|p| part.holds(p - middle));
        if holds_part || in_part || tree.gap(&part, &start, least, least) < least {
            held.push(s.id);
        }
        all.extend(s.tris);
    }
    if !held.is_empty() {
        return Ok(Answer::Within { held, contact });
    }
    let whole = bounds(&all);
    let size = (whole.0.min(lo), whole.1.max(hi));
    let gap = asked.gap.filter(|g| *g > 0.0);
    let gap = gap.unwrap_or(super::order::GAP * (size.1 - size.0).max_element());
    let scene = Scene {
        part,
        rest: Tree::new(all),
        reach,
        least,
    };
    let cancelled = || kangal_kernel::interrupt::stopped() || crate::progress::cancelled();
    let mut search = Search::new(&scene, whole, box_of_part, gap, start);
    let late = clock(asked.time);
    let way = search.run(&|| cancelled() || late());
    if cancelled() {
        return Err(Refusal::Stopped);
    }
    let Some(way) = way else {
        return Ok(Answer::NotFound);
    };
    // The way is there: a fifth of the time more to make it a short one.
    let late = clock(asked.time / 5);
    let way = search.shorter(way, &|| cancelled() || late());
    let steps = way
        .windows(2)
        .map(|w| step(ids, &Move::between(w[0], w[1])));
    let steps = steps.filter(|s| s.by > 1e-9 || s.turn.is_some()).collect();
    Ok(Answer::Way { steps, contact })
}

/// As it is kept and played.
fn step(ids: &[ComponentId], m: &Move) -> Step {
    let along = m.by.try_normalize();
    Step {
        parts: ids.to_vec(),
        along: along.unwrap_or(DVec3::Z).to_array(),
        by: along.map_or(0.0, |_| m.by.length()),
        seconds: 1.0,
        turn: (m.angle > 1e-9).then(|| Turn {
            axis: m.axis.to_array(),
            about: m.from.at.to_array(),
            angle: m.angle,
        }),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn clock(time: Duration) -> impl Fn() -> bool + Sync {
    let begun = std::time::Instant::now();
    move || begun.elapsed() >= time
}

/// The web build has no clock here: the search ends with its last lot.
#[cfg(target_arch = "wasm32")]
fn clock(_: Duration) -> impl Fn() -> bool + Sync {
    || false
}

#[cfg(test)]
mod tests;
