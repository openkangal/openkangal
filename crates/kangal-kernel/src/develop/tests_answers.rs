// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free forms laid flat against answers worked out apart from this code: a
//! parabolic trough, a leaning cone, and two that are made of straight lines
//! and cannot lie flat.

use super::tests_ruled::between;
use super::*;

fn near(a: f64, b: f64, share: f64) {
    assert!((a - b).abs() <= share * b.abs(), "{a} is not {b}");
}

struct Flat<'a> {
    on: Rolled,
    surface: &'a Surface,
}

impl Flat<'_> {
    fn at(&self, p: DVec3) -> DVec2 {
        self.on.flat(self.surface.project(p)).unwrap()
    }
}

/// The area inside the flat picture of a closed line on the surface.
fn area(flat: &Flat, rim: &[&dyn Fn(f64) -> DVec3]) -> f64 {
    let n = 200;
    let places = rim
        .iter()
        .flat_map(|side| (0..n).map(move |k| flat.at(side(k as f64 / n as f64))));
    crate::profile::area(&places.collect::<Vec<_>>()).abs()
}

#[test]
fn a_trough_is_as_wide_as_its_parabola_is_long() {
    let at = |x: f64, y: f64| DVec3::new(x, y, x * x / 72.0);
    let sheet = between(|t| at(t, 0.0), |t| at(t, 28.0), [0.0, 45.0]);
    let on = Rolled::new(&sheet, at(20.0, 9.0), DVec3::Y).unwrap();
    let flat = Flat {
        on,
        surface: &sheet,
    };
    let corners = [at(0.0, 0.0), at(45.0, 0.0), at(45.0, 28.0)].map(|p| flat.at(p));
    near(corners[0].distance(corners[1]), 54.874248, 1e-4);
    // Straight in the flat picture, 60.000130 through space.
    near(corners[0].distance(corners[2]), 61.605057, 1e-4);
    let made = area(
        &flat,
        &[
            &|t| at(45.0 * t, 0.0),
            &|t| at(45.0, 28.0 * t),
            &|t| at(45.0 * (1.0 - t), 28.0),
            &|t| at(0.0, 28.0 * (1.0 - t)),
        ],
    );
    near(made, 1536.478946, 2e-4);
}

/// The part from 0.4 to 1 of the lines from the tip (0, 0, 64) to a circle of
/// 26 about (`off`, 0, 0), from 0 to 130 degrees.
fn cone(off: f64) -> (Surface, impl Fn(f64, f64) -> DVec3) {
    let tip = DVec3::Z * 64.0;
    let at = move |share: f64, far: f64| {
        let (y, x) = (share * 130_f64.to_radians()).sin_cos();
        tip + (DVec3::new(off + 26.0 * x, 26.0 * y, 0.0) - tip) * far
    };
    (between(|t| at(t, 0.4), |t| at(t, 1.0), [0.0, 1.0]), at)
}

#[test]
fn a_leaning_cone_is_no_upright_one() {
    for (off, ends, fan, chord, skew, whole) in [
        (
            18.0,
            [77.665951, 67.039919],
            45.181771_f64,
            56.447635,
            Some(50.234099),
            1786.401772,
        ),
        (
            0.0,
            [69.079664, 69.079664],
            48.929016,
            57.215852,
            None,
            1711.565705,
        ),
    ] {
        let (sheet, at) = cone(off);
        let start = at(0.45, 0.7);
        let on = Rolled::new(&sheet, start, at(0.45, 0.8) - start).unwrap();
        let flat = Flat {
            on,
            surface: &sheet,
        };
        let [a, b] = [0.0, 1.0].map(|t| [flat.at(at(t, 0.4)), flat.at(at(t, 1.0))]);
        near(a[0].distance(a[1]), 0.6 * ends[0], 1e-4);
        near(b[0].distance(b[1]), 0.6 * ends[1], 1e-4);
        let made = (a[1] - a[0]).angle_to(b[1] - b[0]).abs();
        near(made.to_degrees(), fan, 1e-4);
        near(a[1].distance(b[1]), chord, 1e-4);
        if let Some(skew) = skew {
            near(a[0].distance(b[1]), skew, 1e-4);
        }
        let made = area(
            &flat,
            &[
                &|t| at(0.0, 0.4 + 0.6 * t),
                &|t| at(t, 1.0),
                &|t| at(1.0, 1.0 - 0.6 * t),
                &|t| at(1.0 - t, 0.4),
            ],
        );
        near(made, whole, 2e-4);
        // Not mirrored: seen against the normal both turn the same way.
        let n = sheet.normal(sheet.project(start));
        let (p, q) = (at(0.45, 0.72), at(0.47, 0.7));
        let round = (p - start).cross(q - start).dot(n);
        let laid = (flat.at(p) - flat.at(start)).perp_dot(flat.at(q) - flat.at(start));
        assert!(round * laid > 0.0, "{round} {laid}");
    }
}

fn stretch(surface: &Surface, p: DVec3) -> f64 {
    match Rolled::new(surface, p, DVec3::X).err() {
        Some(DevelopError::Stretches { share }) => share,
        other => panic!("{other:?}"),
    }
}

#[test]
fn straight_lines_alone_do_not_lie_flat() {
    // A waist of 24, its lines leaning as 24 to 55; 18 by 18 about the waist.
    let long = 24_f64.hypot(55.0);
    let at = |t: f64, s: f64| {
        let (y, x) = (t / 24.0).sin_cos();
        DVec3::new(x, y, 0.0) * 24.0 + DVec3::new(-24.0 * y, 24.0 * x, 55.0) * (s / long)
    };
    let waist = between(|t| at(t, -9.0), |t| at(t, 9.0), [-9.0, 9.0]);
    near(stretch(&waist, at(0.0, 0.0)), 4.46e-3, 0.1);
    let saddle = |c: f64| {
        let at = move |x: f64, y: f64| DVec3::new(x, y, x * y / c);
        between(|t| at(t, -12.0), |t| at(t, 12.0), [-12.0, 12.0])
    };
    near(stretch(&saddle(250.0), DVec3::ZERO), 3.84e-4, 0.1);
    // Its rim would be off by 4.9e-5 only, but no lines can be followed on it,
    // and along straight ones lengths change by three times that.
    let share = stretch(&saddle(700.0), DVec3::ZERO);
    assert!((1e-4..2e-4).contains(&share), "{share}");
}
