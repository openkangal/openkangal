// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bundle laid flat with round corners, every run as long as it is.
//! Design: `docs/design/cable-bundles.md`, "Laid flat".
//!
//! A run leaves its node in the direction of the run before it and turns on an
//! arc. So the arc is a part of its own run and none of its neighbours: the way
//! of every wire keeps its length, also from one arm to another. Beside a sharp
//! corner of the angle q where the two straight parts meet, the arc saves
//! `2 r tan(q/2) - r q`, and all behind it lies that much further out.

use crate::{lay, Net, NotFlat};
use std::f64::consts::{PI, TAU};

type Point = [f64; 2];

/// Less of a turn is none.
const STRAIGHT: f64 = 1e-9;
/// Lines that pass each other by less only touch, mm.
const TOUCH: f64 = 1e-6;
/// Pieces of an arc when it is looked at for crossings and room.
const PIECES: usize = 24;

/// A run on the board, from the node nearer to the root on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatRun {
    pub start: Point,
    /// Where the arc ends and the straight part begins; `start` without one.
    pub bent_to: Point,
    pub end: Point,
    /// The angle of the arc, above 0 to the left.
    pub turn: f64,
    /// The direction in which it leaves `start`.
    from: f64,
    radius: f64,
}

impl FlatRun {
    /// Leaves `start` in the direction `from` and turns by `turn`, `length` in
    /// all; `None`: the arc is longer.
    fn new(start: Point, [from, turn]: [f64; 2], radius: f64, length: f64) -> Option<FlatRun> {
        let left = length - radius * turn.abs();
        if left < 0.0 {
            return None;
        }
        let bent_to = arc(start, from, radius, turn);
        let (sin, cos) = (from + turn).sin_cos();
        Some(FlatRun {
            start,
            bent_to,
            end: [bent_to[0] + left * cos, bent_to[1] + left * sin],
            turn,
            from,
            radius,
        })
    }

    /// Along the middle line.
    pub fn length(&self) -> f64 {
        self.radius * self.turn.abs() + apart(self.bent_to, self.end)
    }

