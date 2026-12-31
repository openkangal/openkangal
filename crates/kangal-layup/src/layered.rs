// SPDX-License-Identifier: AGPL-3.0-or-later
//! A free-form skin parted where the laminate changes (docs/design/composites.md,
//! "On surfaces"): cells that share their borders, each with the plies over it.
//! The body of the plies and the thickness map are both read from it.
//!
//! On planes, cylinders and other exact surfaces the areas are made one by one
//! and united: there the walls of two slabs coincide exactly, and contours that
//! follow the parameters give faces without a fitted edge.

use crate::area::Area;
use crate::error::LayupError;
use crate::fence;
use crate::sample::Laid;
use crate::skin::Skin;
use glam::DVec3;
use kangal_kernel::boolean::cells::inner_point;
use kangal_kernel::brep::Solid;
use kangal_kernel::stepped::stepped;
use kangal_kernel::surface::Surface;
use kangal_kernel::surface_solid::ThickenError;

/// Is a face of the skin fitted, so that what is laid off it is as well?
pub(crate) fn is_free_form(skin: &Skin) -> bool {
    let fitted = |s: &Surface| {
        matches!(
            s,
            Surface::Bspline(_) | Surface::Sweep(_) | Surface::Extrusion(_)
        )
    };
    skin.sheet().faces.iter().any(|f| fitted(&f.surface))
}

/// The cells with the same areas over them.
pub(crate) struct Part {
    pub over: Vec<usize>,
    pub faces: Vec<usize>,
    pub height: f64,
    /// A place in it.
    pub at: DVec3,
}

pub(crate) struct Layered {
    pub sheet: Solid,
    pub parts: Vec<Part>,
}

impl Layered {
    /// `areas`: the distinct ones of the plies.
    pub fn new(laid: &Laid, areas: &[&Area]) -> Result<Layered, LayupError> {
        let sheet = fence::cells(laid.skin, areas)?;
        let mut parts: Vec<Part> = Vec::new();
        for f in 0..sheet.faces.len() {
            let unclear = || LayupError::Body("a part of the surface cannot be read".into());
            let spot = laid
                .skin
                .at(inner_point(&sheet, f).ok_or_else(unclear)?, None);
            let over: Vec<usize> = (0..areas.len())
                .filter(|n| areas[*n].contains(spot.point, spot.normal))
                .collect();
            let height = laid.sample_at(spot)?.thickness();
            match parts.iter_mut().find(|p| p.over == over) {
                Some(known) => {
                    known.faces.push(f);
                    known.height = known.height.min(height);
                }
                None => parts.push(Part {
                    over,
                    faces: vec![f],
                    height,
                    at: spot.point,
                }),
            }
        }
        Ok(Layered { sheet, parts })
    }

    /// The body of the plies.
    pub fn solid(&self) -> Result<Solid, ThickenError> {
        let mut heights = vec![0.0; self.sheet.faces.len()];
        for part in &self.parts {
            for f in &part.faces {
                heights[*f] = part.height;
            }
        }
        stepped(&self.sheet, &heights)
    }
}
