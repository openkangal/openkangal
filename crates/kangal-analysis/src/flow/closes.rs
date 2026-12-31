// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gaps of the bodies that a flow is not to run out through, and how small cells are where a
//! face bends (docs/design/flow-sections.md).

use super::case::{FlowCase, FluidPlace};
use super::compute::told;
use super::skins::Rows;
use super::{RoomError, PER_MM};
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Opening, Plugged, Walls};
use kangal_geom::brep::Solid;
use kangal_geom::tess::face_triangles;
use kangal_geom::uv::edge_samples;
use std::collections::HashMap;

/// Gaps up to a width are closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closes {
    /// mm.
    pub gap: f64,
    /// A place in the room the fluid has, mm.
    pub inner: DVec3,
}

/// Cells at a face that bends turn by no more than an angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bending {
    /// Degrees.
    pub angle: f64,
    /// None is made smaller than this for it, mm.
    pub least: f64,
}

/// Closed places that are told one by one.
const TOLD: usize = 6;

/// The walls with their gaps closed, and what was closed.
pub(super) fn plugged(
    case: &FlowCase,
    walls: Box<dyn Walls>,
    openings: &[Opening],
    face: u32,
    stopped: &dyn Fn() -> bool,
) -> Result<(Box<dyn Walls>, Vec<String>), AnalysisError> {
    let Some(c) = &case.cells.closes else {
        return Ok((walls, Vec::new()));
    };
    if case.place != FluidPlace::Inside {
        return Err(AnalysisError::Condition(
            "gaps are closed only where the fluid is in the hollow of bodies".into(),
        ));
    }
    if case.warmth.heating().is_some_and(|h| h.solid.is_some()) {
        return Err(AnalysisError::Condition(
            "a closed gap is no body heat could run through: close the gap in the part, or switch \
             the heat in the bodies off"
                .into(),
        ));
    }
    let own = (c.inner * PER_MM, c.gap * PER_MM);
    let own =
        Plugged::new(walls, openings, own, face, stopped).map_err(|e| told(RoomError::Flow(e)))?;
    let note = match own.closed.len() {
        0 => format!(
            "No gap up to {} mm leads out of the room of the fluid: nothing was closed",
            c.gap
        ),
        many => {
            let place = |g: &kangal_flow::ClosedGap| {
                let at = g.at / PER_MM;
                let area = g.area / (PER_MM * PER_MM);
                format!(
                    "({:.1}, {:.1}, {:.1}) mm, about {area:.2} mm²",
                    at.x, at.y, at.z
                )
            };
            let all: Vec<String> = own.closed.iter().take(TOLD).map(place).collect();
            format!(
                "Gaps up to {} mm were closed with walls, at places: {many}. {}{}. See that none of \
                 them is a passage that is wanted",
                c.gap,
                all.join("; "),
                if many > TOLD { "; and more" } else { "" }
            )
        }
    };
    Ok((Box::new(own), vec![note]))
}

/// By wall the largest cells its bending allows, m.
pub(super) fn by_bending(
    case: &FlowCase,
    rows: &Rows,
    segments: usize,
) -> Result<HashMap<u32, f64>, AnalysisError> {
    let mut out = HashMap::new();
    let Some(b) = &case.cells.bends else {
        return Ok(out);
    };
    if !(b.angle > 0.0 && b.angle <= 90.0 && b.least > 0.0) {
        return Err(AnalysisError::BadInput(
            "the size of cells where faces bend",
        ));
    }
    for (body, solid) in case.bodies.iter().enumerate() {
        for (face, radius) in radii(solid, segments)
            .map_err(told)?
            .into_iter()
            .enumerate()
        {
            let Some((wall, r)) = rows.wall(body, face).zip(radius) else {
                continue;
            };
            let size = 2.0 * r * (0.5 * b.angle.to_radians()).sin();
            out.insert(wall, size.max(b.least) * PER_MM);
        }
    }
    Ok(out)
}

/// The least radius each face bends with, mm, by the angles between its triangles; `None` for a
/// flat one.
fn radii(solid: &Solid, segments: usize) -> Result<Vec<Option<f64>>, RoomError> {
    let samples = edge_samples(solid, segments);
    let all = face_triangles(solid, &samples, segments);
    (all.iter().enumerate())
        .map(|(face, made)| match made {
            Ok(own) => Ok(bend(own)),
            Err(_) => Err(RoomError::Face(face)),
        })
        .collect()
}

/// An angle below this between two triangles is rounding.
const FLAT: f64 = 1e-3;

fn bend(triangles: &[[DVec3; 3]]) -> Option<f64> {
    let key = |p: DVec3| p.to_array().map(|v| (v + 0.0).to_bits());
    // By side the normal of a triangle and how far its third corner is from the side.
    let mut sides: HashMap<[[u64; 3]; 2], (DVec3, f64)> = HashMap::new();
    let mut found = Vec::new();
    for t in triangles {
        let Some(normal) = (t[1] - t[0]).cross(t[2] - t[0]).try_normalize() else {
            continue;
        };
        for k in 0..3 {
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let high = (c - a).cross(b - a).length() / a.distance(b).max(f64::MIN_POSITIVE);
            let mut ends = [key(a), key(b)];
            ends.sort_unstable();
            let Some((other, far)) = sides.insert(ends, (normal, high)) else {
                continue;
            };
            let angle = normal.cross(other).length().atan2(normal.dot(other));
            if angle > FLAT {
                found.push(0.5 * (high + far) / angle);
            }
        }
    }
    // A few slender triangles say nothing of the face.
    let few = found.len() / 20;
    (!found.is_empty()).then(|| *found.select_nth_unstable_by(few, f64::total_cmp).1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_geom::geom::Frame;
    use kangal_geom::primitive::make_cylinder;

    #[test]
    fn a_rod_bends_with_its_radius_and_its_ends_do_not() {
        let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let rod = make_cylinder(&frame, 5.0, 30.0).unwrap();
        let all = radii(&rod, 96).unwrap();
        let round: Vec<f64> = all.iter().flatten().copied().collect();
        assert!(!round.is_empty() && round.len() < all.len(), "{all:?}");
        assert!(
            round.iter().all(|r| (r / 5.0 - 1.0).abs() < 0.02),
            "{all:?}"
        );
    }
}
