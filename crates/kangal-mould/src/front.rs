// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where fronts meet, and where the air goes (docs/design/moulding.md,
//! "Lines and air"), read from when the front came to each place.

use crate::cavity::{Cavity, Piece};
use crate::fill::Filling;
use crate::thickness::Wall;
use crate::walls::each;
use glam::DVec3;
use std::collections::HashSet;

/// Fronts that run at more than this angle to each other leave a line that is
/// seen and weak, rad: 45 degrees, which is 135 between the fronts.
pub const MEET_FROM: f64 = std::f64::consts::FRAC_PI_4;

/// How far around a node the ways of the fronts are looked at, in thicknesses. In
/// single tetrahedra they waver by as much as a line turns them.
const AROUND: f64 = 1.5;
const MOST_AROUND: usize = 500;
/// The pieces right at a node have to show so much of [`MEET_FROM`] too: else the
/// line runs beside it.
const AT_IT: f64 = 0.5;
/// Of what lies on one side of a node the other has this part at least.
const BOTH: f64 = 0.2;
/// In how many directions a line is looked for, over half a turn.
const DIRECTIONS: usize = 12;

/// What lies around a node: the way to it, its volume, and how much later the front
/// comes along it.
struct Beside {
    off: DVec3,
    volume: f64,
    slope: DVec3,
}

/// The angle between the fronts on the two sides of a plane through a node, across
/// `way`, if they run to each other: by the means of their slopes, in which what
/// lies far from the plane counts more.
fn closing(all: &[Beside], way: DVec3) -> f64 {
    let (mut sums, mut sizes) = ([DVec3::ZERO; 2], [0.0; 2]);
    for b in all {
        let far = b.off.dot(way);
        let side = usize::from(far > 0.0);
        sums[side] += far.abs() * b.volume * b.slope;
        sizes[side] += far.abs() * b.volume;
    }
    if sizes[0].min(sizes[1]) < BOTH * sizes[0].max(sizes[1]) {
        return 0.0;
    }
    let [Some(u), Some(v)] = sums.map(|s| s.try_normalize()) else {
        return 0.0;
    };
    // They run to each other, not away or beside.
    let to_each_other = (u - v).dot(way) > 0.5 * (u - v).length();
    match to_each_other && u.dot(way) > 0.1 && v.dot(way) < -0.1 {
        true => u.angle_between(v),
        false => 0.0,
    }
}

/// The pieces within `reach` of node `n` that hang together with it; those right at
/// it come first.
fn pieces_near(cavity: &Cavity, middles: &[DVec3], n: usize, reach: f64) -> Vec<u32> {
    let mut own = cavity.around[n].clone();
    let mut seen: HashSet<u32> = own.iter().copied().collect();
    let mut next = 0;
    while next < own.len() && own.len() < MOST_AROUND {
        for m in cavity.pieces[own[next] as usize].nodes {
            for e in &cavity.around[m as usize] {
                let near = middles[*e as usize].distance(cavity.at[n]) < reach;
                if near && seen.insert(*e) {
                    own.push(*e);
                }
            }
        }
        next += 1;
    }
    own
}

/// The angle between the ways of the fronts that meet at each node, rad: π
/// head on, 0 where none meet (or less than [`MEET_FROM`]).
pub fn meetings(cavity: &Cavity, filling: &Filling) -> Vec<f64> {
    let middle = |p: &Piece| p.nodes.map(|n| cavity.at[n as usize]);
    let middles: Vec<DVec3> = (cavity.pieces.iter())
        .map(|p| middle(p).into_iter().sum::<DVec3>() / 4.0)
        .collect();
    let slopes: Vec<Option<DVec3>> = each(cavity.pieces.len(), |e| {
        let p = &cavity.pieces[e];
        let mut slope = DVec3::ZERO;
        for (n, s) in p.nodes.iter().zip(&p.slopes) {
            let t = filling.arrival[*n as usize];
            if !t.is_finite() {
                return None;
            }
            slope += t * *s;
        }
        // Across a wall the front has one place.
        let across = cavity.walls[e].across;
        Some(slope - slope.dot(across) * across)
    });
    let gates: Vec<DVec3> = (filling.gates.iter())
        .map(|n| cavity.at[*n as usize])
        .collect();
    each(cavity.nodes(), |n| {
        // At the gate itself the front has no way yet.
        let Wall { thick, across } = cavity.node_walls[n];
        let near = 2.0 * thick;
        if gates.iter().any(|g| g.distance(cavity.at[n]) < near) {
            return 0.0;
        }
        let Some(one) = across.try_normalize().map(|a| a.any_orthonormal_vector()) else {
            return 0.0;
        };
        let two = across.cross(one);
        let count = cavity.around[n].len();
        let (mut all, mut at_it) = (Vec::new(), 0);
        let near = pieces_near(cavity, &middles, n, AROUND * thick);
        for (k, e) in near.into_iter().enumerate() {
            let e = e as usize;
            // Round a corner from wall to wall the way turns by itself.
            let same = cavity.walls[e].across.dot(across).abs() >= 0.9;
            let Some(slope) = slopes[e].filter(|_| same) else {
                continue;
            };
            at_it += usize::from(k < count);
            all.push(Beside {
                off: middles[e] - cavity.at[n],
                volume: cavity.pieces[e].volume,
                slope,
            });
        }
        let mut most = 0.0;
        for k in 0..DIRECTIONS {
            let turn = std::f64::consts::PI * k as f64 / DIRECTIONS as f64;
            let way = turn.cos() * one + turn.sin() * two;
            let angle = closing(&all, way);
            if angle > most && closing(&all[..at_it], way) >= AT_IT * MEET_FROM {
                most = angle;
            }
        }
        if most >= MEET_FROM {
            most
        } else {
            0.0
        }
    })
}

/// A place where the front ends: the air before it has to leave there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirEnd {
    pub node: u32,
    pub at: DVec3,
    /// s.
    pub time: f64,
    /// In the middle of a wall, with melt all round: no parting line is near.
    pub shut_in: bool,
}

/// The ends of the front, the last one first.
pub fn air_ends(cavity: &Cavity, filling: &Filling) -> Vec<AirEnd> {
    let mut at_rim = vec![false; cavity.nodes()];
    for t in &cavity.skin {
        let [a, b, c] = t.map(|n| cavity.at[n as usize]);
        let Some(out) = (b - a).cross(c - a).try_normalize() else {
            continue;
        };
        for n in t {
            // The rim of a wall looks along it more than across.
            let n = *n as usize;
            at_rim[n] |= out.dot(cavity.node_walls[n].across).abs() < 0.7;
        }
    }
    let when = |n: usize| filling.arrival[n];
    let is_last = |n: usize| {
        let there = when(n).is_finite() && when(n) > 0.0;
        there
            && cavity
                .beside(n)
                .iter()
                .all(|m| when(*m as usize) <= when(n))
    };
    let mut ends: Vec<usize> = (0..cavity.nodes()).filter(|n| is_last(*n)).collect();
    ends.sort_by(|a, b| when(*b).total_cmp(&when(*a)).then(a.cmp(b)));
    let mut out: Vec<AirEnd> = Vec::new();
    for n in ends {
        let at = cavity.at[n];
        let apart = 3.0 * cavity.node_walls[n].thick;
        if out.iter().all(|o| o.at.distance(at) > apart) {
            out.push(AirEnd {
                node: n as u32,
                at,
                time: when(n),
                shut_in: !at_rim[n],
            });
        }
    }
    out
}
