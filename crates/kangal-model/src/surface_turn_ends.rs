// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a Surface Revolve ends that goes up to elements
//! (docs/design/surface-options.md §14): it is turned a little past them and
//! cut there. Of a limit the profile meets twice on its way round, the first
//! place counts.

use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, Reference, Revolution};
use crate::surface_ends::cut_at;
use crate::surface_ops::{up_to, UpTo};
use crate::surface_sweep::{BodyOf, SurfaceRevolve};
use glam::{DQuat, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::tol;
use kangal_kernel::wireframe::Piece;

/// The steps a point of the profile is turned by to look for the limit, and
/// how many: not a whole turn, which ends where it began.
const STEP: f64 = std::f64::consts::PI / 90.0;
const STEPS: usize = 176;

/// How far past the limit the surface is turned.
const PAST: f64 = 1.5 * STEP;

struct End {
    to: UpTo,
    angle: f64,
}

/// The two ends of a revolved surface, Angle 1 and Angle 2; `None` for one
/// with an angle.
pub(crate) struct TurnEnds {
    ends: [Option<End>; 2],
    /// Points of the profile off the axis.
    profile: Vec<DVec3>,
    origin: DVec3,
    /// Unit direction Angle 1 turns about.
    dir: DVec3,
}

impl TurnEnds {
    /// The ends of `profile` turned about the axis from `origin` along
    /// `axis`.
    pub fn of(
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
        def: &SurfaceRevolve,
        profile: &[Piece],
        origin: DVec3,
        axis: DVec3,
    ) -> Result<TurnEnds, Failure> {
        let sense = if def.revolution.reversed { -1.0 } else { 1.0 };
        let dir = axis.normalize_or_zero() * sense;
        let off = |p: &DVec3| (*p - origin).cross(dir).length() > tol::LINEAR;
        let points: Vec<DVec3> = profile
            .iter()
            .flat_map(|(c, [a, b])| (0..=8).map(move |k| c.eval(a + (b - a) * k as f64 / 8.0)))
            .filter(off)
            .collect();
        let end = |r: &Option<Reference>, dir: DVec3| -> Result<Option<End>, Failure> {
            if r.is_none() {
                return Ok(None);
            }
            let to = up_to(doc, built, body_of, r.as_ref())?;
            let angle = reach(&to, &points, origin, dir)?;
            Ok(Some(End { to, angle }))
        };
        Ok(TurnEnds {
            ends: [end(&def.up_to, dir)?, end(&def.up_to_second, -dir)?],
            profile: points,
            origin,
            dir,
        })
    }

    /// The angles the surface is made with.
    pub fn angles(&self, rev: &Revolution) -> Revolution {
        let [first, second] = &self.ends;
        Revolution {
            first: first.as_ref().map_or(rev.first, |e| e.angle),
            second: second.as_ref().map_or(rev.second, |e| e.angle),
            ..rev.clone()
        }
    }

    /// The surface cut at its limits, and what each of its faces was made of.
    pub fn cut(&self, mut made: (Solid, Vec<usize>)) -> Result<(Solid, Vec<usize>), Failure> {
        for (end, dir) in self.ends.iter().zip([self.dir, -self.dir]) {
            let Some(end) = end else {
                continue;
            };
            let far: Vec<DVec3> = (self.profile.iter())
                .map(|p| turned(*p, self.origin, dir, end.angle))
                .collect();
            made = cut_at(made, &end.to, &self.profile, &far)?;
        }
        Ok(made)
    }
}

fn turned(p: DVec3, origin: DVec3, dir: DVec3, angle: f64) -> DVec3 {
    origin + DQuat::from_axis_angle(dir, angle) * (p - origin)
}

/// An angle about `dir` that brings every point past its first meeting with
/// the limit.
fn reach(to: &UpTo, profile: &[DVec3], origin: DVec3, dir: DVec3) -> Result<f64, Failure> {
    let mesh = match to {
        UpTo::Surface(sheet) => Some(kangal_kernel::tess::tessellate(sheet)),
        UpTo::Plane(_) => None,
    };
    let meets = |a: DVec3, b: DVec3| match (to, &mesh) {
        (UpTo::Plane(p), _) => {
            let n = p.normal();
            let [x, y] = [a, b].map(|q| (q - p.origin).dot(n));
            x * y <= 0.0 && x != y
        }
        (_, Some(m)) => m.tris.iter().any(|t| crosses(a, b, &t.p)),
        _ => false,
    };
    let mut most: f64 = 0.0;
    for p in profile {
        if let UpTo::Plane(limit) = to {
            if (*p - limit.origin).dot(limit.normal()).abs() <= tol::LINEAR {
                return Err("err_gsd_limit_on_profile".into());
            }
        }
        let at = |k: usize| turned(*p, origin, dir, STEP * k as f64);
        let step = (0..STEPS)
            .find(|&k| meets(at(k), at(k + 1)))
            .ok_or("err_extrapolate_unreached")?;
        most = most.max(STEP * (step + 1) as f64);
    }
    if most == 0.0 {
        return Err("err_extrapolate_unreached".into());
    }
    Ok(most + PAST)
}

/// Does the way from `a` to `b` run through the triangle?
fn crosses(a: DVec3, b: DVec3, [p, q, r]: &[DVec3; 3]) -> bool {
    let n = (*q - *p).cross(*r - *p);
    let (x, y) = ((a - *p).dot(n), (b - *p).dot(n));
    if x * y > 0.0 || x == y {
        return false;
    }
    let at = a + (b - a) * (x / (x - y));
    // A little wider: a way through the edge of two triangles meets one.
    let slack = -1e-9 * n.length_squared();
    [(*p, *q), (*q, *r), (*r, *p)]
        .iter()
        .all(|(s, t)| (*t - *s).cross(at - *s).dot(n) >= slack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Plane;

    /// A point at 10 on x turned about z meets the plane x = 0 after a
    /// quarter, and one that touches nothing is said to reach nothing.
    #[test]
    fn a_turn_reaches_a_plane() {
        let plane = |x: f64| {
            UpTo::Plane(Plane {
                origin: DVec3::X * x,
                x: DVec3::Y,
                y: DVec3::Z,
            })
        };
        let p = [DVec3::X * 10.0];
        let quarter = std::f64::consts::FRAC_PI_2;
        let angle = reach(&plane(0.0), &p, DVec3::ZERO, DVec3::Z).unwrap();
        println!("turned by {angle}");
        assert!(angle > quarter && angle < quarter + 3.0 * STEP);
        let far = reach(&plane(-20.0), &p, DVec3::ZERO, DVec3::Z);
        assert_eq!(far.unwrap_err().key, "err_extrapolate_unreached");
        let on = reach(&plane(10.0), &p, DVec3::ZERO, DVec3::Z);
        assert_eq!(on.unwrap_err().key, "err_gsd_limit_on_profile");
    }
}
