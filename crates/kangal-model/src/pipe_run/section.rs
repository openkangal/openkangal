// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ducts and trays: runs whose section has a width and a height. The section
//! begins with its height upwards and is carried through the corners without
//! turning about the run, as elbows about its width or its height do it. So
//! a run that goes along, up and then sideways lies on its side there.

use super::{PipeRun, PipeSize};
use crate::body::Failure;
use crate::doc::BarSection;
use crate::rib::section;
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{find_loops, regions, Curve2, Region};

/// A leg is steep where it goes up or down by more than this part of its
/// length: there a tray has no side that is up.
const STEEP: f64 = std::f64::consts::FRAC_1_SQRT_2;

impl PipeSize {
    /// Has it a width and a height?
    pub fn is_flat(&self) -> bool {
        self.height > 0.0
    }

    /// What the list of parts calls a piece of it.
    pub fn word(&self) -> &'static str {
        match (self.is_flat(), self.open) {
            (false, _) => "Pipe",
            (true, false) => "Duct",
            (true, true) => "Tray",
        }
    }
}

/// The section larger by `grow` outside, its hollow beginning `into` below
/// its outside as it is sold. The sides are the elements 1 on, those of the
/// hollow of a duct 101 on.
pub(super) fn outline(
    size: &PipeSize,
    grow: f64,
    into: f64,
) -> Result<(Vec<Region>, Vec<ElementId>), Failure> {
    if !size.open {
        return section::outline(&BarSection::Rectangle {
            width: size.outer + 2.0 * grow,
            height: size.height + 2.0 * grow,
            wall: grow + into,
            radius: 0.0,
        });
    }
    let [x, y] = [0.5 * size.outer, 0.5 * size.height];
    // What stands round a tray ends a little below its rim, so that no two
    // faces lie on each other.
    let rim = match into < size.wall {
        true => y - into,
        false => y,
    };
    let (far, near) = (x + grow, x - into);
    let (low, floor) = (-y - grow, -y + into);
    let around = [
        [-far, low],
        [far, low],
        [far, rim],
        [near, rim],
        [near, floor],
        [-near, floor],
        [-near, rim],
        [-far, rim],
    ]
    .map(DVec2::from);
    let line = |i: usize| Curve2::Line {
        a: around[i],
        b: around[(i + 1) % around.len()],
    };
    let curves: Vec<Curve2> = (0..around.len()).map(line).collect();
    let ids = (1..=8).map(ElementId).collect();
    Ok((regions(&find_loops(&curves, 1e-9)), ids))
}

/// For each leg the way of the height, square to it.
pub(super) fn ups(points: &[DVec3], down: DVec3) -> Vec<DVec3> {
    let ways: Vec<DVec3> = (points.windows(2))
        .map(|w| (w[1] - w[0]).normalize_or_zero())
        .collect();
    let first = ways.first().copied().unwrap_or(DVec3::X);
    let mut up = -down;
    if up.cross(first).length() < 1e-6 {
        // Straight up or down: the height lies along the first axis across.
        let axes = [DVec3::X, DVec3::Y];
        let across = axes.into_iter().find(|a| a.dot(first).abs() < 0.5);
        up = across.unwrap_or(DVec3::Z);
    }
    let last = ways.len();
    (1..=last)
        .map(|k| kangal_pipe::carried(&ways[..k], up).unwrap_or(up))
        .collect()
}

/// The plane of the section at `at`, square to the unit `way`, its y along
/// `up`.
pub(super) fn plane(at: DVec3, way: DVec3, up: DVec3) -> Plane {
    Plane {
        origin: at,
        x: up.cross(way),
        y: up,
    }
}

/// What is wrong with a corner of a duct or tray.
pub(super) enum Bad {
    /// The elbow is as narrow as the section is thick there: so much is needed.
    Narrow(f64),
    /// The elbow turns neither about the width nor about the height: nobody
    /// sells such a one.
    Skew,
}

/// The corners that cannot be, by number.
pub(super) fn corners(
    data: &PipeRun,
    size: &PipeSize,
    points: &[DVec3],
    ups: &[DVec3],
    radius: f64,
) -> Vec<(usize, Bad)> {
    let mut out = Vec::new();
    for (i, w) in points.windows(3).enumerate() {
        let [a, b] = [w[1] - w[0], w[2] - w[1]].map(DVec3::normalize_or_zero);
        let to = b - a * a.dot(b);
        if to.length() < 1e-3 {
            continue;
        }
        let to = to.normalize();
        let (wide, high) = (to.dot(ups[i].cross(a)).abs(), to.dot(ups[i]).abs());
        let half = 0.5 * (wide * size.outer + high * size.height) + data.cover;
        if radius <= half {
            out.push((i, Bad::Narrow(half)));
        } else if wide.max(high) < data.give.cos() {
            out.push((i, Bad::Skew));
        }
    }
    out
}

/// The legs of a tray, by number, on which it does not lie with its open side
/// up though they are not steep.
pub(super) fn spilling(points: &[DVec3], ups: &[DVec3], down: DVec3) -> Vec<usize> {
    let legs = points.windows(2).zip(ups).enumerate();
    let spills = |(way, up): (DVec3, DVec3)| {
        let above = -down - way * way.dot(-down);
        way.dot(down).abs() < STEEP && up.dot(above.normalize_or_zero()) < STEEP
    };
    legs.filter(|(_, (w, up))| spills(((w[1] - w[0]).normalize_or_zero(), **up)))
        .map(|(i, _)| i)
        .collect()
}
