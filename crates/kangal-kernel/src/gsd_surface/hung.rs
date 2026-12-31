// SPDX-License-Identifier: AGPL-3.0-or-later
//! A profile moved by itself to the start of its path
//! (docs/design/surface-options.md §13): drawn anywhere, its anchor comes onto
//! the path, its plane stands square to it and what is up in it stays up.

use super::options::chain_at;
use super::subtypes::Stations;
use super::track::Track;
use super::{Chain, Frame, SurfError};
use crate::bspline::BsplineCurve;
use crate::tol;
use glam::{DMat3, DVec3};

/// Points of a profile its plane is read at.
const POINTS: usize = 64;

/// Which points of the profile come onto the path.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hang<'a> {
    /// Its point on the path; none: where the path crosses its plane, else the
    /// point nearest the path.
    pub anchor: Option<DVec3>,
    /// A second guide with the profile's point that comes onto it; none: the
    /// point farthest from the anchor.
    pub second: Option<(&'a Chain, Option<DVec3>)>,
    /// Between two guides only the width is fitted, not the size.
    pub width_only: bool,
}

/// What is up in the plane square to `n`: the model's Z, in a level plane its Y.
fn up(n: DVec3) -> DVec3 {
    let up = if n.z.abs() < 0.9 { DVec3::Z } else { DVec3::Y };
    (up - n * up.dot(n)).normalize()
}

/// The normal of the plane of `points`; none when they leave every plane. Points
/// on one line take the plane squarest to `along`.
fn normal(points: &[DVec3], along: DVec3) -> Option<DVec3> {
    let c = points[0];
    let far =
        |f: &dyn Fn(DVec3) -> f64| (points.iter().copied()).max_by(|a, b| f(*a).total_cmp(&f(*b)));
    let a = far(&|p| p.distance(c))? - c;
    let x = a.try_normalize()?;
    let off = |p: DVec3| (p - c) - x * (p - c).dot(x);
    let b = off(far(&|p| off(p).length())?);
    if b.length() <= 10.0 * tol::LINEAR {
        let n = along - x * along.dot(x);
        return Some(
            n.try_normalize()
                .unwrap_or_else(|| x.any_orthonormal_vector()),
        );
    }
    let n = x.cross(b.normalize());
    let flat = points
        .iter()
        .all(|p| (*p - c).dot(n).abs() <= 100.0 * tol::LINEAR);
    flat.then_some(n)
}

