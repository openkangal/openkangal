// SPDX-License-Identifier: AGPL-3.0-or-later
//! The throat: the narrowest place between two neighbouring blades, where a
//! gas chokes first.

use super::{local, over_span, SPANS};
use crate::wheel::{nearest, side, Wheel};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throat {
    /// Of all passages, mm².
    pub area: f64,
    /// Where along the blade it lies half way up.
    pub way: f64,
    /// The radius whose square is the mean over it, mm.
    pub radius: f64,
}

/// The opening at a span and its way along the blade.
fn opening(wheel: &Wheel, s: f64) -> Option<[f64; 2]> {
    let row = &wheel.rows[0];
    let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, TAU / row.count as f64)?;
    let there: Vec<DVec3> = side(&row.skin, -1.0, s)
        .into_iter()
        .map(|p| turn.point(p))
        .collect();
    // Between two full blades: behind the start of a splitter the passage is
    // another one.
    let last = wheel.rows.get(1);
    let last = last.map_or(1.0, |r| r.skin.shape().camber.start());
    let here = side(&row.skin, 1.0, s);
    let step = 1.0 / (here.len() - 1) as f64;
    let across = here.iter().enumerate().filter_map(|(k, &p)| {
        let way = k as f64 * step;
        let (q, inside) = nearest(p, &there);
        (inside && way <= last).then(|| [p.distance(q), way])
    });
    across.min_by(|a, b| a[0].total_cmp(&b[0]))
}

/// The throat of the wheel; `None` where neighbours do not overlap.
pub fn throat(wheel: &Wheel) -> Option<Throat> {
    let at = |k: usize| opening(wheel, k as f64 / SPANS as f64);
    let openings: Option<Vec<[f64; 2]>> = (0..=SPANS).map(at).collect();
    let openings = openings?;
    let place = |s: f64| openings[(s * SPANS as f64).round() as usize];
    let height = |s: f64| local(wheel, place(s)[1], s).height;
    let area = over_span(|s| place(s)[0] * height(s));
    let radius = |s: f64| local(wheel, place(s)[1], s).r;
    let squares = over_span(|s| place(s)[0] * height(s) * radius(s).powi(2));
    Some(Throat {
        area: area * wheel.rows[0].count as f64,
        way: place(0.5)[1],
        radius: (squares / area).sqrt(),
    })
}
