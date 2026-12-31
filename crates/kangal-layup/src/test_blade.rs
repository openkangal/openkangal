// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tapered, curved skin of one free-form face, as a loft makes it: either
//! gently arched or round a tight nose. For tests on its upper and lower side.

use crate::area::{Area, Loop, Side};
use crate::skin::Skin;
use glam::{DVec2, DVec3};
use kangal_kernel::body::surface_patch;
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};
use kangal_kernel::surface::Surface;
use std::sync::Arc;

/// Of the wide end along x, the narrow end 0.8 times as long.
pub const CHORD: f64 = 100.0;
/// From one end to the other along y.
pub const SPAN: f64 = 120.0;

fn lofted(section: impl Fn(f64) -> DVec2, count: usize) -> Solid {
    let at: Vec<f64> = (0..=count).map(|n| n as f64 / count as f64).collect();
    let row = |size: f64, y: f64| {
        let point = |t: &f64| {
            let p = section(*t) * size;
            DVec3::new(p.x, y, p.y)
        };
        let points: Vec<DVec3> = at.iter().map(point).collect();
        BsplineCurve::interpolate_at(&points, &at, 3, false).unwrap()
    };
    let (low, high) = (row(CHORD, 0.0), row(0.8 * CHORD, SPAN));
    let both = low.points().iter().zip(high.points());
    let surface = BsplineSurface::new(
        [low.degree(), 1],
        [low.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
        [low.points().len(), 2],
        both.flat_map(|(a, b)| [*a, *b]).collect(),
        None,
    )
    .unwrap();
    let surface = Surface::Bspline(Arc::new(surface));
    surface_patch(&surface, [0.0, 1.0], [0.0, 1.0]).unwrap()
}

/// A shallow arch, 6 high in the middle: radii above 150.
pub fn arch() -> Solid {
    lofted(|t| DVec2::new(t, 0.24 * t * (1.0 - t)), 12)
}

/// The upper side of a wing section 12 % thick: at x = 0 it stands upright,
/// with a radius of about 1.6 there.
pub fn nosed() -> Solid {
    let section = |t: f64| {
        // Points close together at the nose.
        let x = t * t;
        let thick =
            0.2969 * t - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4);
        DVec2::new(x, 0.6 * thick)
    };
    lofted(section, 24)
}

/// The skin with its normals up, or the other side of it.
pub fn side_of(sheet: &Solid, upper: bool) -> Skin {
    let own = Skin::new(sheet, false).unwrap();
    let up = own.at(on(&own, 0.5, 0.5), None).normal.z > 0.0;
    Skin::new(sheet, up != upper).unwrap()
}

/// The place at a share of the section and of the span.
pub fn on(skin: &Skin, u: f64, v: f64) -> DVec3 {
    let (surface, _) = skin.single().unwrap();
    surface.eval(DVec2::new(u, v))
}

/// A side straight in the parameters.
pub fn run(skin: &Skin, from: [f64; 2], to: [f64; 2]) -> Side {
    let [a, b] = [from, to].map(DVec2::from_array);
    let at = |n: usize| {
        let p = a.lerp(b, n as f64 / 40.0);
        on(skin, p.x, p.y)
    };
    Side {
        points: (0..=40).map(at).collect(),
    }
}

/// The area through these corners, straight in the parameters between them.
pub fn through(skin: &Skin, corners: &[[f64; 2]]) -> Area {
    let next = corners.iter().cycle().skip(1);
    let sides = corners.iter().zip(next).map(|(a, b)| run(skin, *a, *b));
    let around = Loop::new(sides.collect()).unwrap();
    Area::new(skin, vec![around]).unwrap()
}

/// From end to end between two lines that follow no parameter: `middle` of the
/// section, `half` to both sides, both a little more at the far end.
pub fn band(skin: &Skin, middle: f64, half: f64) -> Area {
    let far = 1.2 * half;
    through(
        skin,
        &[
            [middle - half, 0.0],
            [middle + half, 0.0],
            [middle + far, 1.0],
            [middle - far, 1.0],
        ],
    )
}
