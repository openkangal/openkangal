// SPDX-License-Identifier: AGPL-3.0-or-later
//! A face of a body as one of a bent path (docs/design/bent-light.md): a flat
//! one, a piece of a ball, or a piece of anything turned about an axis that
//! goes through the shape, even where the piece lies beside that axis.

use crate::analysis_symbols::axis_of;
use crate::build::Shape;
use glam::{DMat3, DVec2, DVec3};
use kangal_kernel::surface::Surface as Exact;
use kangal_optics::fit;
use kangal_optics::path::{frame, Does, Face, Rim};
use kangal_optics::surface::Profile;

/// Points of a face a shape is laid through.
const POINTS: usize = 600;
/// A face farther than this from its shape, mm, is another one.
const OFF: f64 = 1e-2;
/// The top of a shape is no more of its widths away.
const FAR: f64 = 1e4;

/// What is known of a face whatever light does there.
#[derive(Clone, Debug)]
pub(super) struct Shaped {
    /// Its z points out of the body, its x to the right as one looks at it
    /// from outside with up in the part upwards.
    pub(super) face: Face,
    /// How far the face lies from the shape at most, mm.
    pub(super) fit: f64,
}

const NO_SHAPE: &str = "is neither flat nor round about an axis that goes through its shape";

/// Axes whose z is `out`: x to the right as one looks at the face.
fn axes(out: DVec3) -> DMat3 {
    let [_, up] = frame(out);
    DMat3::from_cols(up.cross(out), up, out)
}

pub(super) fn shaped(solid: &Shape, face: usize) -> Result<Shaped, &'static str> {
    let tris: Vec<[DVec3; 3]> = (solid.mesh.tris.iter())
        .filter(|t| t.face as usize == face)
        .map(|t| t.p)
        .collect();
    let out: DVec3 = tris.iter().map(|p| (p[1] - p[0]).cross(p[2] - p[0])).sum();
    let middle = tris.iter().flatten().sum::<DVec3>() / (3 * tris.len()).max(1) as f64;
    let out = out.try_normalize().ok_or("closes upon itself")?;
    let (at, axes, shape, off) = match &solid.solid.faces[face].surface {
        Exact::Plane(p) => {
            let n = p.normal();
            let n = if n.dot(out) < 0.0 { -n } else { n };
            (
                middle - n * (middle - p.origin).dot(n),
                axes(n),
                Profile::plane(),
                0.0,
            )
        }
        Exact::Sphere(s) => {
            let centre = s.frame.origin;
            let way = (middle - centre).try_normalize().ok_or(NO_SHAPE)?;
            let at = centre + way * s.radius;
            // Hollow when its middle lies outside the body.
            let z = if way.dot(out) < 0.0 { -way } else { way };
            let radius = (centre - at).dot(z);
            (at, axes(z), Profile::sphere(radius), 0.0)
        }
        exact => {
            let corners: Vec<DVec3> = tris.iter().flatten().copied().collect();
            let step = corners.len().div_ceil(POINTS).max(1);
            let points: Vec<DVec3> = (corners.iter().step_by(step))
                .map(|p| exact.eval(exact.project(*p)))
                .collect();
            turned(solid, face, &points, out).ok_or(NO_SHAPE)?
        }
    };
    let back = axes.transpose();
    let own = |p: DVec3| (back * (p - at)).truncate();
    let patches: Vec<[DVec2; 3]> = tris.iter().map(|t| t.map(own)).collect();
    let rim = Rim::Patches {
        tris: patches,
        within: None,
    };
    Ok(Shaped {
        face: Face {
            rim,
            ..Face::new(at, axes, shape, Does::Mirror(0.0))
        },
        fit: off,
    })
}

type Round = (DVec3, DMat3, Profile, f64);

