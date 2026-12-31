// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether the blades find their place, seen at once from their skins while
//! values change (docs/design/bladed-wheel.md, "While values change").
//!
//! Only what surely fails is said: a root fillet is counted with half its
//! radius, as the foot of a leaning blade reaches less far on one side. What
//! is close is left to [`super::build`], which lays the feet out exactly.

use super::{Outer, Row, Turned, Wheel, WheelError};
use crate::blade::{Skin, Station, Tail};
use glam::{DVec2, DVec3};
use kangal_kernel::transform::Transform;
use std::f64::consts::TAU;

/// Points along a side of a blade.
const ALONG: usize = 40;
/// The part of a fillet that counts.
const SURE: f64 = 0.5;

pub(super) fn check(wheel: &Wheel) -> Result<(), WheelError> {
    let ring = match &wheel.outer {
        Outer::Ring(ring) => Some((ring, 1.0)),
        Outer::Tip(_) => None,
    };
    let walls = [Some((&wheel.hub, 0.0)), ring];
    for (body, span) in walls.into_iter().flatten() {
        for row in &wheel.rows {
            on_wall(row, body, span, wheel.rim.is_some())?;
        }
        apart(&wheel.rows, body, span)?;
    }
    Ok(())
}

/// The feet of the row stay on their wall.
fn on_wall(row: &Row, body: &Turned, span: f64, cut: bool) -> Result<(), WheelError> {
    let skin = &row.skin;
    let line = &body.wall.line;
    let at = |station: Station| line.closest(meridian(skin.point(station, span)));
    let need = SURE * body.wall.fillet;
    if line.length(0.0, at(Station::Nose(0.0))) < need {
        return Err(WheelError::OverEdge);
    }
    let tail = matches!(skin.shape().tail, Tail::Nose(_));
    if !cut && tail && line.length(at(Station::Tail(0.0)), body.end) < need {
        return Err(WheelError::OverEdge);
    }
    Ok(())
}

/// Every blade leaves room for the next one.
fn apart(rows: &[Row], body: &Turned, span: f64) -> Result<(), WheelError> {
    let step = TAU / (rows[0].count * rows.len()) as f64;
    let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, step).expect("the axis");
    let need = SURE * 2.0 * body.wall.fillet;
    for (r, row) in rows.iter().enumerate() {
        let here = side(&row.skin, 1.0, span);
        let next = &rows[(r + 1) % rows.len()].skin;
        let there: Vec<DVec3> = side(next, -1.0, span)
            .into_iter()
            .map(|p| turn.point(p))
            .collect();
        for &p in &here {
            let (q, inside) = nearest(p, &there);
            // Beyond the ends of the other blade the angle says nothing.
            let ahead = p.truncate().perp_dot(q.truncate()) > 0.0;
            if (inside && !ahead) || p.distance(q) < need {
                return Err(WheelError::BladesTouch);
            }
        }
    }
    Ok(())
}

/// Points along one side at the span `span`, from the front to the back.
pub(crate) fn side(skin: &Skin, sign: f64, span: f64) -> Vec<DVec3> {
    let way = |k: usize| k as f64 / ALONG as f64;
    let at = |k: usize| skin.point(Station::Side { sign, way: way(k) }, span);
    (0..=ALONG).map(at).collect()
}

/// The point of the line through `points` closest to `p`, and whether it
/// lies between its ends.
pub(crate) fn nearest(p: DVec3, points: &[DVec3]) -> (DVec3, bool) {
    let last = points.len() - 2;
    let on = points.windows(2).enumerate().map(|(i, w)| {
        let d = w[1] - w[0];
        let t = (p - w[0]).dot(d) / d.length_squared().max(1e-30);
        let within = (i > 0 || t > 0.0) && (i < last || t < 1.0);
        (w[0] + d * t.clamp(0.0, 1.0), within)
    });
    on.min_by(|a, b| p.distance(a.0).total_cmp(&p.distance(b.0)))
        .unwrap_or((points[0], false))
}

fn meridian(p: DVec3) -> DVec2 {
    DVec2::new(p.truncate().length(), p.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{WheelKind, WheelSpec};
    use crate::wheel::draft;

    fn said(spec: &WheelSpec) -> Option<WheelError> {
        draft(&spec.wheel().unwrap()).err()
    }

    /// No wheel that can be built is refused while its values change.
    #[test]
    fn sound_wheels_pass() {
        for kind in WheelKind::ALL {
            assert_eq!(said(&WheelSpec::preset(kind)), None, "{kind:?}");
        }
    }

    #[test]
    fn what_surely_fails_is_said_at_once() {
        let spec = WheelSpec::preset(WheelKind::AxialTurbine);
        let short = WheelSpec {
            length: 9.6,
            ..spec.clone()
        };
        assert_eq!(said(&short), Some(WheelError::OverEdge));
        for blades in [90, 200] {
            let many = WheelSpec {
                blades,
                ..spec.clone()
            };
            assert_eq!(said(&many), Some(WheelError::BladesTouch), "{blades}");
        }
    }
}
