// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which parts belong to the region, and where it is not closed.

use super::joining::Sets;
use super::links::{End, Linked, Work};
use super::trace;
use crate::region::{Opening, Walls};
use crate::{FlowError, Place};
use glam::DVec3;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

pub(super) struct Kept {
    /// By part.
    pub part: Vec<bool>,
    pub pockets: usize,
}

pub(super) fn kept(l: &Linked, work: &Work) -> Result<Kept, FlowError> {
    let mut rooms = Sets::new(l.parts.len());
    for link in &l.links {
        rooms.join(link.from, link.to);
    }
    let room: Vec<u32> = (0..l.parts.len() as u32).map(|i| rooms.of(i)).collect();
    let open: BTreeSet<u32> = l.outside.iter().map(|p| room[*p as usize]).collect();
    let planes: BTreeMap<u32, &Opening> = work.openings.iter().map(|o| (o.id, o)).collect();
    let is_entry = |e: &End| match e.place {
        // Behind an opening a room may be left between its plane and the walls; it touches
        // the opening as well, from the other side.
        Place::Opening(id) => planes.get(&id).is_some_and(|o| {
            let p = &l.parts[e.part as usize];
            (o.through - p.moment / p.volume).dot(o.outward) > 0.0
        }),
        Place::Side(_) => !work.inside,
        Place::Wall(_) => false,
    };
    let wet = |p: u32| l.parts[p as usize].fluid;
    let entered: BTreeSet<u32> = (l.ends.iter())
        .filter(|e| is_entry(e) && wet(e.part))
        .map(|e| room[e.part as usize])
        .collect();
    if let Some(leaking) = entered.intersection(&open).next() {
        let tight = |e: &End| !open.contains(&room[e.part as usize]);
        let entries = l.ends.iter().filter(|e| is_entry(e) && wet(e.part));
        if let Some(holes) = lead_out(work.openings, entries.map(|e| (e, tight(e)))) {
            return Err(FlowError::LeadOut(holes));
        }
        let from = (l.ends.iter())
            .filter(|e| is_entry(e) && room[e.part as usize] == *leaking)
            .map(|e| e.part);
        let leak = narrowest(l, work, from.collect());
        return Err(match leak {
            FlowError::Leak { at, .. } => thin_rim(l, work, at).unwrap_or(leak),
            e => e,
        });
    }
    let all: BTreeSet<u32> = (0..l.parts.len())
        .filter(|i| l.parts[*i].fluid)
        .map(|i| room[i])
        .collect();
    // A closed vessel without openings, or a box where the flow repeats on all
    // sides: everything that has not leaked.
    let wanted: BTreeSet<u32> = if entered.is_empty() && work.openings.is_empty() {
        all.difference(&open).copied().collect()
    } else {
        entered
    };
    if wanted.is_empty() {
        return Err(match l.outside.first() {
            Some(p) if work.openings.is_empty() => {
                let part = &l.parts[*p as usize];
                FlowError::Leak {
                    at: part.moment / part.volume,
                    width: f64::INFINITY,
                }
            }
            _ => FlowError::Empty,
        });
    }
    let pockets = all.len() - wanted.len() - open.difference(&wanted).count();
    let part = (0..l.parts.len())
        .map(|i| !l.parts[i].fluid || wanted.contains(&room[i]))
        .collect();
    Ok(Kept { part, pockets })
}

/// The wall at the rim of an opening, when the region leaks `at` a place beside it and the
/// wall is thinner than the cells.
fn thin_rim(l: &Linked, work: &Work, at: DVec3) -> Option<FlowError> {
    let own = |e: &&End| matches!(e.place, Place::Opening(_));
    let away = |e: &End| e.patch.centre().distance_squared(at);
    let near = (l.ends.iter().filter(own)).min_by(|a, b| away(a).total_cmp(&away(b)))?;
    let cell = l.cell[near.part as usize].cbrt();
    let o = (work.openings.iter()).find(|o| near.place == Place::Opening(o.id))?;
    let sides = (o.rim.iter()).flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)));
    let rim = sides
        .map(|(a, b)| on_side(at, *a, *b))
        .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))?;
    if rim.distance(at) > 3.0 * cell {
        return None;
    }
    // From a little inside the wall that begins at the rim.
    let before = rim - o.outward * (0.5 * cell);
    let inwards = (o.through - rim).normalize_or_zero() * (0.05 * cell);
    let wall = trace::thickness(work.walls, before + inwards, 2.0 * cell);
    (wall > 0.0 && wall < cell).then_some(FlowError::ThinRim {
        at: rim,
        wall,
        cell,
    })
}

