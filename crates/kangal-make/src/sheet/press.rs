// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bends of a sheet one after the other at the press brake: which walls
//! meet the punch, the beam over it or the die while the sheet swings up, and
//! in which order none does (docs/design/manufacturability.md, "At the press").
//! There is this one answer for a sheet: its check and the Bend Table show it.

use super::bend_rows::Together;
use super::fold::{depth, middle, stage};
use super::search::{cheapest, Halt, Stroke};
use super::through::crossing;
use crate::finding::{Finding, Place, Rule, Weight};
use crate::shop::{Limit, Punch, Shop, Unit};
use glam::{DVec2, DVec3};
use kangal_kernel::profile::contains;
use kangal_kernel::sheet::SheetPart;
use std::collections::BTreeSet;

/// The sheet is looked at each time it swung by so much further.
const STEP: f64 = 2.0 * std::f64::consts::PI / 180.0;
/// A bend that closes further than this is a hem: it is pressed shut without a
/// punch in it, after a bend to [`SHARPEST`].
const HEM: f64 = 150.0 * std::f64::consts::PI / 180.0;
const SHARPEST: f64 = 118.0 * std::f64::consts::PI / 180.0;
/// Walls and tools may touch, mm.
const EASE: f64 = 0.02;
/// Higher than any sheet, mm.
const FAR: f64 = 1e5;

/// What a wall meets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Punch,
    Beam,
    Die,
    /// No tool: another wall.
    Wall,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub wall: usize,
    pub tool: Tool,
    /// How far the bend was made then, radians.
    pub angle: f64,
}

/// What the press does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Course {
    /// The strokes in an order without a hit, each with its punch
    /// ([`Shop::punches`]); empty: none was found.
    pub order: Vec<(usize, usize)>,
    /// How many bends could be made at most.
    pub made: usize,
    /// The bends that then meet something.
    pub hits: Vec<(usize, Hit)>,
    /// `false`: there are too many bends or orders to look at them all.
    pub looked: bool,
    /// None that can be made is cheaper to go through.
    pub is_least: bool,
    /// It was stopped before it came to an end.
    pub is_stopped: bool,
}

/// Do the piece from `a` to `b` and the area inside `ring` meet?
fn meets(ring: &[DVec2], a: DVec2, b: DVec2) -> bool {
    if contains(ring, a) || contains(ring, b) {
        return true;
    }
    let side = |p: DVec2, q: DVec2, x: DVec2| (q - p).perp_dot(x - p);
    (0..ring.len()).any(|i| {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        side(p, q, a) * side(p, q, b) < 0.0 && side(a, b, p) * side(a, b, q) < 0.0
    })
}

/// A tool as an outline over a length of the bend.
struct Body {
    tool: Tool,
    ring: Vec<DVec2>,
    along: [f64; 2],
}

/// The part of an outline between two planes across the bend.
fn between(ring: &[DVec3], [low, high]: [f64; 2]) -> Vec<DVec3> {
    let cut = |ring: Vec<DVec3>, at: f64, keep: fn(f64, f64) -> bool| -> Vec<DVec3> {
        let mut out = Vec::with_capacity(ring.len() + 2);
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            if keep(a.z, at) {
                out.push(a);
            }
            if keep(a.z, at) != keep(b.z, at) {
                out.push(a + (b - a) * ((at - a.z) / (b.z - a.z)));
            }
        }
        out
    };
    let above = cut(ring.to_vec(), low, |z, at| z > at);
    cut(above, high, |z, at| z < at)
}

impl Body {
    /// Does the wall with this outline go through it?
    fn is_hit(&self, ring: &[DVec3]) -> bool {
        let own = between(ring, self.along);
        let next = own.iter().cycle().skip(1);
        if own
            .iter()
            .zip(next)
            .any(|(a, b)| meets(&self.ring, a.truncate(), b.truncate()))
        {
            return true;
        }
        // A wall across the bend may hold the whole tool within its outline.
        let normal: DVec3 = (0..ring.len())
            .map(|i| ring[i].cross(ring[(i + 1) % ring.len()]))
            .sum();
        let normal = normal.normalize_or_zero();
        if normal.z.abs() < 0.1 {
            return false;
        }
        let flat: Vec<DVec2> = ring.iter().map(|p| p.truncate()).collect();
        let level = normal.dot(ring[0]);
        self.ring.iter().any(|p| {
            let z = (level - normal.truncate().dot(*p)) / normal.z;
            z > self.along[0] && z < self.along[1] && contains(&flat, *p)
        })
    }
}

