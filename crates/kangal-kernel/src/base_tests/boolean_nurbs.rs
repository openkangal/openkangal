// SPDX-License-Identifier: AGPL-3.0-or-later
//! Booleans with free-form (B-spline) faces (docs/design/nurbs-face.md §5).

use crate::boolean::*;
use crate::brep::Solid;
use crate::bspline::BsplineSurface;
use crate::surface::Surface;
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use crate::testing::{bx, cyl, valid};
use crate::testing::{sample_block, SAMPLE_BLOCK_VOLUME};
use glam::DVec2;
use std::sync::Arc;

/// The top face's surface of the sample block.
fn top() -> Arc<BsplineSurface> {
    match &sample_block().faces[5].surface {
        Surface::Bspline(b) => b.clone(),
        _ => unreachable!(),
    }
}

/// `∫∫ top(x, y) dx dy` over `x × y` (inside the block's `[0, 20] × [0,
/// 16]`): the sub-patch is a biquadratic Bézier patch with `x`, `y` linear
/// in its parameters, so the integral is the area times the mean height of
/// its control points.
fn top_integral(x: [f64; 2], y: [f64; 2]) -> f64 {
    let sub = top()
        .sub_patch([x[0] / 20.0, x[1] / 20.0], [y[0] / 16.0, y[1] / 16.0])
        .unwrap();
    let mean = sub.points().iter().map(|p| p.z).sum::<f64>() / sub.points().len() as f64;
    (x[1] - x[0]) * (y[1] - y[0]) * mean
}

/// `∫∫ top dA` over the disk of radius `r` around `(cx, cy)` (Gauss
/// quadrature in polar coordinates, exact for the polynomial up to
/// rounding).
fn top_over_disk(cx: f64, cy: f64, r: f64) -> f64 {
    // 8-point Gauss–Legendre on [−1, 1].
    const X: [f64; 8] = [
        -0.960_289_856_497_536_2,
        -0.796_666_477_413_626_7,
        -0.525_532_409_916_329,
        -0.183_434_642_495_649_8,
        0.183_434_642_495_649_8,
        0.525_532_409_916_329,
        0.796_666_477_413_626_7,
        0.960_289_856_497_536_2,
    ];
    const W: [f64; 8] = [
        0.101_228_536_290_376_26,
        0.222_381_034_453_374_47,
        0.313_706_645_877_887_3,
        0.362_683_783_378_362,
        0.362_683_783_378_362,
        0.313_706_645_877_887_3,
        0.222_381_034_453_374_47,
        0.101_228_536_290_376_26,
    ];
    let t = top();
    let mut sum = 0.0;
    // The integrand is a polynomial in (ρ cos θ, ρ sin θ) of degree 4: 8
    // points in ρ and 16 angular sectors of 8 points are exact.
    let sectors = 16;
    for s in 0..sectors {
        let (a0, a1) = (
            std::f64::consts::TAU * s as f64 / sectors as f64,
            std::f64::consts::TAU * (s + 1) as f64 / sectors as f64,
        );
        for (xa, wa) in X.iter().zip(W) {
            let a = 0.5 * (a0 + a1) + 0.5 * (a1 - a0) * xa;
            for (xr, wr) in X.iter().zip(W) {
                let rho = 0.5 * r * (1.0 + xr);
                let (x, y) = (cx + rho * a.cos(), cy + rho * a.sin());
                let z = t.eval(DVec2::new(x / 20.0, y / 16.0)).z;
                sum += wa * wr * z * rho * 0.25 * r * (a1 - a0);
            }
        }
    }
    sum
}

/// The result is valid (see [`valid`]), its mesh watertight, its volume
/// `exact` within the tessellation's accuracy.
fn check(r: &BooleanResult, a: &Solid, b: &Solid, exact: f64) -> Solid {
    let s = valid(r, a, b).expect("a solid");
    let mesh = tessellate_with(&s, 96);
    assert_watertight(&mesh);
    let v = mesh.volume();
    assert!(
        (v - exact).abs() <= 2e-3 * exact,
        "volume {v}, expected {exact}"
    );
    s
}

#[test]
fn box_minus_nurbs_block() {
    let block = sample_block();
    // Through the top: the box keeps what lies above the free-form face.
    let b = bx([5.0, 4.0, 3.0], [10.0, 8.0, 12.0]);
    let inside = top_integral([5.0, 15.0], [4.0, 12.0]) - 3.0 * 80.0;
    let r = boolean(Operation::Subtract, &b, &block).unwrap();
    let s = check(&r, &b, &block, 960.0 - inside);
    assert!(s
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface::Bspline(_)) && f.reversed));
}

