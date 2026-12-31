// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies that were wound on a round body instead of laid
//! (docs/design/winding-and-curing.md, "In a Thin Part"): angle and thickness by the
//! radius.

use crate::analysis::Settings;
use crate::analysis_case::round_axis;
use crate::build::Shape;
use glam::DVec3;
use kangal_analysis::laid::OnCell;
use kangal_analysis::AnalysisError;
use kangal_composite::PlyMaterial;
use kangal_wound::Band;

/// Is a ply at this angle, in degrees, one round and round the cylinder?
fn is_hoop(angle: f64) -> bool {
    (angle.rem_euclid(180.0) - 90.0).abs() < 1.0
}

/// On the cylinder: so near to its radius, and so little inclined.
const NEAR: f64 = 0.02;
const LEVEL: f64 = 0.02;
/// A wall that looks more than this round the axis is none of a round body.
const ASKEW: f64 = 0.05;

fn refused(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// A place on the body: how far from the axis, and the directions along the meridian
/// and out of the surface.
struct Place {
    radius: f64,
    meridian: DVec3,
    /// The part of the normal along the axis.
    level: f64,
}

/// `through`: a point of the axis; `axis`: its direction, of length 1.
fn place(at: DVec3, up: DVec3, (through, axis): (DVec3, DVec3)) -> Option<Place> {
    let from = at - through;
    let out = from - axis * from.dot(axis);
    let round = axis.cross(out.try_normalize()?);
    if up.dot(round).abs() > ASKEW {
        return None;
    }
    Some(Place {
        radius: out.length(),
        meridian: up.cross(round).try_normalize()?,
        level: up.dot(axis).abs(),
    })
}

/// Turns the plies on every element into wound ones; `middles` are those of the
/// elements, `under` the faces they lie on. What the user should know comes back.
pub(super) fn wind(
    cells: &mut [OnCell],
    middles: &[DVec3],
    (solid, under): (&Shape, &[usize]),
    materials: &[PlyMaterial],
    asked: &Settings,
) -> Result<Vec<String>, AnalysisError> {
    let round: Vec<_> = under.iter().filter_map(|f| round_axis(solid, *f)).collect();
    let axis = round.first().map(|r| (r.0, r.1)).ok_or_else(|| {
        refused(
            "a wound layer needs a round body: no face under the plies is a cylinder, a cone or \
             a ring, whose axis would be that of the winding",
        )
    })?;
    let places = cells.iter().zip(middles).map(|(c, at)| {
        place(*at, c.up, axis).ok_or_else(|| {
            refused(format!(
                "the body is not round about one axis at ({:.1}, {:.1}, {:.1}): it cannot be \
                 taken as wound",
                at.x, at.y, at.z
            ))
        })
    });
    let places: Vec<Place> = places.collect::<Result<_, _>>()?;
    // The middle of an element lies a little inside a round face.
    let radius = (places.iter().map(|p| p.radius)).chain(round.iter().map(|r| r.2));
    let band = Band {
        cylinder: radius.fold(0.0, kangal_field::larger),
        opening: asked.get("opening"),
        width: asked.get("band"),
    };
    band.check().map_err(|e| refused(e.to_string()))?;
    for (cell, p) in cells.iter_mut().zip(&places) {
        let Some(own) = wound(cell, p, &band, materials) else {
            return Err(refused(format!(
                "the body reaches in to {:.2} mm from its axis, where nothing is wound: cut it \
                 at the opening of {:.2} mm, or make the elements smaller there",
                p.radius, band.opening
            )));
        };
        *cell = own;
    }
    let (at, times) = band.thickest();
    Ok(vec![format!(
        "Wound: plies at 90 degrees lie round the cylinder alone; all others go over the ends at \
         plus and minus {:.2} degrees on the cylinder, whatever angle they have in the Layup, \
         with half of their thickness each. At {at:.1} mm from the axis they are {times:.2} \
         times as thick as on the cylinder; the body as drawn does not show that.",
        band.angle().to_degrees()
    )])
}

/// The plies of `cell` as wound; `None` where there are none.
fn wound(cell: &OnCell, p: &Place, band: &Band, materials: &[PlyMaterial]) -> Option<OnCell> {
    let aside = cell.up.cross(cell.zero);
    let meridian = (p.meridian.dot(aside))
        .atan2(p.meridian.dot(cell.zero))
        .to_degrees();
    let on_cylinder = p.radius > band.cylinder * (1.0 - NEAR) && p.level < LEVEL;
    let mut out = OnCell {
        stack: cell.stack.clone(),
        plies: Vec::new(),
        ..*cell
    };
    out.stack.layers.clear();
    for (layer, ply) in cell.stack.layers.iter().zip(&cell.plies) {
        let own = materials.get(layer.material).map(|m| m.thickness);
        let thick = layer.thickness.or(own)?;
        let mut add = |angle: f64, thickness: f64| {
            out.stack.layers.push(kangal_composite::Layer {
                angle: meridian + angle.to_degrees(),
                thickness: Some(thickness),
                ..*layer
            });
            out.plies.push(*ply);
        };
        if is_hoop(layer.angle) {
            if on_cylinder {
                add(band.hoop_angle(), thick);
            }
            continue;
        }
        if let Some(angle) = band.mean_angle(p.radius) {
            let half = 0.5 * thick * band.thicker(p.radius);
            // The bands of both ways lie over and under each other, so neither side of the
            // layer has more of one. One way on top of the other would twist the wall when
            // it is pulled: half a cylinder went more than twice as far.
            add(angle, 0.5 * half);
            add(-angle, half);
            add(angle, 0.5 * half);
        }
    }
    (!out.plies.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_composite::Stack;

    const BAND: Band = Band {
        cylinder: 100.0,
        opening: 20.0,
        width: 10.0,
    };

    fn on(at: DVec3, up: DVec3, zero: DVec3) -> Option<OnCell> {
        let cell = OnCell {
            stack: Stack::of(0, &[90.0, 0.0]),
            plies: vec![0, 1],
            up,
            zero,
        };
        let p = place(at, up, (DVec3::ZERO, DVec3::Z)).unwrap();
        let mut material = kangal_composite::typical::typical().remove(0);
        material.thickness = 0.2;
        wound(&cell, &p, &BAND, &[material])
    }

    #[test]
    fn hoops_stay_on_the_cylinder_and_the_rest_gets_thick_at_the_opening() {
        // 0 degrees along the axis: the meridian there.
        let own = on(DVec3::X * 100.0, DVec3::X, DVec3::Z).unwrap();
        assert_eq!(own.plies, [0, 1, 1, 1]);
        let angles: Vec<f64> = own.stack.layers.iter().map(|l| l.angle.abs()).collect();
        assert!((angles[0] - 90.0).abs() < 1.0);
        assert!((angles[1] - 14.6).abs() < 0.1 && (angles[1] - angles[2]).abs() < 1e-9);
        let thick = |c: &OnCell| {
            c.stack
                .layers
                .iter()
                .filter_map(|l| l.thickness)
                .sum::<f64>()
        };
        assert!((thick(&own) - 0.4).abs() < 1e-12);
        // As much of one way as of the other, alike from both sides.
        let ways: Vec<(f64, f64)> = (own.stack.layers[1..].iter())
            .map(|l| (l.angle.signum(), l.thickness.unwrap()))
            .collect();
        assert_eq!(ways[0], ways[2]);
        assert!(ways[1].0 == -ways[0].0 && (ways[1].1 - 0.1).abs() < 1e-12);
        // On a flat end, by the opening; 0 degrees out from the axis.
        let own = on(DVec3::new(30.0, 0.0, 50.0), DVec3::Z, DVec3::X).unwrap();
        assert_eq!(own.plies, [1, 1, 1]);
        assert!((thick(&own) / 0.2 - 8.139_264).abs() < 1e-6);
        assert!(on(DVec3::new(19.0, 0.0, 50.0), DVec3::Z, DVec3::X).is_none());
    }

    #[test]
    fn what_looks_round_the_axis_is_not_wound() {
        let axis = (DVec3::ZERO, DVec3::Z);
        assert!(place(DVec3::X, DVec3::Y, axis).is_none());
        assert!(place(DVec3::Z, DVec3::Z, axis).is_none());
    }
}
