// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the grains of a flow set out.

use super::{FlowRoom, MICRO};
use crate::flow::case::Passes;
use glam::DVec3;
use kangal_flow::{Entered, Inlet, Tracks};

/// Places at the openings for grains of these diameters, micrometres, each for the same part of
/// what enters, and how much enters, m³/s.
pub(super) fn entering(of: &FlowRoom, tracks: &Tracks, sizes: &[f64], seed: u64) -> Entered {
    let openings = of.closed.openings.iter();
    let inlets: Vec<Inlet> = openings
        .map(|o| Inlet {
            opening: &o.plane,
            // All but an open end are made to pass it evenly (`conditions/ends.rs`).
            even: !matches!(of.case.ends[o.end].passes, Passes::Open(_)),
        })
        .collect();
    let radii: Vec<f64> = sizes.iter().map(|d| 0.5 * d * MICRO).collect();
    tracks.entering(&inlets, &radii, seed)
}

/// Places before the bodies, seen along the stream, and the area each stands for.
pub(super) fn before(of: &FlowRoom, velocity: DVec3, count: usize) -> (Vec<DVec3>, f64) {
    let Some(way) = velocity.try_normalize() else {
        return (Vec::new(), 0.0);
    };
    let (low, high) = of.walls.bounds();
    let (middle, size) = (0.5 * (low + high), high - low);
    let (u, v) = way.any_orthonormal_pair();
    // Half the box of the bodies as seen, a little wider.
    let half = |d: DVec3| 0.55 * size.dot(d.abs());
    let (a, b) = (half(u), half(v));
    let from = middle - way * (0.5 * size.dot(way.abs()) + size.max_element());
    let along = ((count as f64 * a / b).sqrt().round() as usize).max(1);
    let rows = count.div_ceil(along).max(1);
    let at = |i: usize, n: usize| 2.0 * (i as f64 + 0.5) / n as f64 - 1.0;
    let places = (0..rows)
        .flat_map(|j| (0..along).map(move |i| (i, j)))
        .map(|(i, j)| from + u * a * at(i, along) + v * b * at(j, rows))
        .collect();
    (places, 4.0 * a * b / (along * rows) as f64)
}
