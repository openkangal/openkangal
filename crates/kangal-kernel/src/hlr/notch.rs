// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures with a quarter or a half cut away (docs/design/drawing-parts.md,
//! "Quarter and half cut"): all material on the outer side of one plane, or
//! of two that are square to each other, goes, and the cut faces are hatched
//! each in its own plane.

use super::cut::{face_loops, reach};
use super::{check, cut_source, project_ids, HlrError, HlrOptions, ProjectedEdge, ViewFrame};
use crate::boolean::{subtract, BooleanResult};
use crate::brep::Solid;
use crate::geom::Frame;
use crate::primitive::make_box;
use glam::{DVec2, DVec3};

/// What is taken away: all that lies from `at` towards `x`, and with `y` also
/// towards that. Both unit, square to each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    pub at: DVec3,
    pub x: DVec3,
    pub y: Option<DVec3>,
}

/// A view with a notch.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Notched {
    pub edges: Vec<ProjectedEdge>,
    /// The cut faces, as those of a [`super::Section`].
    pub faces: Vec<Vec<Vec<DVec2>>>,
    pub owners: Vec<usize>,
    /// For each of `faces` the direction of its hatching, radians in the view
    /// plane: the longer diagonal of a square in its plane.
    pub tilts: Vec<f64>,
}

impl Notch {
    /// The planes that cut: the normal of each and another direction in it.
    fn planes(&self) -> Vec<(DVec3, DVec3)> {
        match self.y {
            Some(y) => vec![(self.x, y), (y, self.x)],
            None => vec![(self.x, self.x.any_orthonormal_vector())],
        }
    }

    /// A box holding all of `solid` that goes.
    fn cutter(&self, solid: &Solid) -> Option<Solid> {
        let size = reach(solid, self.at);
        let y = self.y.unwrap_or_else(|| self.x.any_orthonormal_vector());
        let z = self.x.cross(y);
        let back = if self.y.is_some() { 0.0 } else { size };
        let f = Frame::new(self.at - y * back - z * size, z, self.x)?;
        make_box(&f, size, size + back, 2.0 * size).ok()
    }
}

/// The direction in the view plane of the longer diagonal of the square that
/// `a` and `b` span.
fn diagonal(frame: &ViewFrame, a: DVec3, b: DVec3) -> f64 {
    let flat = |d: DVec3| DVec2::new(d.dot(frame.x), d.dot(frame.y));
    let (p, q) = (flat(a + b), flat(a - b));
    let long = if q.length() > p.length() { q } else { p };
    let angle = long.y.atan2(long.x);
    // The same line, between -90 and 90 degrees.
    if angle > std::f64::consts::FRAC_PI_2 {
        angle - std::f64::consts::PI
    } else if angle <= -std::f64::consts::FRAC_PI_2 {
        angle + std::f64::consts::PI
    } else {
        angle
    }
}

/// Projects `solids` without what `notch` takes away; those of `whole` keep
/// all of theirs. The edges of a solid that was cut are numbered as those of
/// cut 1 ([`cut_source`]). The directions a square is drawn along in a cut
/// plane are `up` and the other one.
pub fn notched(
    solids: &[&Solid],
    frame: &ViewFrame,
    opts: &HlrOptions,
    whole: &[usize],
    notch: &Notch,
) -> Result<Notched, HlrError> {
    check(frame)?;
    let mut out = Notched::default();
    let (mut rest, mut ids, mut is_cut) = (Vec::new(), Vec::new(), vec![false; solids.len()]);
    let planes = notch.planes();
    for (i, s) in solids.iter().enumerate() {
        if whole.contains(&i) {
            rest.push((*s).clone());
            ids.push(i);
            continue;
        }
        let cutter = notch.cutter(s).ok_or(HlrError::Cut(i))?;
        let (left, history) = match subtract(s, &cutter) {
            Ok(BooleanResult::Empty) => continue,
            Ok(BooleanResult::Solid { solid, history }) => (solid, history),
            Err(_) => return Err(HlrError::Cut(i)),
        };
        for (normal, along) in &planes {
            let faces = face_loops(&left, &history, frame, |pl| {
                pl.normal().dot(*normal).abs() > 1.0 - 1e-9
                    && (pl.origin - notch.at).dot(*normal).abs() < 1e-6
            });
            let tilt = diagonal(frame, *along, normal.cross(*along));
            for f in faces {
                out.faces.push(f);
                out.owners.push(i);
                out.tilts.push(tilt);
                is_cut[i] = true;
            }
        }
        rest.push(left);
        ids.push(i);
    }
    let refs: Vec<&Solid> = rest.iter().collect();
    out.edges = project_ids(&refs, &ids, frame, opts)?;
    for e in &mut out.edges {
        if let Some((s, n)) = e.source.filter(|(s, _)| is_cut[*s]) {
            e.source = Some((s, cut_source(1, n)));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw2d::signed_area;
    use crate::primitive::make_cylinder;

    #[test]
    fn a_quarter_out_of_a_bush_leaves_two_faces() {
        // 60 across, 40 high, bore 20, seen from the front, right and above.
        let f = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::new(0.6, 0.8, 0.0)).unwrap();
        let below = Frame::new(DVec3::new(0.0, 0.0, -1.0), DVec3::Z, DVec3::Y).unwrap();
        let round = make_cylinder(&f, 30.0, 40.0).unwrap();
        let bore = make_cylinder(&below, 10.0, 42.0).unwrap();
        let BooleanResult::Solid { solid, .. } = subtract(&round, &bore).unwrap() else {
            panic!("a bush")
        };
        let e = DVec3::new(1.0, -1.0, 1.0).normalize();
        let x = DVec3::Z.cross(e).normalize();
        let view = ViewFrame {
            origin: DVec3::ZERO,
            x,
            y: e.cross(x),
        };
        let notch = Notch {
            at: DVec3::ZERO,
            x: DVec3::X,
            y: Some(DVec3::NEG_Y),
        };
        let v = notched(&[&solid], &view, &HlrOptions::default(), &[], &notch).unwrap();
        assert_eq!(v.faces.len(), 2);
        for face in &v.faces {
            let area: f64 = face.iter().map(|l| signed_area(l)).sum();
            // 20 x 40, seen at 1 / sqrt 3.
            assert!((area - 800.0 / 3f64.sqrt()).abs() < 1e-6, "{area}");
        }
        let mut tilts: Vec<f64> = v.tilts.iter().map(|t| t.to_degrees()).collect();
        tilts.sort_by(f64::total_cmp);
        assert!((tilts[0] + 60.0).abs() < 1e-9 && (tilts[1] - 60.0).abs() < 1e-9);
        // Three quarters are left: 75398.2237 mm3.
        let cutter = notch.cutter(&solid).unwrap();
        let BooleanResult::Solid { solid: left, .. } = subtract(&solid, &cutter).unwrap() else {
            panic!("three quarters")
        };
        let volume = crate::measure::solid_properties(&left).unwrap().volume;
        assert!((volume - 75398.2237).abs() < 1e-3, "{volume}");
        // Left whole, nothing is cut.
        let v = notched(&[&solid], &view, &HlrOptions::default(), &[0], &notch).unwrap();
        assert!(v.faces.is_empty());
    }
}
