// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the shape of a wheel does to its flow, at once while it is drawn
//! (docs/design/bladed-wheel.md, "Checks beside the shape"): the area along
//! the passages, the throat, and at a duty the speeds on both sides of a
//! blade. Areas come from the geometry itself; the speeds are those of a flow
//! without losses that follows the blades.

mod speeds;
mod throat;

pub use speeds::{speeds, Speeds, Stream};
pub use throat::{throat, Throat};

use crate::blade::camber::Jet;
use crate::wheel::{Row, Wheel};
use glam::DVec2;
use std::f64::consts::TAU;

/// Spans of the integrals over the height of a blade; even.
const SPANS: usize = 8;

/// The ways along the blade the curves are drawn at.
pub const STATIONS: usize = 40;

/// The meridional parts of a point of the camber: radius, the unit direction
/// of the flow path and the height of a unit of span across it.
struct Local {
    r: f64,
    /// Of the way along the blade.
    along: f64,
    height: f64,
    /// Blade angle in the camber surface, positive with +Z.
    angle: f64,
}

impl Local {
    fn of(j: &Jet) -> Local {
        let r = j.p.truncate().length();
        let out = j.p.truncate() / r;
        let around = out.perp();
        let flat = |v: glam::DVec3| DVec2::new(v.truncate().dot(out), v.z);
        let (d, s) = (flat(j.dm), flat(j.ds));
        let along = d.length();
        Local {
            r,
            along,
            height: (d / along).perp_dot(s).abs(),
            angle: j.dm.truncate().dot(around).atan2(along),
        }
    }
}

/// Simpson's rule over the span.
fn over_span(f: impl Fn(f64) -> f64) -> f64 {
    let weight = |k: usize| match k {
        0 | SPANS => 1.0,
        k if k % 2 == 1 => 4.0,
        _ => 2.0,
    };
    let sum = (0..=SPANS).map(|k| weight(k) * f(k as f64 / SPANS as f64));
    sum.sum::<f64>() / (3.0 * SPANS as f64)
}

/// The way along the row's own blades at `m` of the full ones; a splitter
/// starts later.
fn own_way(row: &Row, m: f64) -> Option<f64> {
    let start = row.skin.shape().camber.start();
    (m >= start).then(|| (m - start) / (1.0 - start))
}

fn local(wheel: &Wheel, m: f64, s: f64) -> Local {
    Local::of(&wheel.rows[0].skin.shape().camber.at(m, s))
}

/// How many blades stand side by side at `m`.
fn blades_at(wheel: &Wheel, m: f64) -> usize {
    let there = wheel.rows.iter().filter(|r| own_way(r, m).is_some());
    there.map(|r| r.count).sum()
}

/// The part of the round the blades leave free at `l`, the place `(m, s)`,
/// across their direction, mm.
fn open(wheel: &Wheel, l: &Local, m: f64, s: f64) -> f64 {
    let taken = wheel.rows.iter().filter_map(|row| {
        let own = own_way(row, m)?;
        Some(2.0 * row.skin.shape().thickness.half(own, s) * row.count as f64)
    });
    (TAU * l.r * l.angle.cos() - taken.sum::<f64>()).max(0.0)
}

/// The area all passages offer at `m` across the blades, mm².
fn area(wheel: &Wheel, m: f64) -> f64 {
    over_span(|s| {
        let l = local(wheel, m, s);
        open(wheel, &l, m, s) * l.height
    })
}

/// That area, and the radius whose square is the mean over it, mm: a turning
/// wheel sees the flow through all of it as one at this radius.
fn area_and_middle(wheel: &Wheel, m: f64) -> [f64; 2] {
    let area = area(wheel, m);
    let squares = over_span(|s| {
        let l = local(wheel, m, s);
        open(wheel, &l, m, s) * l.height * l.r * l.r
    });
    let middle = if area > 0.0 {
        (squares / area).sqrt()
    } else {
        local(wheel, m, 0.5).r
    };
    [area, middle]
}

/// `[way, area]` along the blades from their front to their back edge.
pub fn areas(wheel: &Wheel) -> Vec<[f64; 2]> {
    let way = |k: usize| k as f64 / STATIONS as f64;
    (0..=STATIONS)
        .map(|k| [way(k), area(wheel, way(k))])
        .collect()
}

#[cfg(test)]
mod tests;