/// The shape turned about the axis of the face, or that of another round face
/// of the same body, such as its rim.
fn turned(solid: &Shape, face: usize, points: &[DVec3], out: DVec3) -> Option<Round> {
    let others = (0..solid.solid.faces.len()).filter(|f| *f != face);
    let all = std::iter::once(face).chain(others);
    let mut best: Option<Round> = None;
    for (at, along) in all.filter_map(|f| axis_of(solid, f)) {
        let Some(found) = about(at, along.normalize_or_zero(), points, out) else {
            continue;
        };
        if best.as_ref().is_none_or(|b| found.3 < b.3) {
            best = Some(found);
        }
        // Good enough: no other axis is tried.
        if best.as_ref().is_some_and(|b| b.3 < 1e-7) {
            break;
        }
    }
    best.filter(|b| b.3 <= OFF)
}

fn about(at: DVec3, along: DVec3, points: &[DVec3], out: DVec3) -> Option<Round> {
    if !(along.length() > 0.5) {
        return None;
    }
    let z = if along.dot(out) < 0.0 { -along } else { along };
    let flat: Vec<[f64; 2]> = points
        .iter()
        .map(|p| {
            let h = (*p - at).dot(z);
            [(*p - at - z * h).length(), h]
        })
        .collect();
    let mean = flat.iter().map(|p| p[1]).sum::<f64>() / flat.len().max(1) as f64;
    // r² = a + b·h + c·h² of a conic; its top is where r is 0.
    let rows: Vec<Vec<f64>> = flat
        .iter()
        .map(|p| vec![1.0, p[1] - mean, (p[1] - mean).powi(2)])
        .collect();
    let squares: Vec<f64> = flat.iter().map(|p| p[0] * p[0]).collect();
    let x = fit(&rows, &squares)?;
    let [a, b, c] = [x[0], x[1], x[2]];
    let left = b * b - 4.0 * a * c;
    if left < 0.0 || b == 0.0 {
        return None;
    }
    // Of the two tops the nearer one.
    let by = -0.5 * (b + left.sqrt().copysign(b));
    let top = mean + a / by;
    // Of a tube it lies nowhere.
    let wide = squares.iter().copied().fold(1.0, f64::max).sqrt();
    let is_near = (top - mean).abs() < FAR * wide;
    if !is_near {
        return None;
    }
    let own: Vec<[f64; 2]> = flat.iter().map(|p| [p[0], p[1] - top]).collect();
    let (shape, off) = Profile::through(&own)?;
    let sound = off.is_finite() && shape.curvature.is_finite();
    sound.then(|| (at + z * top, axes(z), shape, off))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A piece of a hollow mirror r² = 4·f·z that lies beside its axis.
    #[test]
    fn a_piece_beside_the_axis_finds_its_top() {
        let focal = 100.0;
        let mut points = Vec::new();
        for i in 0..12 {
            for k in 0..12 {
                let (x, y) = (40.0 + f64::from(i), f64::from(k) - 6.0);
                let h = (x * x + y * y) / (4.0 * focal);
                points.push(DVec3::new(x, y, h + 7.0));
            }
        }
        let (at, own, shape, off) = about(DVec3::ZERO, -DVec3::Z, &points, DVec3::Z).unwrap();
        assert!((at - DVec3::Z * 7.0).length() < 1e-6, "{at}");
        assert!(
            off < 1e-6 && (shape.radius() - 200.0).abs() < 1e-3,
            "{shape:?}"
        );
        assert!((own.z_axis - DVec3::Z).length() < 1e-12);
        // To the right, seen from outside.
        assert!((own.determinant() - 1.0).abs() < 1e-12);
        // Of a tube there is no top.
        let tube: Vec<DVec3> = (0..40)
            .map(|i| {
                let (s, c) = (0.3 * f64::from(i)).sin_cos();
                DVec3::new(5.0 * c, 5.0 * s, f64::from(i % 7))
            })
            .collect();
        let found = about(DVec3::ZERO, DVec3::Z, &tube, DVec3::X);
        assert!(found.is_none_or(|f| f.3 > OFF));
    }
}