/// The press with one punch.
struct Press<'a> {
    sheet: &'a SheetPart,
    punch: &'a Punch,
    beam: f64,
    die: f64,
    /// Of each bend, how far it is turned in the press over its angle.
    over: &'a [f64],
    /// Pairs of walls that may touch or cross: a bend joins them, or they do so
    /// in the finished part.
    free: &'a BTreeSet<(usize, usize)>,
}

/// The die under a sheet that has swung by `half` on each side.
fn die_ring(die: f64, half: f64, radius: f64, thick: f64) -> Vec<DVec2> {
    let (s, c) = half.sin_cos();
    let top = radius + (0.5 * die * s - (radius + thick)) / c - EASE;
    let rest = [
        (-die, -FAR),
        (die, -FAR),
        (die, top),
        (0.5 * die, top),
        (0.0, top - die),
        (-0.5 * die, top),
        (-die, top),
    ];
    rest.map(DVec2::from).to_vec()
}

impl Press<'_> {
    /// The tools at bend `now` when it has swung by `angle`.
    fn bodies(&self, now: usize, angle: f64, turned: bool) -> Vec<Body> {
        let b = &self.sheet.bends[now];
        let long = b.length();
        // The pieces of the punch are put together to the length of the bend.
        let along = match self.punch.piece {
            p if p <= 0.0 => [-FAR, FAR],
            p => {
                let more = 0.5 * (p - long).max(0.0) - 10.0 * EASE;
                [-more, long + more]
            }
        };
        let up = |ring: Vec<DVec2>| ring.into_iter().map(|p| p + DVec2::Y * EASE).collect();
        let top = self.punch.height();
        let half = 0.5 * self.beam;
        let beam = [(-half, top), (half, top), (half, FAR), (-half, FAR)];
        vec![
            Body {
                tool: Tool::Punch,
                ring: up(self.punch.outline(turned)),
                along,
            },
            Body {
                tool: Tool::Beam,
                ring: beam.map(DVec2::from).to_vec(),
                along: [-FAR, FAR],
            },
            Body {
                tool: Tool::Die,
                ring: die_ring(self.die, 0.5 * angle, b.radius, b.thickness),
                along,
            },
        ]
    }

    /// What is met while the bends `now` swing by `angle`; an error: the records
    /// do not hang together.
    fn at(
        &self,
        made: &[bool],
        now: &[usize],
        angle: f64,
        turned: bool,
    ) -> Result<Option<(usize, Hit)>, Halt> {
        let count = self.sheet.walls.len();
        // The walls of a bend lie on the die.
        let lies = |wall: usize| {
            let own = |b: &usize| {
                let b = &self.sheet.bends[*b];
                wall == b.parent || wall == b.child
            };
            now.iter().any(own)
        };
        for under in now {
            let there = stage(self.sheet, made, now, *under, angle).ok_or(Halt::Apart)?;
            let bodies = self.bodies(*under, angle, turned);
            for wall in 0..count {
                for ring in there.outlines(self.sheet, wall) {
                    let hit = bodies
                        .iter()
                        .find(|t| !(lies(wall) && t.tool == Tool::Die) && t.is_hit(&ring));
                    if let Some(t) = hit {
                        let tool = t.tool;
                        return Ok(Some((*under, Hit { wall, tool, angle })));
                    }
                }
            }
            if *under != now[0] {
                continue;
            }
            let middles: Vec<_> = (0..count).map(|w| there.middle(self.sheet, w)).collect();
            for a in 0..count {
                for b in a + 1..count {
                    if !self.free.contains(&(a, b)) && crossing(&middles[a], &middles[b]) {
                        let tool = Tool::Wall;
                        return Ok(Some((
                            *under,
                            Hit {
                                wall: b,
                                tool,
                                angle,
                            },
                        )));
                    }
                }
            }
        }
        Ok(None)
    }

    fn swings(
        &self,
        made: &[bool],
        now: &[usize],
        turned: bool,
    ) -> Result<Option<(usize, Hit)>, Halt> {
        let whole = self.sheet.bends[now[0]].angle;
        let end = match whole > HEM {
            true => SHARPEST,
            false => whole * self.over[now[0]],
        };
        let steps = (end / STEP).ceil().max(1.0) as usize;
        for n in 0..=steps {
            let mut high = end * n as f64 / steps as f64;
            let Some(mut hit) = self.at(made, now, high, turned)? else {
                continue;
            };
            let mut low = end * n.saturating_sub(1) as f64 / steps as f64;
            for _ in 0..6 {
                let middle = 0.5 * (low + high);
                match self.at(made, now, middle, turned)? {
                    Some(h) => (high, hit) = (middle, h),
                    None => low = middle,
                }
            }
            return Ok(Some(hit));
        }
        Ok(None)
    }

    /// The bends of a stroke with the punch either way round; the later hit of
    /// both.
    fn makes(&self, made: &[bool], now: &[usize]) -> Result<Option<(usize, Hit)>, Halt> {
        let one = self.swings(made, now, false)?;
        let Some(one) = one else {
            return Ok(None);
        };
        if self.punch.front == self.punch.back {
            return Ok(Some(one));
        }
        let two = self.swings(made, now, true)?;
        Ok(two.map(|two| if two.1.angle > one.1.angle { two } else { one }))
    }
}

