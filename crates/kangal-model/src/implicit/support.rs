// SPDX-License-Identifier: AGPL-3.0-or-later
//! How supports for the printer were made (docs/design/additive.md, "Supports
//! as a feature"): kept beside their grid, so that they can be opened again,
//! changed, and made anew on a part that has changed since. Making them takes
//! long, so an update does not do it by itself; it says that they are old.

use super::ImplicitBody;
use crate::body::Failure;
use crate::doc::FeatureId;
use crate::naming::FaceName;
use kangal_kernel::brep::Solid;
use kangal_kernel::extents::extents;
use serde::{Deserialize, Serialize};

/// What supports are made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupportForm {
    #[default]
    Walls,
    Trees,
    Lattice,
}

/// A place on a face: in the parameters of its surface, so that it stays on
/// the face when that one grows, and a radius in mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupportSpot {
    pub at: [f64; 2],
    pub radius: f64,
}

/// Supports put on a face, or taken from it, by hand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupportMark {
    pub add: bool,
    pub face: FaceName,
    /// `None`: the whole face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot: Option<SupportSpot>,
}

/// Lengths in mm, angles in radians.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupportRecipe {
    /// What they hold up.
    pub body: FeatureId,
    /// The way up in the part, unit length.
    pub up: [f64; 3],
    pub form: SupportForm,
    /// What is flatter than this from the horizontal is held.
    pub angle: f64,
    pub pitch: f64,
    pub thick: f64,
    pub neck: f64,
    pub neck_height: f64,
    /// Beside the part.
    pub gap: f64,
    /// Free above and below them, as asked; whole layers of `layer` are left.
    #[serde(default)]
    pub above: f64,
    #[serde(default)]
    pub below: f64,
    #[serde(default)]
    pub layer: f64,
    #[serde(default)]
    pub plate_only: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_free: Vec<FaceName>,
    /// The last one on a place decides.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<SupportMark>,
    /// What the body was like when they were made ([`body_marks`]).
    pub made_for: Vec<f64>,
}

/// Numbers that change with the shape or the place of a solid: how many faces
/// and corners, the sums of the corners and of their squares, the box round it
/// and the lengths between the ends of its edges.
pub fn body_marks(solid: &Solid) -> Vec<f64> {
    let mut out = vec![solid.faces.len() as f64, solid.vertices.len() as f64];
    let sum: glam::DVec3 = solid.vertices.iter().copied().sum();
    out.extend(sum.to_array());
    out.push(solid.vertices.iter().map(|v| v.length_squared()).sum());
    if let Some(all) = extents(solid) {
        let (lo, hi) = all.corners();
        out.extend(lo.to_array());
        out.extend(hi.to_array());
    }
    let middle = |e: &kangal_kernel::brep::Edge| e.eval(0.5 * (e.t0 + e.t1));
    out.push(solid.edges.iter().map(|e| middle(e).length_squared()).sum());
    out
}

impl SupportRecipe {
    /// Is `solid` still what they were made for?
    pub fn fits(&self, solid: &Solid) -> bool {
        let now = body_marks(solid);
        let same = |(a, b): (&f64, &f64)| (a - b).abs() <= 1e-6 * (1.0 + a.abs().max(b.abs()));
        now.len() == self.made_for.len() && now.iter().zip(&self.made_for).all(same)
    }
}

impl ImplicitBody {
    /// The warning of supports whose part has changed; `solid`: what the part
    /// is now.
    pub(super) fn support_note(&self, solid: Option<&Solid>) -> Option<Failure> {
        let recipe = self.support.as_ref()?;
        match solid {
            Some(solid) if recipe.fits(solid) => None,
            _ => Some("warn_sup_old".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::make_box;

    fn recipe(solid: &Solid) -> SupportRecipe {
        SupportRecipe {
            body: FeatureId(1),
            up: [0.0, 0.0, 1.0],
            form: SupportForm::Trees,
            angle: 0.8,
            pitch: 3.0,
            thick: 0.6,
            neck: 0.5,
            neck_height: 0.8,
            gap: 0.4,
            above: 0.0,
            below: 0.0,
            layer: 0.0,
            plate_only: false,
            keep_free: Vec::new(),
            marks: Vec::new(),
            made_for: body_marks(solid),
        }
    }

    #[test]
    fn supports_know_the_part_they_were_made_for() {
        let of = |a| make_box(&Frame::WORLD, a, 20.0, 10.0).expect("a box");
        let own = recipe(&of(30.0));
        assert!(own.fits(&of(30.0)));
        assert!(!own.fits(&of(30.01)));
        let text = serde_json::to_string(&own).expect("it can be written");
        assert!(!text.contains("marks"), "nothing by hand is not written");
        let back: SupportRecipe = serde_json::from_str(&text).expect("it can be read");
        assert_eq!(back, own);
    }
}
