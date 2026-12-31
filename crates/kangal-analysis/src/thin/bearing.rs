// SPDX-License-Identifier: AGPL-3.0-or-later
//! The load of a pin in a hole of a thin part, or of a bearing around a pressed
//! collar: as for solids (`kangal_fe::conditions::bearing`) the pressure is
//! `max(0, q · e)`, `q` being the radial direction into the material, and `e` is
//! found so that the whole is exactly the force.

use super::faces::{Faces, OnFace};
use super::loads::{on_rims, refuse};
use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_shell::Load as Own;

/// Radii may differ by this part.
const SAME_RADIUS: f64 = 1e-2;
const TRIES: usize = 60;
const NOT_ROUND: &str = "a bearing needs the round face of a hole or a shaft";

/// A place that can be pressed: the way into the material and its area.
struct Spot {
    into: DVec3,
    area: f64,
}

pub(super) fn add(
    faces: &Faces,
    all: &[FaceId],
    force: DVec3,
    point: DVec3,
    direction: DVec3,
    out: &mut Vec<Own>,
) -> Result<(), AnalysisError> {
    let axis = direction
        .try_normalize()
        .ok_or(AnalysisError::BadInput("the axis of a bearing"))?;
    // A pin that can slide takes nothing along its axis.
    let across = force - axis * force.dot(axis);
    if across.length() <= 1e-9 * force.length() {
        return Ok(());
    }
    let (mut least, mut most) = (f64::MAX, 0.0f64);
    let mut into = |face: FaceId, x: DVec3| -> Result<DVec3, AnalysisError> {
        let arm = (x - point) - axis * (x - point).dot(axis);
        let inward = -faces.normal_at(face, x);
        (least, most) = (least.min(arm.length()), most.max(arm.length()));
        let radial = arm.normalize_or_zero();
        if inward.dot(radial).abs() < 0.9 {
            return Err(refuse(NOT_ROUND));
        }
        Ok(radial * inward.dot(radial).signum())
    };
    let mut spots = Vec::new();
    let (mut shells, mut rims) = (Vec::new(), Vec::new());
    for &face in all {
        let on = faces.on(face)?;
        // Far from the axis a flat face looks nearly along the radius too.
        if faces.solid.faces[face].plane().is_some() {
            return Err(refuse(NOT_ROUND));
        }
        match on {
            OnFace::Side(own) => {
                for (shell, _) in own {
                    let into = into(face, faces.centre(shell))?;
                    let area = faces.area(shell);
                    spots.push(Spot { into, area });
                    shells.push((shell, into));
                }
            }
            OnFace::End(own) => {
                for rim in own {
                    let x = rim.ends.map(|p| faces.middle.points[p as usize]);
                    // Its pull goes evenly from end to end: half the area each.
                    let area = 0.5 * x[0].distance(x[1]) * rim.thickness;
                    let ways = [into(face, x[0])?, into(face, x[1])?];
                    spots.extend(ways.map(|into| Spot { into, area }));
                    rims.push((rim, ways));
                }
            }
        }
    }
    if most - least > SAME_RADIUS * most {
        return Err(refuse(
            "the faces of a bearing do not lie on one cylinder around its axis",
        ));
    }
    let e = pressed(&spots, axis, across).ok_or_else(|| {
        refuse("the faces of a bearing cannot carry its force by being pressed on")
    })?;
    let push = |into: DVec3| into * into.dot(e).max(0.0);
    out.extend(shells.into_iter().map(|(shell, into)| Own::OnShell {
        shell,
        force: push(into),
    }));
    for (rim, [a, b]) in rims {
        let of = |p: u32| push(if p == rim.ends[0] { a } else { b });
        on_rims(faces, &[rim], of, out);
    }
    Ok(())
}

/// `Σ a q (q · e) = force` over the places with `q · e > 0`.
fn pressed(spots: &[Spot], axis: DVec3, force: DVec3) -> Option<DVec3> {
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    let mut e = force;
    let mut side: Vec<bool> = Vec::new();
    for _ in 0..TRIES {
        let now: Vec<bool> = spots.iter().map(|s| s.into.dot(e) > 0.0).collect();
        if now == side {
            return Some(e);
        }
        side = now;
        let mut s = [0.0; 3];
        for (spot, on) in spots.iter().zip(&side) {
            if *on {
                let (a, b) = (spot.into.dot(u), spot.into.dot(v));
                s[0] += spot.area * a * a;
                s[1] += spot.area * a * b;
                s[2] += spot.area * b * b;
            }
        }
        let (det, trace) = (s[0] * s[2] - s[1] * s[1], s[0] + s[2]);
        if det.is_nan() || det <= 1e-6 * trace * trace {
            return None;
        }
        let (a, b) = (force.dot(u), force.dot(v));
        e = u * ((s[2] * a - s[1] * b) / det) + v * ((s[0] * b - s[1] * a) / det);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a full ring `∫ cos² = π r t`: the largest pressure is the force over
    /// `π r t / 2`.
    #[test]
    fn a_ring_is_pressed_on_one_side() {
        let n = 200;
        let spots: Vec<Spot> = (0..n)
            .map(|k| {
                let a = std::f64::consts::TAU * (f64::from(k) + 0.3) / f64::from(n);
                Spot {
                    into: DVec3::new(a.cos(), a.sin(), 0.0),
                    area: std::f64::consts::TAU / f64::from(n),
                }
            })
            .collect();
        let force = DVec3::new(3.0, 4.0, 0.0);
        let e = pressed(&spots, DVec3::Z, force).unwrap();
        let want = 5.0 / (0.5 * std::f64::consts::PI);
        assert!((e.length() / want - 1.0).abs() < 1e-3);
        let whole: DVec3 = (spots.iter())
            .map(|s| s.into * (s.into.dot(e).max(0.0) * s.area))
            .sum();
        assert!((whole - force).length() < 1e-9);
    }
}