/// Pairs of walls that are not looked at against each other.
fn free(sheet: &SheetPart) -> BTreeSet<(usize, usize)> {
    let joined = sheet.bends.iter();
    let mut out: BTreeSet<_> = joined
        .map(|b| (b.parent.min(b.child), b.parent.max(b.child)))
        .collect();
    let count = sheet.walls.len();
    let ring = |w: usize| middle(sheet, w, &sheet.walls[w].plane);
    let rings: Vec<_> = (0..count).map(ring).collect();
    for a in 0..count {
        for b in a + 1..count {
            // A tab through a slot does so when all is made, too.
            if crossing(&rings[a], &rings[b]) {
                out.insert((a, b));
            }
        }
    }
    out
}

/// The sheet at the press with all punches of the shop.
struct Line<'a> {
    sheet: &'a SheetPart,
    strokes: &'a [Together],
    presses: Vec<Press<'a>>,
    /// The largest set of strokes after which some meet something: how many
    /// bends it has, the set, and what they meet.
    stuck: (usize, u64, Vec<(usize, Hit)>),
}

impl Line<'_> {
    /// The punches that make stroke `i` after those of `set`.
    fn can(&mut self, set: u64, i: usize) -> Result<Vec<usize>, Halt> {
        let mut made = vec![false; self.sheet.bends.len()];
        for (k, s) in self.strokes.iter().enumerate() {
            for b in s.bends.iter().filter(|_| set >> k & 1 == 1) {
                made[*b] = true;
            }
        }
        let mut last = None;
        let mut fits = Vec::new();
        for (n, press) in self.presses.iter().enumerate() {
            match press.makes(&made, &self.strokes[i].bends)? {
                None => fits.push(n),
                hit => last = hit,
            }
        }
        if let Some(hit) = last.filter(|_| fits.is_empty()) {
            let count = made.iter().filter(|m| **m).count();
            if self.stuck.2.is_empty() || count > self.stuck.0 {
                self.stuck = (count, set, vec![hit]);
            } else if set == self.stuck.1 {
                self.stuck.2.push(hit);
            }
        }
        Ok(fits)
    }

    /// `order`, stroke by stroke, or the search for one.
    fn go(&mut self, order: Option<&[usize]>) -> Result<Course, Halt> {
        let none = |stuck: &(usize, u64, Vec<(usize, Hit)>)| Course {
            made: stuck.0,
            hits: stuck.2.clone(),
            looked: true,
            ..Course::default()
        };
        let mut out = Course {
            made: self.sheet.bends.len(),
            looked: true,
            ..Course::default()
        };
        if let Some(order) = order {
            let mut set = 0u64;
            for i in order {
                let fits = self.can(set, *i)?;
                // The punch before, when it goes on.
                let last = out.order.last().map(|o: &(usize, usize)| o.1);
                let same = last.filter(|l| fits.contains(l));
                let Some(punch) = same.or(fits.first().copied()) else {
                    return Ok(none(&self.stuck));
                };
                out.order.push((*i, punch));
                set |= 1 << i;
            }
            return Ok(out);
        }
        // The bends furthest out first.
        let mut first: Vec<usize> = (0..self.strokes.len()).collect();
        let far = |i: &usize| {
            let bends = self.strokes[*i].bends.iter();
            bends
                .map(|b| depth(self.sheet, self.sheet.bends[*b].child))
                .max()
        };
        first.sort_by_key(|i| std::cmp::Reverse(far(i)));
        let strokes: Vec<Stroke> = self.strokes.iter().map(|s| s.stroke).collect();
        let punches = self.presses.len();
        match cheapest(&strokes, &first, punches, &mut |set, i| self.can(set, i))? {
            Some(found) => {
                out.order = found.order;
                out.is_least = found.is_least;
                Ok(out)
            }
            None => Ok(none(&self.stuck)),
        }
    }
}

