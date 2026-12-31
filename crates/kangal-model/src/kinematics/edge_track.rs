// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges that go on smoothly into each other as one curve by its length
//! (docs/design/kinematics.md "Joints on curves").

use crate::product::ComponentId;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::transform::Transform;
use kangal_kernel::wireframe::chain_turning;
use kangal_solve::track::{Spot, Track};

/// Edges that turn by more where they meet do not go on into each other,
/// radians.
const TURN: f64 = 1e-3;
/// Ends nearer than this meet, mm.
const MEET: f64 = 1e-4;
/// A curve that leaves its plane by less lies in it, mm.
const FLAT: f64 = 1e-3;
/// Pieces the length of a curve that is no line and no circle is summed in.
const PANELS: usize = 64;
/// Places looked at for the shape of the whole.
const LOOKS: usize = 128;
/// The points and weights of Gauss for five places in -1..1.
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

/// A part of a curve run through from one parameter to another, which may be
/// the lower one.
#[derive(Clone, Debug)]
struct Run {
    curve: Curve,
    from: f64,
    to: f64,
}

impl Run {
    fn way(&self) -> f64 {
        (self.to - self.from).signum()
    }
    fn dir(&self, t: f64) -> DVec3 {
        (self.curve.d1(t) * self.way()).normalize_or_zero()
    }
    fn back(&self) -> Run {
        Run {
            curve: self.curve.clone(),
            from: self.to,
            to: self.from,
        }
    }
    /// Whether `next` goes on where this one ends.
    fn goes_on(&self, next: &Run) -> bool {
        let (end, start) = (self.curve.eval(self.to), next.curve.eval(next.from));
        let along = self.dir(self.to).dot(next.dir(next.from));
        end.distance(start) < MEET && along > (2.0 * TURN).cos()
    }
}

/// The length of `curve` between two parameters.
fn length(curve: &Curve, from: f64, to: f64) -> f64 {
    let (middle, half) = (0.5 * (from + to), 0.5 * (to - from));
    let sum: f64 = (GAUSS.iter())
        .map(|(x, w)| w * curve.speed(middle + half * x))
        .sum();
    sum * half.abs()
}

/// A short part of a run and the length before it.
#[derive(Clone, Copy, Debug)]
struct Panel {
    run: usize,
    from: f64,
    to: f64,
    before: f64,
}

/// What a curve is like as a whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lie {
    Straight,
    /// In a plane of this normal, in the coordinates of its body.
    Flat(DVec3),
    Bent,
}

/// Edges as one curve, in the coordinates of a body.
#[derive(Clone, Debug)]
pub struct EdgeTrack {
    runs: Vec<Run>,
    panels: Vec<Panel>,
    /// From the coordinates of the edges to those of the body.
    to_body: Transform,
    length: f64,
    closed: bool,
}

impl EdgeTrack {
    /// Edge `edge` of `solid` with all that go on from it smoothly.
    pub fn new(solid: &Solid, edge: usize, to_body: Transform) -> Option<EdgeTrack> {
        let own = |e: usize| {
            let e = &solid.edges[e];
            Run {
                curve: e.curve.clone(),
                from: e.t0,
                to: e.t1,
            }
        };
        solid.edges.get(edge)?;
        let rest = chain_turning(solid, &[edge], None, Some(TURN)).into_iter();
        let rest = rest.filter(|e| *e != edge).map(own).collect();
        EdgeTrack::of(own(edge), rest, to_body)
    }

    /// `first` with those of `rest` that go on from it, in their order.
    fn of(first: Run, mut rest: Vec<Run>, to_body: Transform) -> Option<EdgeTrack> {
        let mut runs = vec![first];
        let mut closed = runs[0].goes_on(&runs[0]);
        // On from its end, then, turned round, on from its start.
        for _ in 0..2 {
            while !closed {
                let last = &runs[runs.len() - 1];
                let next = rest.iter().enumerate().find_map(|(i, r)| {
                    let both = [r.clone(), r.back()];
                    both.into_iter().find(|r| last.goes_on(r)).map(|r| (i, r))
                });
                let Some((i, r)) = next else { break };
                rest.remove(i);
                runs.push(r);
                closed = runs[runs.len() - 1].goes_on(&runs[0]);
            }
            runs = runs.iter().rev().map(Run::back).collect();
        }
        let mut panels = Vec::new();
        let mut before = 0.0;
        for (run, r) in runs.iter().enumerate() {
            let even = matches!(r.curve, Curve::Line(_) | Curve::Circle(_));
            let count = if even { 1 } else { PANELS };
            let at = |k: usize| r.from + (r.to - r.from) * k as f64 / count as f64;
            for k in 0..count {
                let (from, to) = (at(k), at(k + 1));
                panels.push(Panel {
                    run,
                    from,
                    to,
                    before,
                });
                before += length(&r.curve, from, to);
            }
        }
        (before.is_finite() && before > MEET).then_some(EdgeTrack {
            runs,
            panels,
            to_body,
            length: before,
            closed,
        })
    }

