// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tips of the material beside openings: where a wall turns back from a rim, a cell
//! cuts the sharp edge off, and one piece of its skin stands for a strip of the opening and
//! a strip of the wall.
//!
//! How wide the strips are a cell does not know. But the area of the opening is known, so
//! the pieces at its tips are shared such that it has the area it is drawn with. Each piece
//! as a whole stays as it was cut, so the cells stay closed. What the tips cannot make good
//! remains, and is told (`Region::off`). Where two openings share an edge the pieces across
//! it are shared between the two in the same way.

use super::closing::Closing;
use super::links::{End, Linked, Work};
use super::polyhedron::Patch;
use crate::region::{Opening, Walls};
use crate::Place;
use glam::DVec3;
use std::collections::BTreeMap;

/// A piece at a tip, by its place in the ends: the share of the opening, and the rest.
pub(super) struct Tip {
    opening: u32,
    open: u32,
    rest: Option<u32>,
}

/// Shares smaller than this part of a piece are none.
const SMALL: f64 = 0.02;
/// How often what neighbours have too much is passed on.
const SWEEPS: usize = 100;

impl Linked {
    /// Puts in a piece at a tip as the share of the opening and the rest as wall. `false`:
    /// it is at none.
    pub(super) fn tip(
        &mut self,
        (part, patch, behind): (u32, &Patch, Option<u32>),
        work: &Work,
        closing: &Closing,
        cell: f64,
    ) -> bool {
        let at = patch.centre();
        let Some((id, share)) = closing.at_tip(at, patch.area, cell) else {
            return false;
        };
        let small = SMALL * patch.area.length();
        let mut push = |place, area, behind| {
            self.ends.push(End {
                part,
                place,
                patch: Patch::flat(area, at),
                behind,
                closes: None,
            });
            self.ends.len() as u32 - 1
        };
        let wall = Place::Wall(work.walls.nearest(at).face);
        if share.length() < small {
            push(wall, patch.area, behind);
            return true;
        }
        let rest = patch.area - share;
        let (open, rest) = if rest.length() < small {
            (push(Place::Opening(id), patch.area, None), None)
        } else {
            let open = push(Place::Opening(id), share, None);
            (open, Some(push(wall, rest, behind)))
        };
        self.tips.push(Tip {
            opening: id,
            open,
            rest,
        });
        true
    }

    /// Which of two openings that share an edge a piece across the edge belongs to a cell
    /// does not know either: such pieces are shared so that each has its area, as far as the
    /// two together have it.
    pub(super) fn even_borders(&mut self, openings: &[Opening], kept: &[bool]) {
        let number: BTreeMap<u32, usize> = (openings.iter().enumerate())
            .map(|(i, o)| (o.id, i))
            .collect();
        // What each has too much.
        let mut over: Vec<f64> = openings.iter().map(|o| -drawn(o)).collect();
        for e in self.ends.iter().filter(|e| kept[e.part as usize]) {
            if let Place::Opening(id) = e.place {
                let i = number[&id];
                over[i] += e.patch.area.dot(openings[i].outward);
            }
        }
        // Between two of them, the lower number first: the area either can give, and what
        // the first gives, negative when it takes.
        let mut pairs: BTreeMap<(usize, usize), ([f64; 2], f64)> = BTreeMap::new();
        let borders: Vec<(u32, usize, usize)> = (self.borders.iter())
            .filter(|b| kept[self.ends[b.0 as usize].part as usize])
            .map(|(end, own, other)| (*end, number[own], number[other]))
            .collect();
        let gives = |end: u32, own: usize| -> f64 {
            let area = self.ends[end as usize].patch.area;
            area.dot(openings[own].outward).max(0.0)
        };
        for (end, own, other) in &borders {
            let pair = pairs.entry((*own.min(other), *own.max(other)));
            pair.or_default().0[usize::from(own > other)] += gives(*end, *own);
        }
        for _ in 0..SWEEPS {
            for ((a, b), (can, given)) in &mut pairs {
                let wanted = *given + 0.5 * (over[*a] - over[*b]);
                let next = wanted.clamp(-(1.0 - SMALL) * can[1], (1.0 - SMALL) * can[0]);
                over[*a] -= next - *given;
                over[*b] += next - *given;
                *given = next;
            }
        }
        for (end, own, other) in borders {
            let (can, given) = pairs[&(own.min(other), own.max(other))];
            let (can, given) = if own < other {
                (can[0], given)
            } else {
                (can[1], -given)
            };
            if given <= 1e-6 * can {
                continue;
            }
            let e = &mut self.ends[end as usize];
            let (area, at) = (e.patch.area, e.patch.centre());
            e.patch = Patch::flat(area * (1.0 - given / can), at);
            let to = End {
                place: Place::Opening(openings[other].id),
                patch: Patch::flat(area * (given / can), at),
                ..*e
            };
            self.ends.push(to);
        }
    }