/// The course of `strokes`, all the bends of `sheet`: in `order` when it is told,
/// else the cheapest that goes. `over`: of each bend, how far the press turns it
/// over its angle.
pub fn course(
    sheet: &SheetPart,
    strokes: &[Together],
    shop: &Shop,
    over: &[f64],
    order: Option<&[usize]>,
) -> Course {
    let sound = strokes.len() <= super::search::MOST && over.len() == sheet.bends.len();
    if strokes.is_empty() || !sound {
        return Course {
            looked: strokes.is_empty(),
            ..Course::default()
        };
    }
    let (punches, free) = (shop.punches(), free(sheet));
    let press = |punch| Press {
        sheet,
        punch,
        beam: shop.get(Limit::PressBeam),
        die: shop.die_for(sheet.params.thickness),
        over,
        free: &free,
    };
    let mut line = Line {
        sheet,
        strokes,
        presses: punches.iter().map(press).collect(),
        stuck: (0, 0, Vec::new()),
    };
    line.go(order).unwrap_or_else(|halt| Course {
        is_stopped: halt == Halt::Stopped,
        ..Course::default()
    })
}

/// The bends that cannot be made, when no order goes.
pub(super) fn findings(
    sheet: &SheetPart,
    course: &Course,
    place: impl Fn(usize, usize) -> Place,
) -> Vec<Finding> {
    let one = |(bend, hit): &(usize, Hit)| {
        let rule = match hit.tool {
            Tool::Punch => Rule::MeetsPunch,
            Tool::Beam => Rule::MeetsBeam,
            Tool::Die => Rule::MeetsDie,
            Tool::Wall => Rule::MeetsWall,
        };
        let angles = [hit.angle, sheet.bends[*bend].angle];
        Finding::new(
            rule,
            Weight::Cannot,
            place(*bend, hit.wall),
            angles,
            Unit::Angle,
        )
    };
    course.hits.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The section of a channel: a web of 40 and a leg at its far end, the
    /// second bend swinging about the tip of a straight punch 20 thick. With
    /// lines without thickness the leg may be 40 - 10 sqrt(2) = 25.858.
    fn swings(leg: f64) -> Option<f64> {
        let punch = Punch::straight(20.0, 200.0, 0.0).outline(false);
        (0..=9000).map(|n| 0.01 * n as f64).find(|angle| {
            let (s, c) = (0.5 * angle.to_radians()).sin_cos();
            let at = |l: f64, u: f64| DVec2::new(l * c - u * s, l * s + u * c);
            meets(&punch, at(40.0, 0.0), at(40.0, leg))
        })
    }

    #[test]
    fn a_leg_passes_a_straight_punch_up_to_its_hand_worked_height() {
        assert_eq!(swings(25.0), None);
        assert_eq!(swings(25.85), None);
        assert!(swings(25.87).is_some());
        let hit = swings(27.0).unwrap();
        // At half the angle h the end is at 40 cos h - 27 sin h = 10 beside the
        // tip: h = acos(10 / 48.2597) - atan(27 / 40) = 44.022 degrees.
        assert!((hit - 88.044).abs() < 0.011, "{hit}");
    }

    #[test]
    fn a_ring_is_cut_between_two_planes() {
        let ring = [(0.0, -5.0), (4.0, -5.0), (4.0, 20.0), (0.0, 20.0)];
        let ring = ring.map(|(x, z)| DVec3::new(x, 0.0, z));
        let own = between(&ring, [0.0, 10.0]);
        assert_eq!(own.len(), 4);
        assert!(own.iter().all(|p| p.z == 0.0 || p.z == 10.0));
        assert!(between(&ring, [30.0, 40.0]).is_empty());
    }
}
