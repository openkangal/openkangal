// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Curvature Analysis colours by, and the values an analysis shows at
//! the cursor (docs/design/gsd-offset-extrapolate-blend.md §5).

use super::surface_analysis::{ramp, Analysis, BLUE, GREEN, RED};
use crate::build::ShapeData;
use crate::command::number_text;
use glam::DVec3;
use kangal_kernel::geom::Ray;
use kangal_kernel::gsd_ops::analysis::{curvatures, draft_angle, Curvatures};

/// What colours the map of a Curvature Analysis.
pub(super) const CURVATURE_TYPES: &[&str] = &[
    "opt_an_gaussian",
    "opt_an_mean",
    "opt_an_minimum",
    "opt_an_maximum",
    "opt_an_radius_limit",
    "opt_an_saddle",
    "opt_an_waves",
];
const RADIUS: usize = 4;
const SADDLE: usize = 5;
const WAVES: usize = 6;

/// How the values of a curvature become colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Colouring {
    /// An index into [`CURVATURE_TYPES`].
    pub kind: usize,
    /// The smallest radius allowed, mm (red where the surface bends more).
    pub radius: f64,
    /// The values at both ends of the scale; `None`: those met.
    pub range: Option<[f64; 2]>,
}

impl Colouring {
    /// Two colours, with no scale between them.
    pub fn two_coloured(&self) -> bool {
        matches!(self.kind, RADIUS | SADDLE)
    }

    pub fn by_radius(&self) -> bool {
        self.kind == RADIUS
    }

    pub fn value(&self, c: &Curvatures) -> f64 {
        match self.kind {
            0 | SADDLE => c.gaussian(),
            1 => c.mean(),
            2 => c.min,
            3 => c.max,
            WAVES => gentler(c),
            _ => bend(c),
        }
    }

    /// The colour of `value`, the values met lying within `met`.
    pub fn colour(&self, value: f64, met: [f64; 2]) -> [u8; 3] {
        match self.kind {
            RADIUS if value * self.radius > 1.0 + 1e-9 => RED,
            RADIUS => GREEN,
            SADDLE if value < -1e-12 => BLUE,
            SADDLE => GREEN,
            _ => {
                let [lo, hi] = self.range.unwrap_or(met);
                ramp((value - lo) / (hi - lo).max(1e-12))
            }
        }
    }
}

/// The larger of the two principal curvatures, whichever way it bends.
fn bend(c: &Curvatures) -> f64 {
    c.min.abs().max(c.max.abs())
}

/// The principal curvature nearer to flat, with its sign: nothing along a tube
/// however narrow it is, so a small wave of it stands out, which the bend of
/// the tube hides in every other kind.
fn gentler(c: &Curvatures) -> f64 {
    match c.min.abs() < c.max.abs() {
        true => c.min,
        false => c.max,
    }
}

/// The value an analysis has where `ray` first meets one of `shapes`.
pub(super) fn read_at(
    tool: Analysis,
    colouring: &Colouring,
    pull: DVec3,
    shapes: &[&ShapeData],
    ray: &Ray,
) -> Option<String> {
    let hits = shapes.iter().filter_map(|s| {
        let (d, tri) = s.index.raycast(&s.mesh, ray)?;
        Some((d, *s, s.mesh.tri(tri).face as usize))
    });
    let (d, shape, face) = hits.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let face = &shape.solid.faces[face];
    let uv = face.surface.project(ray.origin + ray.dir * d);
    let normal = face.normal(uv);
    match tool {
        Analysis::Draft => {
            let angle = draft_angle(normal, pull).to_degrees();
            Some(format!("{}°", number_text(angle, 2)))
        }
        Analysis::Curvature => {
            let c = curvatures(&face.surface, uv, normal)?;
            let k = bend(&c);
            let radius = if k > 1e-9 {
                format!("R {} mm", number_text(1.0 / k, 2))
            } else {
                "R -".into()
            };
            if colouring.by_radius() {
                return Some(radius);
            }
            Some(format!("{:.5}   {radius}", colouring.value(&c)))
        }
        Analysis::Connect => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_by_a_smallest_radius_and_by_saddles() {
        let bent = |min, max| Curvatures {
            min,
            max,
            min_dir: DVec3::X,
            max_dir: DVec3::Y,
        };
        let by = |kind| Colouring {
            kind,
            radius: 10.0,
            range: None,
        };
        let colour = |kind, c: &Curvatures| by(kind).colour(by(kind).value(c), [0.0, 0.0]);
        // Radii of 5, 10 and 20 mm against 10 allowed, hollow or round.
        assert_eq!(colour(RADIUS, &bent(-0.2, 0.0)), RED);
        assert_eq!(colour(RADIUS, &bent(0.0, 0.1)), GREEN);
        assert_eq!(colour(RADIUS, &bent(0.0, 0.05)), GREEN);
        assert_eq!(colour(SADDLE, &bent(-0.1, 0.1)), BLUE);
        assert_eq!(colour(SADDLE, &bent(0.05, 0.1)), GREEN);
        // A tube of radius 5 has no value along it, whichever way it faces; a
        // wave of radius 100 in it has.
        let waves = |c: &Curvatures| by(WAVES).value(c);
        assert_eq!(waves(&bent(-0.2, 0.0)), 0.0);
        assert_eq!(waves(&bent(0.0, 0.2)), 0.0);
        assert_eq!(waves(&bent(-0.2, -0.01)), -0.01);
        assert_eq!(waves(&bent(-0.2, 0.01)), 0.01);
        // An own range stands whatever is met.
        let own = Colouring {
            range: Some([0.0, 1.0]),
            ..by(3)
        };
        assert_eq!(own.colour(1.0, [0.0, 100.0]), RED);
        assert_eq!(own.colour(0.5, [0.0, 100.0]), GREEN);
    }
}
