// SPDX-License-Identifier: AGPL-3.0-or-later
//! The core between the plies on both sides of a solid.

use super::cover::{Band, Ground, Part};
use super::heights::Heights;
use super::Core;
use crate::error::LayupError;
use crate::skin::{Skin, Spot};
use crate::solid::{facing, sheet, Body};
use glam::DVec3;
use kangal_kernel::boolean::{intersect, BooleanResult};
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::check_solid;
use kangal_kernel::solid_distance::SolidDistance;
use kangal_kernel::surface_solid::thicken;
use kangal_kernel::thickness::{thickness, ThicknessSpec};
use kangal_kernel::unite_all::unite_all;
use std::collections::BTreeSet;

/// The slab the core is cut out with stands this much higher than the solid, mm.
const OVER: f64 = 1.0;

/// Where the solid is high enough. `skins`: thickness of the plies under the
/// core and over it.
pub(super) fn found(
    ground: &Ground,
    band: &Band,
    [under, over]: [f64; 2],
    least: f64,
) -> Result<Option<Core>, LayupError> {
    let cover = ground.cover(band)?;
    let parts: Vec<Part> = (cover.parts.into_iter())
        .filter(|p| p.width() >= least)
        .collect();
    if parts.is_empty() {
        return Ok(None);
    }
    let cells = || parts.iter().flat_map(|p| p.cells.iter().flatten());
    let top = cells().map(|c| c.height).fold(0.0, f64::max);
    let mut volume = 0.0;
    for part in &parts {
        // The normals must not meet up to the far side.
        part.size_at(under, top)?;
        volume += part
            .cells
            .iter()
            .map(|c| prism(c, under, over))
            .sum::<f64>();
    }
    Ok(Some(Core {
        areas: parts.into_iter().map(|p| p.area).collect(),
        volume,
        under,
        top,
    }))
}

/// Between the two sides over a triangle: exact where they are flat.
fn prism(cell: &[super::cover::Corner; 3], under: f64, over: f64) -> f64 {
    let low = cell.map(|c| c.point + c.normal * under);
    let high = cell.map(|c| c.point + c.normal * (c.height - over));
    // The six corners as three tetrahedra.
    let four = |a: DVec3, b: DVec3, c: DVec3, d: DVec3| (b - a).cross(c - a).dot(d - a) / 6.0;
    four(low[0], low[1], low[2], high[2])
        + four(low[0], low[1], high[2], high[1])
        + four(low[0], high[1], high[2], high[0])
}

/// The faces of the solid the plies under the core and over it lie on.
fn faces(skin: &Skin, asked: &SolidDistance, areas: &[Solid]) -> [BTreeSet<FaceId>; 2] {
    let heights = Heights { solid: asked, skin };
    let mut out = [BTreeSet::new(), BTreeSet::new()];
    for sheet in areas {
        for t in &kangal_kernel::tess::tessellate(sheet).tris {
            let middle = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
            // Near the corners as well: a face may be seen from there alone.
            let places = t.p.iter().map(|p| p.lerp(middle, 0.05)).chain([middle]);
            for p in places {
                let spot: Spot = skin.at(p, None);
                if let Some([start, far]) = heights.ends(&spot) {
                    out[0].insert(start);
                    out[1].insert(far);
                }
            }
        }
    }
    out
}

/// The core as a body: the solid moved in by the plies on both sides, as far as
/// the core goes. Its edge is a wall. `over`: thickness of the plies on the far
/// side.
pub fn body(skin: &Skin, solid: &Solid, core: &Core, over: f64) -> Result<Body, LayupError> {
    let failed = |e: String| LayupError::Body(format!("the core: {e}"));
    let asked = SolidDistance::new(solid).map_err(|e| failed(e.to_string()))?;
    let sheets = (core.areas.iter().map(|a| sheet(skin, a))).collect::<Result<Vec<_>, _>>()?;
    let [start, far] = faces(skin, &asked, &sheets);
    if start.intersection(&far).next().is_some() {
        return Err(failed(
            "one face of the solid is on both of its sides".into(),
        ));
    }
    let mut spec = ThicknessSpec::new();
    for (own, by) in [(&start, core.under), (&far, over)] {
        if by > 0.0 {
            for f in own {
                spec = spec.with_face(*f, -by);
            }
        }
    }
    let inner = match spec.faces.is_empty() {
        true => solid.clone(),
        false => {
            thickness(solid, &spec)
                .map_err(|e| failed(e.to_string()))?
                .solid
        }
    };
    let mut parts = Vec::new();
    for own in &sheets {
        let slab = thicken(own, core.top + OVER, 0.0).map_err(|e| failed(e.to_string()))?;
        match intersect(&inner, &slab.solid).map_err(|e| failed(e.to_string()))? {
            BooleanResult::Solid { solid, .. } => parts.push(solid),
            BooleanResult::Empty => return Err(failed("nothing of it is left".into())),
        }
    }
    let made = match parts.len() {
        1 => parts.swap_remove(0),
        _ => unite_all(&parts.iter().collect::<Vec<_>>()).map_err(|e| failed(e.to_string()))?,
    };
    check_solid(&made).map_err(|d| failed(format!("{} defects", d.len())))?;
    let towards = |along: f64| -> Vec<usize> {
        let faces = 0..made.faces.len();
        faces
            .filter(|f| along * facing(skin, &made, *f) > 0.5)
            .collect()
    };
    let (top, bottom) = (towards(1.0), towards(-1.0));
    Ok(Body {
        solid: made,
        top,
        bottom,
    })
}