    /// Whether its length is told by its formula: not so where two round
    /// faces cross, whose curve is known by points.
    pub fn measured(&self) -> bool {
        let mut runs = self.runs.iter();
        runs.all(|r| !matches!(r.curve, Curve::Intersection(_)))
    }

    pub fn lie(&self) -> Lie {
        let spots: Vec<Spot> = (0..=LOOKS)
            .map(|k| self.at(self.length * k as f64 / LOOKS as f64))
            .collect();
        let v = DVec3::from_array;
        let first = v(spots[0].tangent);
        let across = spots.iter().map(|s| first.cross(v(s.tangent)));
        let most = across.max_by(|a, b| a.length().total_cmp(&b.length()));
        let normal = most.unwrap_or_default();
        if normal.length() < TURN {
            return Lie::Straight;
        }
        let normal = normal.normalize();
        let start = v(spots[0].point);
        let off = |s: &Spot| (v(s.point) - start).dot(normal).abs();
        match spots.iter().all(|s| off(s) < FLAT) {
            true => Lie::Flat(normal),
            false => Lie::Bent,
        }
    }
}

impl Track for EdgeTrack {
    fn at(&self, s: f64) -> Spot {
        let inside = match self.closed {
            true => s.rem_euclid(self.length),
            false => s.clamp(0.0, self.length),
        };
        let i = self.panels.partition_point(|p| p.before <= inside);
        let p = self.panels[i.saturating_sub(1)];
        let run = &self.runs[p.run];
        let want = inside - p.before;
        let (low, high) = (p.from.min(p.to), p.from.max(p.to));
        // The parameter at which the length from the start of the panel is so.
        let speed = run.curve.speed(p.from).max(f64::MIN_POSITIVE);
        let mut t = (p.from + run.way() * want / speed).clamp(low, high);
        for _ in 0..12 {
            let off = length(&run.curve, p.from, t) - want;
            let speed = run.curve.speed(t).max(f64::MIN_POSITIVE);
            let next = (t - run.way() * off / speed).clamp(low, high);
            let step = next - t;
            t = next;
            if step.abs() <= 1e-14 * (high - low) {
                break;
            }
        }
        let (d1, d2) = (run.curve.d1(t), run.curve.d2(t));
        let tangent = run.dir(t);
        let past = s - inside;
        let ends = !self.closed && past != 0.0;
        let on = if ends { tangent * past } else { DVec3::ZERO };
        let bend = match ends {
            true => DVec3::ZERO,
            false => (d2 - tangent * tangent.dot(d2)) / d1.length_squared().max(f64::MIN_POSITIVE),
        };
        let turned = |d: DVec3| self.to_body.direction(d).to_array();
        Spot {
            point: self.to_body.point(run.curve.eval(t) + on).to_array(),
            tangent: turned(tangent),
            bend: turned(bend),
        }
    }

    fn length(&self) -> f64 {
        self.length
    }

    fn closed(&self) -> bool {
        self.closed
    }
}

/// The way from where the view was made to a body of a machine: component
/// `seat` of the view, and `body`, whose coordinates its body has.
pub(super) fn to_body(
    p: &crate::product::Product,
    placed: &crate::product::Product,
    seat: ComponentId,
    body: ComponentId,
) -> Option<Transform> {
    let built_at = placed.world(seat).unwrap_or_default();
    let (now, body_now) = (p.world(seat)?, p.world(body)?);
    Some(built_at.inverse().then(&now).then(&body_now.inverse()))
}

#[cfg(test)]
#[path = "edge_track_tests.rs"]
mod tests;