/// `profile` moved to the start of `path`, whose planes stand square to `spine`
/// if there is one.
pub fn hung(
    profile: &Chain,
    path: &Chain,
    spine: Option<&Chain>,
    hang: &Hang<'_>,
) -> Result<Chain, SurfError> {
    let guides: Vec<&Chain> = std::iter::once(path)
        .chain(hang.second.iter().map(|s| s.0))
        .collect();
    let stations = Stations::new(&guides, spine)?;
    let start = stations.station(stations.from)?;
    let (at, t) = (start.at[0], start.frame.t);
    let n = profile.curves.len();
    let points: Vec<DVec3> = (0..=POINTS * n)
        .map(|k| chain_at(profile, k as f64 / POINTS as f64))
        .collect();
    let nearest =
        |p: DVec3| (points.iter().copied()).min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
    let z = normal(&points, t).ok_or(SurfError::NotFlat)?;
    // The profile looks along the path, not back.
    let z = if z.dot(t) < 0.0 { -z } else { z };
    let anchor = match hang.anchor {
        Some(p) => p,
        None => {
            let track = Track::new(path)?;
            match track.crossing(points[0], z) {
                Some(s) => track.arc.at(s).0,
                None => nearest(at).ok_or(SurfError::Empty)?,
            }
        }
    };
    let (from, to, size) = match hang.second {
        None => (up(z), up(t), DVec3::ONE),
        Some((_, own)) => {
            let far = || {
                (points.iter().copied())
                    .max_by(|a, b| a.distance(anchor).total_cmp(&b.distance(anchor)))
            };
            let own = own.or_else(far).ok_or(SurfError::Empty)?;
            let wide = (own - anchor) - z * (own - anchor).dot(z);
            let gap = start.at[1] - at;
            let across = start.lay(gap).ok_or(SurfError::NoShape { at: 0.0 })?;
            if wide.length() < 1e-3 {
                return Err(SurfError::Anchors);
            }
            let k = gap.length() / wide.length();
            let size = if hang.width_only {
                DVec3::new(1.0, k, 1.0)
            } else {
                DVec3::new(1.0, k, k)
            };
            (wide.normalize(), across, size)
        }
    };
    let own = Frame {
        at: anchor,
        t: z,
        r: from,
    };
    let there = Frame { at, t, r: to };
    let m = there.matrix() * DMat3::from_diagonal(size) * own.matrix().transpose();
    let curves = (profile.curves.iter())
        .map(|c| {
            let points = c.points().iter().map(|p| at + m * (*p - anchor)).collect();
            BsplineCurve::new(
                c.degree(),
                c.knots().to_vec(),
                points,
                c.weights().map(<[f64]>::to_vec),
            )
        })
        .collect::<Result<_, _>>()?;
    Ok(Chain {
        curves,
        closed: profile.closed,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests_depth::{arc, open, round};
    use super::*;

    fn line(a: DVec3, b: DVec3) -> BsplineCurve {
        BsplineCurve::bezier(vec![a, b], None).unwrap()
    }

    #[test]
    fn a_profile_drawn_elsewhere_stands_square_on_the_path() {
        // A square in the level plane, far away; the path starts along X.
        let q = [(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)]
            .map(|(x, y)| DVec3::new(100.0 + x, 50.0 + y, 7.0));
        let profile = round((0..4).map(|k| line(q[k], q[(k + 1) % 4])).collect());
        let path = open(vec![line(DVec3::ZERO, DVec3::X * 30.0)]);
        let hang = Hang {
            anchor: Some(q[0]),
            ..Default::default()
        };
        let made = hung(&profile, &path, None, &hang).unwrap();
        // Up in the drawing (Y) is up in the model (Z).
        let want = [
            DVec3::ZERO,
            DVec3::new(0.0, 4.0, 0.0),
            DVec3::new(0.0, 4.0, 2.0),
            DVec3::new(0.0, 0.0, 2.0),
        ];
        let across = (made.curves[1].start().y / 4.0).signum();
        for (c, w) in made.curves.iter().zip(want) {
            let w = DVec3::new(w.x, across * w.y, w.z);
            assert!(c.start().distance(w) < 1e-9, "{:?}", c.start());
        }
    }

    #[test]
    fn two_anchors_come_onto_two_guides() {
        let profile = open(vec![arc(
            DVec3::new(0.0, 0.0, 90.0),
            DVec3::X,
            DVec3::Y,
            5.0,
            0.0,
            std::f64::consts::PI,
        )]);
        let one = open(vec![line(DVec3::ZERO, DVec3::X * 50.0)]);
        let two = open(vec![line(DVec3::Y * 30.0, DVec3::new(50.0, 40.0, 0.0))]);
        for width_only in [false, true] {
            let hang = Hang {
                anchor: Some(DVec3::new(5.0, 0.0, 90.0)),
                second: Some((&two, Some(DVec3::new(-5.0, 0.0, 90.0)))),
                width_only,
            };
            let made = hung(&profile, &one, None, &hang).unwrap();
            assert!(made.start().distance(DVec3::ZERO) < 1e-9);
            assert!(made.end().distance(DVec3::Y * 30.0) < 1e-9);
            let [a, b] = made.curves[0].domain();
            let top = made.curves[0].eval(0.5 * (a + b));
            // Three times as wide: as high too, or as high as before.
            let high = if width_only { 5.0 } else { 15.0 };
            assert!((top.y - 15.0).abs() < 1e-9 && (top.z.abs() - high).abs() < 1e-9);
        }
        let hang = Hang {
            anchor: Some(DVec3::new(5.0, 0.0, 90.0)),
            second: Some((&two, Some(DVec3::new(5.0, 0.0, 90.0)))),
            width_only: false,
        };
        assert_eq!(hung(&profile, &one, None, &hang), Err(SurfError::Anchors));
    }
}
