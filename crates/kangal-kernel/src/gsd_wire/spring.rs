// SPDX-License-Identifier: AGPL-3.0-or-later
//! A coil of several parts (docs/design/surface-options.md §24): each with its
//! turns and a pitch that goes over from one value to another, on a radius that
//! may change with the height.

use super::GsdWireError;
use crate::bspline::{join_chain, BsplineCurve, Interpolation};
use crate::tol;
use glam::DVec3;
use std::f64::consts::TAU;

/// Points a turn is laid through.
const PER_TURN: f64 = 48.0;
const MOST: usize = 20_000;

/// Some turns whose pitch goes from `from` to `to` by a smooth step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoilPart {
    pub turns: f64,
    pub from: f64,
    pub to: f64,
}

impl CoilPart {
    /// Height at the share `x` of the turns.
    fn height(&self, x: f64) -> f64 {
        self.turns * (self.from * x + (self.to - self.from) * (x.powi(3) - 0.5 * x.powi(4)))
    }

    fn pitch(&self, x: f64) -> f64 {
        self.from + (self.to - self.from) * x * x * (3.0 - 2.0 * x)
    }
}

/// How high a coil of these parts rises.
pub fn rise(parts: &[CoilPart]) -> f64 {
    parts.iter().map(|p| p.height(1.0)).sum()
}

/// The coil about the axis through `at` along `up` (unit), from the angle 0 at
/// `x` towards `y` (unit, square to `up`); `radius` is that at a height above
/// `at`. Where two parts meet with different pitches the coil has a corner.
pub fn coil(
    [at, up, x, y]: [DVec3; 4],
    start: f64,
    parts: &[CoilPart],
    radius: &dyn Fn(f64) -> Option<f64>,
) -> Result<BsplineCurve, GsdWireError> {
    if parts.is_empty() {
        return Err(GsdWireError::Empty);
    }
    let good = |v: f64| v.is_finite() && v > tol::LINEAR;
    if parts
        .iter()
        .any(|p| !(good(p.turns) && good(p.from) && good(p.to)))
    {
        return Err(GsdWireError::BadValue("coil part"));
    }
    let r_at = |z: f64| {
        radius(z)
            .filter(|r| good(*r))
            .ok_or(GsdWireError::BadValue("coil radius"))
    };
    let top = rise(parts);
    let (mut turned, mut below) = (0.0, 0.0);
    let mut pieces = Vec::new();
    let mut breaks = vec![0.0];
    for part in parts {
        let place = |s: f64| -> Result<DVec3, GsdWireError> {
            let a = start + TAU * (turned + part.turns * s);
            let z = below + part.height(s);
            Ok(at + up * z + (x * a.cos() + y * a.sin()) * r_at(z.min(top))?)
        };
        let along = |s: f64| -> Result<DVec3, GsdWireError> {
            let a = start + TAU * (turned + part.turns * s);
            let z = below + part.height(s);
            let climb = part.turns * part.pitch(s);
            let e = 1e-4 * top;
            let (lo, hi) = ((z - e).max(0.0), (z + e).min(top));
            let widens = (r_at(hi)? - r_at(lo)?) / (hi - lo) * climb;
            let out = x * a.cos() + y * a.sin();
            let round = y * a.cos() - x * a.sin();
            Ok(up * climb + out * widens + round * (r_at(z.min(top))? * TAU * part.turns))
        };
        let n = ((part.turns * PER_TURN).ceil() as usize).clamp(8, MOST);
        let points = (0..=n)
            .map(|k| place(k as f64 / n as f64))
            .collect::<Result<Vec<_>, _>>()?;
        let options = Interpolation {
            start_tangent: Some(along(0.0)?),
            end_tangent: Some(along(1.0)?),
            ..Interpolation::default()
        };
        let made = BsplineCurve::interpolate(&points, &options)
            .map_err(|e| GsdWireError::Fit(e.to_string()))?;
        breaks.push(breaks[breaks.len() - 1] + made.length());
        pieces.push(made);
        turned += part.turns;
        below += part.height(1.0);
    }
    if pieces.len() == 1 {
        return Ok(pieces.swap_remove(0));
    }
    join_chain(&pieces, &breaks, 1e-6).map_err(|e| GsdWireError::Fit(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: [DVec3; 4] = [DVec3::ZERO, DVec3::Z, DVec3::X, DVec3::Y];

    fn part(turns: f64, from: f64, to: f64) -> CoilPart {
        CoilPart { turns, from, to }
    }

    #[test]
    fn a_pressure_spring_has_its_wire_length() {
        // One turn at rest at each end, soft passages, six that work.
        let parts = [
            part(1.0, 2.0, 2.0),
            part(0.5, 2.0, 10.0),
            part(6.0, 10.0, 10.0),
            part(0.5, 10.0, 2.0),
            part(1.0, 2.0, 2.0),
        ];
        assert!((rise(&parts) - 70.0).abs() < 1e-12);
        let c = coil(FRAME, 0.0, &parts, &|_| Some(10.0)).unwrap();
        assert!((c.length() - 570.641905).abs() < 1e-3, "{}", c.length());
        assert!((c.end().z - 70.0).abs() < 1e-9);
    }

    #[test]
    fn a_barrel_spring_follows_its_profile() {
        let bulge = |z: f64| Some(10.0 + 4.0 * (1.0 - ((z - 20.0) / 20.0).powi(2)));
        let c = coil(FRAME, 0.0, &[part(8.0, 5.0, 5.0)], &bulge).unwrap();
        assert!((c.length() - 638.0369).abs() < 0.01, "{}", c.length());
        let [a, b] = c.domain();
        for k in 0..=200 {
            let p = c.eval(a + (b - a) * f64::from(k) / 200.0);
            assert!((p.x.hypot(p.y) - bulge(p.z).unwrap()).abs() < 1e-3);
        }
        assert!(coil(FRAME, 0.0, &[part(8.0, 5.0, 5.0)], &|_| None).is_err());
        assert!(coil(FRAME, 0.0, &[part(8.0, 0.0, 5.0)], &bulge).is_err());
    }
}
