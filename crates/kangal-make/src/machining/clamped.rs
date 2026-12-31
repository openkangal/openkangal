// SPDX-License-Identifier: AGPL-3.0-or-later
//! The clampings of a part with what holds it in each: the fewest that do all
//! that can be done (docs/design/manufacturability.md, "Holding").

use super::cover::{fewest, Way};
use super::holding::{Block, Held};
use super::reach::{ALONG, FLOOR};
use super::setups::{Plan, Setup, Todo};
use crate::part::Part;
use crate::shop::Cutter;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::parallel;

/// Directions closer than this are one (cosine).
const SAME: f64 = 0.99996;

/// The end of the thinnest tool at a place of the surface with the normal `n`,
/// coming from `d`.
fn stands(p: DVec3, n: DVec3, d: DVec3, radius: f64) -> DVec3 {
    let up = n.dot(d);
    match up > FLOOR {
        true => p,
        false => p + (n - d * up).normalize_or_zero() * radius,
    }
}

fn is_clear(blocks: &[Block], at: DVec3, d: DVec3, cutters: &[Cutter], ease: f64) -> bool {
    let misses = |c: &Cutter| blocks.iter().all(|b| b.misses(at, d, c, ease));
    blocks.is_empty() || cutters.iter().any(misses)
}

/// The plan with one of `held` for each clamping, on a table that tilts by
/// `tilt`.
pub fn plan(part: &Part, todo: &Todo, held: Vec<Held>, cutters: &[Cutter], tilt: f64) -> Plan {
    let spots = part.spots.len();
    let count = todo.weights.len();
    let ease = part.off() + 1e-6;
    let radius = cutters
        .iter()
        .map(Cutter::radius)
        .fold(f64::INFINITY, f64::min);
    let least = tilt.cos().min(SAME) - 1e-9;
    let within = |up: DVec3| -> Vec<usize> {
        let own = (0..todo.tried.len()).filter(|k| {
            let along = todo.tried[*k].dot(up);
            along >= least && along > -ALONG
        });
        own.collect()
    };
    // What each way of holding it leaves to each direction.
    let does = |h: &Held, i: usize, k: usize| {
        if !todo.got[k][i] {
            return false;
        }
        let d = todo.tried[k];
        let (p, n) = match i.checked_sub(spots) {
            None => (part.spots[i].p, part.spots[i].n),
            Some(c) => {
                let j = todo.corners[c];
                (j.at, (j.normals[0] + j.normals[1]).normalize_or_zero())
            }
        };
        let shut = i < spots && h.faces.contains(&part.spots[i].face);
        let foot = shut && n.dot(h.up) < -FLOOR;
        // A hole with a screw in it is not drilled.
        let screwed = shut && h.kind == super::holding::Kind::Screws && n.dot(h.up).abs() < ALONG;
        !foot && !screwed && is_clear(&h.blocks, stands(p, n, d, radius), d, cutters, ease)
    };
    let ways: Vec<Way> = parallel::map(held.len(), |w| {
        let h = &held[w];
        let from = within(h.up);
        let one = |i: usize| !todo.done[i] && from.iter().any(|k| does(h, i, *k));
        Way {
            does: (0..count).map(one).collect(),
            first: h.blank,
        }
    });
    let cover = fewest(&ways, &todo.weights, todo.worth);
    let mut reached = todo.done.clone();
    let mut setups = Vec::with_capacity(cover.chosen.len());
    for w in cover.chosen {
        let h = &held[w];
        let mut faces: Vec<FaceId> = Vec::new();
        for (i, s) in part.spots.iter().enumerate() {
            if ways[w].does[i] && !reached[i] && faces.last() != Some(&s.face) {
                faces.push(s.face);
            }
        }
        setups.push(Setup {
            up: h.up,
            ways: directions(todo, &within(h.up), |i, k| !reached[i] && does(h, i, k)),
            faces,
            held: Some(h.clone()),
        });
        (reached.iter_mut().zip(&ways[w].does)).for_each(|(r, d)| *r |= *d);
    }
    let is_open = |i: usize| todo.done[i] || todo.got.iter().any(|g| g[i]);
    reached.truncate(spots);
    Plan {
        setups,
        reached,
        open: (0..spots).map(is_open).collect(),
        least: Some(cover.least),
    }
}

/// The directions of one clamping that are needed for what it does, the one
/// that does most first.
fn directions(todo: &Todo, within: &[usize], does: impl Fn(usize, usize) -> bool) -> Vec<DVec3> {
    let count = todo.weights.len();
    let table: Vec<Vec<bool>> = (within.iter())
        .map(|k| (0..count).map(|i| does(i, *k)).collect())
        .collect();
    let mut left = vec![true; count];
    let mut out = Vec::new();
    loop {
        let gain = |own: &Vec<bool>| -> f64 {
            let news = (0..count).filter(|i| own[*i] && left[*i]);
            news.map(|i| todo.weights[i]).sum()
        };
        let gains = table.iter().enumerate().map(|(n, own)| (n, gain(own)));
        let best = gains.fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        if best.1 <= todo.worth {
            return out;
        }
        out.push(todo.tried[within[best.0]]);
        (left.iter_mut().zip(&table[best.0])).for_each(|(l, d)| *l &= !*d);
    }
}