    /// Points along it: the arc in small pieces, then the end.
    pub fn points(&self) -> Vec<Point> {
        let mut out = vec![self.start];
        if self.turn != 0.0 {
            let part = |k: usize| self.turn * k as f64 / PIECES as f64;
            out.extend((1..PIECES).map(|k| arc(self.start, self.from, self.radius, part(k))));
            out.push(self.bent_to);
        }
        out.push(self.end);
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    /// The places of the nodes.
    pub nodes: Vec<Point>,
    /// In the order of the runs of the net.
    pub runs: Vec<FlatRun>,
}

/// As [`lay`] with corners of `radius`; 0: sharp ones. At `root` itself runs
/// leave without a corner: nothing comes before them.
pub fn lay_round(net: &Net, root: usize, radius: f64) -> Result<Flat, NotFlat> {
    let sharp = lay(net, root)?;
    let mut nodes = sharp.clone();
    let mut runs: Vec<Option<FlatRun>> = vec![None; net.runs.len()];
    // Nodes, and the direction in which their run comes in.
    let mut open: Vec<(usize, Option<f64>)> = vec![(root, None)];
    while let Some((here, before)) = open.pop() {
        for (r, run) in net.runs.iter().enumerate() {
            let there = match run.ends {
                [a, b] if a == here => b,
                [a, b] if b == here => a,
                _ => continue,
            };
            if runs[r].is_some() {
                continue;
            }
            let to = (sharp[there][1] - sharp[here][1]).atan2(sharp[there][0] - sharp[here][0]);
            let turn = before.map_or(0.0, |b| (to - b + PI).rem_euclid(TAU) - PI);
            let is_bent = radius > 0.0 && turn.abs() > STRAIGHT;
            let turn = if is_bent { turn } else { 0.0 };
            let laid = FlatRun::new(nodes[here], [to - turn, turn], radius, run.length);
            let laid = laid.ok_or(NotFlat::Short(r))?;
            nodes[there] = laid.end;
            runs[r] = Some(laid);
            open.push((there, Some(to)));
        }
    }
    let runs: Vec<FlatRun> = runs.into_iter().flatten().collect();
    // Sharp ones never cross (`flat.rs`); arcs move runs out of their part of
    // the angle.
    match radius > 0.0 && any_cross(&runs) {
        true => Err(NotFlat::Crossed),
        false => Ok(Flat { nodes, runs }),
    }
}

/// Where an arc from `start` in the direction `from` has turned by `turn`.
fn arc(start: Point, from: f64, radius: f64, turn: f64) -> Point {
    let chord = 2.0 * radius * (0.5 * turn.abs()).sin();
    let (sin, cos) = (from + 0.5 * turn).sin_cos();
    [start[0] + chord * cos, start[1] + chord * sin]
}

fn apart(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn any_cross(runs: &[FlatRun]) -> bool {
    let lines: Vec<Vec<Point>> = runs.iter().map(FlatRun::points).collect();
    (0..runs.len()).any(|i| {
        (0..i).any(|j| {
            // Arms to one side of a node share the first of their arcs; only
            // their straight parts can meet again.
            let of_one_node = runs[i].start == runs[j].start;
            let part = |k: usize| match of_one_node {
                true => &lines[k][lines[k].len() - 2..],
                false => &lines[k][..],
            };
            let (one, other) = (part(i), part(j));
            one.windows(2)
                .any(|a| other.windows(2).any(|b| cross([a[0], a[1]], [b[0], b[1]])))
        })
    })
}

/// Does each lie on both sides of the other?
fn cross(one: [Point; 2], other: [Point; 2]) -> bool {
    let parts = |[a, b]: [Point; 2], points: [Point; 2]| {
        let long = apart(a, b);
        let off =
            points.map(|p| ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / long);
        off[0].min(off[1]) < -TOUCH && off[0].max(off[1]) > TOUCH
    };
    parts(one, other) && parts(other, one)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::tests::tree;

    fn near(got: f64, wanted: f64) {
        assert!((got - wanted).abs() < 1e-9, "{got} for {wanted}");
    }

    /// 90 degrees on a radius of 50 are 21.460 shorter than the sharp corner:
    /// 2 · 50 - 50 π/2.
    #[test]
    fn a_corner_pushes_what_follows_out_by_what_it_saves() {
        for turn in [PI / 2.0, -PI / 2.0] {
            let arm = FlatRun::new([300.0, 0.0], [0.0, turn], 50.0, 200.0).unwrap();
            near(arm.length(), 200.0);
            // The straight parts would meet at 350 on the x axis.
            near(arm.end[0], 350.0);
            let sharp = 50.0 + arm.end[1].abs();
            near(sharp - 200.0, 100.0 - 25.0 * PI);
            assert!((sharp - 200.0 - 21.460).abs() < 5e-4, "{sharp}");
        }
    }

    #[test]
    fn without_a_radius_it_lies_as_before() {
        let net = tree();
        let flat = lay_round(&net, 0, 0.0).unwrap();
        for (now, before) in flat.nodes.iter().zip(lay(&net, 0).unwrap()) {
            assert!(apart(*now, before) < 1e-9);
        }
        assert!(flat.runs.iter().all(|r| r.turn == 0.0));
    }

    /// Every run of a tree keeps its length and begins where the one before it
    /// ends, in its direction.
    #[test]
    fn a_tree_keeps_its_lengths() {
        let net = tree();
        let flat = lay_round(&net, 0, 20.0).unwrap();
        for (laid, run) in flat.runs.iter().zip(&net.runs) {
            near(laid.length(), run.length);
            let [a, b] = run.ends.map(|n| flat.nodes[n]);
            assert!(laid.start == a && laid.end == b);
            let line = laid.points();
            let long: f64 = line.windows(2).map(|w| apart(w[0], w[1])).sum();
            assert!(long <= run.length + 1e-9 && long > 0.999 * run.length);
        }
        assert!(flat.runs[1].turn != 0.0);
    }

    #[test]
    fn a_run_shorter_than_its_arc_is_told() {
        let mut net = tree();
        net.runs[4].length = 5.0;
        assert_eq!(lay_round(&net, 0, 20.0), Err(NotFlat::Short(4)));
    }

    #[test]
    fn lines_that_only_touch_do_not_cross() {
        let one = [[0.0, 0.0], [10.0, 0.0]];
        assert!(cross(one, [[5.0, -1.0], [5.0, 1.0]]));
        assert!(!cross(one, [[5.0, 0.0], [5.0, 1.0]]));
        assert!(!cross(one, [[10.0, 0.0], [20.0, 1e-9]]));
    }
}