/// The holes that lead only out, as the bolt holes of a flange do whose bore is the opening:
/// `None` unless each opening has a hole left that does not. `ends`: where fluid enters, with
/// whether its room is closed.
fn lead_out<'a>(
    openings: &[Opening],
    ends: impl Iterator<Item = (&'a End, bool)>,
) -> Option<Vec<(u32, usize)>> {
    let mut found: BTreeMap<(u32, usize), bool> = BTreeMap::new();
    for (e, tight) in ends {
        let own = openings.iter().find(|o| e.place == Place::Opening(o.id))?;
        let at = e.patch.centre();
        let away = |rim: &Vec<DVec3>| {
            let sides = rim.iter().zip(rim.iter().cycle().skip(1));
            sides
                .map(|(a, b)| on_side(at, *a, *b).distance(at))
                .fold(f64::INFINITY, f64::min)
        };
        let rims = own.rim.iter().map(away).enumerate();
        let (rim, _) = rims.min_by(|a, b| a.1.total_cmp(&b.1))?;
        *found.entry((own.id, rim)).or_default() |= tight;
    }
    let kept = |o: &Opening| found.iter().any(|(k, tight)| k.0 == o.id && *tight);
    let out: Vec<_> = found.iter().filter(|f| !f.1).map(|f| *f.0).collect();
    (!out.is_empty() && openings.iter().all(kept)).then_some(out)
}

/// The nearest point of the line between two others.
fn on_side(p: DVec3, a: DVec3, b: DVec3) -> DVec3 {
    let along = b - a;
    let t = (p - a).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
    a + along * t.clamp(0.0, 1.0)
}

/// A part on the way out, the widest way first.
struct Way {
    width: f64,
    part: u32,
    /// Where the way so far was narrowest.
    neck: u32,
}

impl PartialEq for Way {
    fn eq(&self, other: &Way) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Way {}
impl PartialOrd for Way {
    fn partial_cmp(&self, other: &Way) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Way {
    fn cmp(&self, other: &Way) -> Ordering {
        (self.width.total_cmp(&other.width)).then(other.part.cmp(&self.part))
    }
}

/// The neck of the widest way from the openings to the outside: that is where
/// something is missing.
fn narrowest(l: &Linked, work: &Work, from: Vec<u32>) -> FlowError {
    let mut beside: Vec<Vec<u32>> = vec![Vec::new(); l.parts.len()];
    for link in &l.links {
        beside[link.from as usize].push(link.to);
        beside[link.to as usize].push(link.from);
    }
    let middle = |p: u32| l.parts[p as usize].moment / l.parts[p as usize].volume;
    let width = |p: u32| 2.0 * work.walls.nearest(middle(p)).distance.abs();
    let out: BTreeSet<u32> = l.outside.iter().copied().collect();
    let mut seen = vec![false; l.parts.len()];
    let mut heap: BinaryHeap<Way> = (from.into_iter())
        .map(|p| Way {
            width: f64::INFINITY,
            part: p,
            neck: p,
        })
        .collect();
    while let Some(way) = heap.pop() {
        if std::mem::replace(&mut seen[way.part as usize], true) {
            continue;
        }
        if out.contains(&way.part) {
            return FlowError::Leak {
                at: middle(way.neck),
                width: way.width,
            };
        }
        for &next in &beside[way.part as usize] {
            if !seen[next as usize] {
                let w = width(next);
                heap.push(if w < way.width {
                    Way {
                        width: w,
                        part: next,
                        neck: next,
                    }
                } else {
                    Way { part: next, ..way }
                });
            }
        }
    }
    FlowError::Empty
}
