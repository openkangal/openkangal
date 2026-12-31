// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rings of ordered elements round holes: so many round, each ring wider than the
//! one inside it so that its elements stay nearly square.
//!
//! In a swept part they are true rings of bricks (`sweep/ringed.rs`). Elsewhere they
//! become layers along the wall of the hole ([`crate::Layers`]) with the same radii, and
//! divisions of its rims.
//!
//! Design: `docs/design/mesh-rings.md`.

use crate::{Bias, EdgeDivisions, Layers, MeshError, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::{Edge, FaceId, Solid};
use kangal_geom::curve::Curve;
use kangal_geom::surface::{Cylinder, Surface};
use std::f64::consts::TAU;

/// Rings of elements round the holes whose walls are `faces`.
#[derive(Clone, Debug, PartialEq)]
pub struct Rings {
    pub faces: Vec<FaceId>,
    /// Elements round the hole.
    pub around: usize,
    /// From the rim outwards, mm; `None`: as wide as the radius.
    pub width: Option<f64>,
    /// How many; `None`: so many that the elements are nearly square.
    pub count: Option<usize>,
}

impl Rings {
    pub const AROUND_LIMITS: [usize; 2] = [8, 360];

    /// The radii of the rings of a hole, that of the hole first: each the same number of
    /// times as large as the one before.
    pub fn radii(&self, hole: f64) -> Vec<f64> {
        let turn = TAU / self.around as f64;
        // A square between two circles: as wide as its middle is long.
        let square = (2.0 + turn) / (2.0 - turn);
        let whole = (hole + self.width.unwrap_or(hole)) / hole;
        let usual = || (whole.ln() / square.ln()).round() as usize;
        let count = self.count.unwrap_or_else(usual).clamp(1, Layers::MOST);
        let growth = whole.powf(1.0 / count as f64);
        (0..=count).map(|k| hole * growth.powi(k as i32)).collect()
    }

    pub(crate) fn check(&self, solid: &Solid) -> Result<(), MeshError> {
        let bad = |what: &str| Err(MeshError::BadInput(what.into()));
        let [least, most] = Self::AROUND_LIMITS;
        if !(least..=most).contains(&self.around) {
            return bad("rings have 8 to 360 elements round the hole");
        }
        if self.width.is_some_and(|w| !(w > 0.0 && w.is_finite())) {
            return bad("the width of the rings must be positive");
        }
        if self.count.is_some_and(|n| !(1..=Layers::MOST).contains(&n)) {
            return bad("there are 1 to 30 rings round a hole");
        }
        if !self.faces.iter().all(|f| hole(solid, *f).is_some()) {
            return bad("rings stand round a cylindrical hole: choose its wall");
        }
        Ok(())
    }
}

/// The cylinder of face `f` when the material is outside of it.
pub(crate) fn hole(solid: &Solid, f: FaceId) -> Option<&Cylinder> {
    let face = solid.faces.get(f)?;
    let Surface::Cylinder(c) = &face.surface else {
        return None;
    };
    let edge = &solid.edges[face.loops.first()?.first()?.edge];
    let at = edge.eval(0.5 * (edge.t0 + edge.t1));
    let from = at - c.frame.origin;
    let out = from - c.frame.z * from.dot(c.frame.z);
    (face.normal(face.surface.project(at)).dot(out) < 0.0).then_some(c)
}

/// The elements on `edge`, when it is a piece of a circle round the axis of `c`.
pub(crate) fn on_edge(edge: &Edge, c: &Cylinder, around: usize) -> Option<usize> {
    let Curve::Circle(own) = &edge.curve else {
        return None;
    };
    let from = own.center - c.frame.origin;
    let off = (from - c.frame.z * from.dot(c.frame.z)).length();
    let near = 1e-6 * c.radius;
    let same = off <= near && (own.radius - c.radius).abs() <= near;
    let part = (edge.t1 - edge.t0) / TAU;
    same.then(|| ((around as f64 * part).round() as usize).max(1))
}

/// `opts` with the rings as layers and divisions, for a mesh of tetrahedra.
pub(crate) fn as_layers(solid: &Solid, opts: &MeshOptions) -> Result<MeshOptions, MeshError> {
    let mut out = opts.clone();
    out.rings.clear();
    for rings in &opts.rings {
        rings.check(solid)?;
        for &f in &rings.faces {
            let Some(c) = hole(solid, f) else { continue };
            let radii = rings.radii(c.radius);
            out.layers.push(Layers {
                faces: vec![f],
                first: radii[1] - radii[0],
                growth: radii[1] / radii[0],
                count: radii.len() - 1,
            });
            for side in solid.faces[f].loops.iter().flatten() {
                let count = on_edge(&solid.edges[side.edge], c, rings.around);
                out.divisions.extend(count.map(|count| EdgeDivisions {
                    edge: side.edge,
                    count,
                    bias: Bias::Even,
                }));
            }
        }
    }
    Ok(out)
}

/// The part of `p - through` square to `along`.
pub(crate) fn arm(p: DVec3, through: DVec3, along: DVec3) -> DVec3 {
    let from = p - through;
    from - along * from.dot(along)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 24 round and as wide as the radius: `q = 1.30`, and ln 2 / ln q is 2.6 rings.
    #[test]
    fn rings_have_square_elements() {
        let mut rings = Rings {
            faces: Vec::new(),
            around: 24,
            width: None,
            count: None,
        };
        let radii = rings.radii(10.0);
        assert_eq!(radii.len(), 4);
        assert!((radii[3] - 20.0).abs() < 1e-12);
        for r in radii.windows(2) {
            let [wide, long] = [r[1] - r[0], TAU / 24.0 * 0.5 * (r[0] + r[1])];
            assert!((0.8..1.25).contains(&(wide / long)), "{wide} by {long}");
        }
        (rings.width, rings.count) = (Some(5.0), Some(2));
        let radii = rings.radii(10.0);
        assert!((radii[1] - 150f64.sqrt()).abs() < 1e-12, "{radii:?}");
    }
}
