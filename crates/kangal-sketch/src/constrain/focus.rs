// SPDX-License-Identifier: AGPL-3.0-or-later
//! A point kept at a focus of an ellipse (`ConstraintKind::Focus`,
//! docs/design/sketch-ellipse.md).

use super::model::Model;
use crate::sketch::{Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::{Kind, Numeric};
use std::sync::Arc;

/// From the centre to the focus `second` or the first: along the longer
/// semi-axis.
pub fn offset(major: DVec2, minor: f64, second: bool) -> DVec2 {
    let a = major.length();
    let u = major.normalize_or_zero();
    let along = if a >= minor { u } else { u.perp() };
    let f = (a * a - minor * minor).abs().sqrt();
    along * if second { -f } else { f }
}

/// The foci of an ellipse or elliptic arc, the first towards the end of
/// its longer semi-axis.
pub fn foci(curve: &SketchEntity) -> Option<[DVec2; 2]> {
    let SketchEntity::Ellipse {
        center,
        major,
        minor,
        ..
    } = *curve
    else {
        return None;
    };
    Some([false, true].map(|second| center + offset(major, minor, second)))
}

/// Is the focus nearest to `point` the second one?
pub(super) fn second(sketch: &Sketch, point: &Ref, ellipse: &Ref) -> Option<bool> {
    let p = sketch.point(point)?;
    let [f, g] = foci(&sketch.element(ellipse.element()?)?.curve)?;
    Some(p.distance(g) < p.distance(f))
}

pub(super) fn equations(m: &Model, point: &Ref, ellipse: &Ref, second: bool) -> Option<Vec<Kind>> {
    let p = m.point(point)?;
    let id = ellipse.element()?;
    m.ellipse_kind(id)?;
    let e = m.unknowns(id)?[..5].to_vec();
    Some(
        [p.0, p.1]
            .into_iter()
            .enumerate()
            .map(|(axis, own)| {
                // The ellipse's own centre is no focus: nothing twice here.
                let mut params = e.clone();
                params.push(own);
                let f = move |v: &[f64]| {
                    let c = DVec2::new(v[0], v[1]);
                    let at = c + offset(DVec2::new(v[2], v[3]) - c, v[4], second);
                    v[5] - at[axis]
                };
                Kind::Numeric {
                    params,
                    f: Numeric(Arc::new(f)),
                }
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foci_lie_on_the_longer_axis() {
        let at = |major, minor| {
            foci(&SketchEntity::Ellipse {
                center: DVec2::new(1.0, 2.0),
                major,
                minor,
                arc: None,
            })
            .unwrap()
        };
        let [f, g] = at(DVec2::new(5.0, 0.0), 3.0);
        assert!(f.distance(DVec2::new(5.0, 2.0)) < 1e-12);
        assert!(g.distance(DVec2::new(-3.0, 2.0)) < 1e-12);
        let [f, _] = at(DVec2::new(3.0, 0.0), 5.0);
        assert!(f.distance(DVec2::new(1.0, 6.0)) < 1e-12);
    }
}