#[test]
fn nurbs_block_minus_and_common_with_a_box() {
    let block = sample_block();
    let b = bx([5.0, 4.0, 3.0], [10.0, 8.0, 12.0]);
    let inside = top_integral([5.0, 15.0], [4.0, 12.0]) - 3.0 * 80.0;
    // The other way round: a pocket in the block whose floor is flat.
    let r = boolean(Operation::Subtract, &block, &b).unwrap();
    check(&r, &block, &b, SAMPLE_BLOCK_VOLUME - inside);
    // And the common part.
    let r = boolean(Operation::Intersect, &block, &b).unwrap();
    check(&r, &block, &b, inside);
}

#[test]
fn nurbs_block_united_with_a_cylinder() {
    let block = sample_block();
    // Through the top and the bottom.
    let c = cyl([10.0, 8.0, -2.0], 3.0, 16.0);
    let common = top_over_disk(10.0, 8.0, 3.0);
    let cyl_volume = std::f64::consts::PI * 9.0 * 16.0;
    let r = boolean(Operation::Unite, &block, &c).unwrap();
    check(&r, &block, &c, SAMPLE_BLOCK_VOLUME + cyl_volume - common);
    // A hole through the block.
    let r = boolean(Operation::Subtract, &block, &c).unwrap();
    check(&r, &block, &c, SAMPLE_BLOCK_VOLUME - common);
}

/// B-spline faces lying on a plane or a cylinder (the flat sides of a loft
/// between equal squares, the round side of one between equal circles) are
/// coincident with the plane or cylinder faces of a block or a cylinder placed
/// flush against them: the booleans merge the contact instead of tracing an
/// intersection along the whole face.
#[test]
fn loft_sides_flush_with_planes_and_cylinders() {
    use crate::bspline::Bspline;
    use crate::loft::{loft, LoftSection, LoftSpec};
    use glam::DVec3;
    use std::f64::consts::{PI, TAU};
    let square = |z: f64| {
        let p = [
            DVec3::new(5.0, 5.0, z),
            DVec3::new(-5.0, 5.0, z),
            DVec3::new(-5.0, -5.0, z),
            DVec3::new(5.0, -5.0, z),
        ];
        LoftSection::new(
            (0..4)
                .map(|i| Bspline::line_segment(p[i], p[(i + 1) % 4], 0.0, 1.0).unwrap())
                .collect(),
        )
    };
    let prism = loft(&[square(0.0), square(10.0)], &LoftSpec::default())
        .unwrap()
        .solid;
    let vol = |r: &BooleanResult| tessellate_with(r.solid().unwrap(), 96).volume();
    // A block against the side x = 5, half as high.
    let block = bx([5.0, -5.0, 0.0], [10.0, 10.0, 5.0]);
    let u = unite(&prism, &block).unwrap();
    valid(&u, &prism, &block).unwrap();
    assert!((vol(&u) - 1500.0).abs() < 1e-6, "{}", vol(&u));
    // A block overlapping the side x = 5 from inside, flush with it.
    let inner = bx([0.0, -2.0, 2.0], [5.0, 4.0, 4.0]);
    let s = subtract(&prism, &inner).unwrap();
    valid(&s, &prism, &inner).unwrap();
    assert!((vol(&s) - 920.0).abs() < 1e-6, "{}", vol(&s));
    // A loft between equal circles and a cylinder on the same axis
    // overlapping its upper half.
    let circle = |z: f64| {
        LoftSection::new(vec![Bspline::circle_arc(
            DVec3::Z * z,
            DVec3::X,
            DVec3::Y,
            4.0,
            0.0,
            TAU,
        )
        .unwrap()])
    };
    let tube = loft(&[circle(0.0), circle(10.0)], &LoftSpec::default())
        .unwrap()
        .solid;
    let post = cyl([0.0, 0.0, 5.0], 4.0, 10.0);
    let u = unite(&tube, &post).unwrap();
    valid(&u, &tube, &post).unwrap();
    let exact = PI * 16.0 * 15.0;
    assert!((vol(&u) - exact).abs() < 2e-3 * exact, "{}", vol(&u));
    let i = intersect(&tube, &post).unwrap();
    valid(&i, &tube, &post).unwrap();
    assert!((vol(&i) - exact / 3.0).abs() < 2e-3 * exact, "{}", vol(&i));
}

/// The same boolean through the free-form top again (an operation's preview,
/// then its OK) finds its surface / surface intersections in the cache and
/// gives the same solid.
#[test]
fn a_repeated_boolean_reuses_its_intersections() {
    let block = sample_block();
    let c = crate::primitive::make_sphere(&crate::testing::at(10.0, 8.0, 9.0), 3.5).unwrap();
    let first = boolean(Operation::Subtract, &block, &c).unwrap();
    let again = boolean(Operation::Subtract, &block, &c).unwrap();
    let (x, y) = (first.solid().unwrap(), again.solid().unwrap());
    assert_eq!(x.faces.len(), y.faces.len());
    assert_eq!(x.edges.len(), y.edges.len());
    let (vx, vy) = (
        tessellate_with(x, 96).volume(),
        tessellate_with(y, 96).volume(),
    );
    assert_eq!(vx, vy);
}