    /// Shares the pieces at the tips again so that each opening has its area. `kept`: the
    /// parts that belong to the region.
    pub(super) fn even_tips(&mut self, openings: &[Opening], kept: &[bool], walls: &dyn Walls) {
        for o in openings {
            let tips: Vec<(u32, Option<u32>)> = (self.tips.iter())
                .filter(|t| t.opening == o.id && kept[self.ends[t.open as usize].part as usize])
                .map(|t| (t.open, t.rest))
                .collect();
            if tips.is_empty() {
                continue;
            }
            let own: f64 = (self.ends.iter())
                .filter(|e| e.place == Place::Opening(o.id) && kept[e.part as usize])
                .map(|e| e.patch.area.dot(o.outward))
                .sum();
            // For each piece its share and the most it can have.
            let shares: Vec<[f64; 2]> = (tips.iter())
                .map(|(open, rest)| {
                    let share = self.ends[*open as usize].patch.area.dot(o.outward);
                    let more =
                        rest.map_or(0.0, |r| self.ends[r as usize].patch.area.dot(o.outward));
                    [share, share + more.max(0.0)]
                })
                .collect();
            let lacks = drawn(o) - own;
            let room: f64 = if lacks < 0.0 {
                shares.iter().map(|s| s[0]).sum()
            } else {
                shares.iter().map(|s| s[1] - s[0]).sum()
            };
            if room <= 0.0 {
                continue;
            }
            // Not to nothing: an area of zero has no direction.
            let part = (lacks.abs() / room).min(1.0 - SMALL);
            for ((open, rest), [share, most]) in tips.iter().zip(shares) {
                let change = if lacks < 0.0 {
                    -part * share
                } else {
                    part * (most - share)
                };
                if change == 0.0 {
                    continue;
                }
                self.pass_on(*open, *rest, o.outward * change, walls);
            }
        }
    }

    /// Gives `area` to the end `open`, from the wall beside it.
    fn pass_on(&mut self, open: u32, rest: Option<u32>, area: DVec3, walls: &dyn Walls) {
        let own = &mut self.ends[open as usize];
        let at = own.patch.centre();
        own.patch = Patch::flat(own.patch.area + area, at);
        let part = own.part;
        match rest {
            Some(r) => {
                let r = &mut self.ends[r as usize];
                r.patch = Patch::flat(r.patch.area - area, at);
            }
            None => self.ends.push(End {
                part,
                place: Place::Wall(walls.nearest(at).face),
                patch: Patch::flat(-area, at),
                behind: None,
                closes: None,
            }),
        }
    }
}

/// The area an opening is drawn with. One ring inside another is a hole.
pub(super) fn drawn(o: &Opening) -> f64 {
    let ring = |r: &Vec<DVec3>| {
        let next = r.iter().cycle().skip(1);
        let twice = r
            .iter()
            .zip(next)
            .map(|(a, b)| (*a - r[0]).cross(*b - r[0]));
        0.5 * twice.sum::<DVec3>().length()
    };
    let all: Vec<f64> = o.rim.iter().map(ring).collect();
    2.0 * all.iter().copied().fold(0.0, kangal_field::larger) - all.iter().sum::<f64>()
}
