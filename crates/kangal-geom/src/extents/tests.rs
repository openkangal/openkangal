// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boxes of bodies against values worked out by hand.

use super::*;
use crate::body::{point_body, surface_patch, wire};
use crate::boolean::{intersect, subtract};
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::geom::Frame;
use crate::primitive::{make_cone, make_cylinder, make_sphere, make_torus};
use crate::tess::tessellate_with;
use crate::testing::{at, bx, random_frame, wavy, Lcg};
use crate::transform::Transform;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// The box is this one, and said to be exact.
fn is(solid: &Solid, lo: DVec3, hi: DVec3) {
    let e = extents(solid).unwrap();
    assert!(
        e.lo.distance(lo) < 1e-8 && e.hi.distance(hi) < 1e-8,
        "{e:?} for {lo} to {hi}"
    );
    assert!(e.exact);
}

fn made(r: Result<crate::boolean::BooleanResult, crate::boolean::BooleanError>) -> Solid {
    r.unwrap().solid().unwrap().clone()
}

/// A bar with an arc over a chord: 32 wide, 12 high, so of the radius
/// (16² + 12²) / 24 = 50/3 about a line 14/3 below the chord.
#[test]
fn the_top_of_an_arc_between_its_ends() {
    // Turned by 0.02, so that no sample of the arc is its top.
    let (s, c) = 0.02_f64.sin_cos();
    let axis = Frame {
        origin: v(0.0, 0.0, -14.0 / 3.0),
        x: v(0.0, c, s),
        y: v(0.0, -s, c),
        z: DVec3::X,
    };
    let bar = make_cylinder(&axis, 50.0 / 3.0, 20.0).unwrap();
    let above = bx([-1.0, -20.0, 0.0], [22.0, 40.0, 40.0]);
    let bar = made(intersect(&bar, &above));
    is(&bar, v(0.0, -16.0, 0.0), v(20.0, 16.0, 12.0));
    // What the view shows is lower.
    let drawn = crate::tess::tessellate(&bar).bounds().unwrap();
    assert!(drawn.1.z < 12.0 - 1e-4, "{drawn:?}");
}

#[test]
fn a_ball_however_it_is_turned() {
    let mut rng = Lcg(11);
    for _ in 0..20 {
        let f = random_frame(&mut rng);
        let r = DVec3::splat(7.0);
        let ball = make_sphere(&f, 7.0).unwrap();
        is(&ball, f.origin - r, f.origin + r);
    }
}

/// Axis (0.6, 0, 0.8): along a direction `d` a ring reaches
/// `R sin(axis, d) + r`, a bar the end of its axis and `r sin(axis, d)`.
#[test]
fn a_ring_a_bar_and_a_cone_that_lean() {
    let f = Frame {
        origin: v(1.0, 2.0, 3.0),
        x: v(0.8, 0.0, -0.6),
        y: DVec3::Y,
        z: v(0.6, 0.0, 0.8),
    };
    let ring = make_torus(&f, 10.0, 3.0).unwrap();
    let half = v(11.0, 13.0, 9.0);
    is(&ring, f.origin - half, f.origin + half);
    let bar = make_cylinder(&f, 5.0, 10.0).unwrap();
    is(&bar, v(-3.0, -3.0, 0.0), v(11.0, 7.0, 14.0));
    // The foot of the cone, and its tip 10 up the axis.
    let cone = make_cone(&f, 5.0, 0.0, 10.0).unwrap();
    is(&cone, v(-3.0, -3.0, 0.0), v(7.0, 7.0, 11.0));
}

#[test]
fn a_ring_that_lies_flat_is_as_high_as_its_tube() {
    let ring = make_torus(&at(0.0, 0.0, 5.0), 10.0, 3.0).unwrap();
    is(&ring, v(-13.0, -13.0, 2.0), v(13.0, 13.0, 8.0));
    // A quarter of it.
    let quarter = made(intersect(&ring, &bx([0.0, 0.0, 0.0], [20.0, 20.0, 20.0])));
    is(&quarter, v(0.0, 0.0, 2.0), v(13.0, 13.0, 8.0));
}

/// A ball of 10 about the origin cut 6 above its middle, where it is 8 wide,
/// its pole on the cap, beside it, and at its rim's side.
#[test]
fn only_what_the_face_has_of_a_ball_counts() {
    let above = bx([-20.0, -20.0, 6.0], [40.0, 40.0, 20.0]);
    let leaning = Frame {
        origin: DVec3::ZERO,
        x: v(0.8, 0.0, -0.6),
        y: DVec3::Y,
        z: v(0.6, 0.0, 0.8),
    };
    let lying = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    for f in [Frame::WORLD, leaning, lying] {
        let ball = make_sphere(&f, 10.0).unwrap();
        let cap = made(intersect(&ball, &above));
        is(&cap, v(-8.0, -8.0, 6.0), v(8.0, 8.0, 10.0));
        // The top of the ball is not on what is left of it.
        let rest = made(subtract(&ball, &above));
        is(&rest, v(-10.0, -10.0, -10.0), v(10.0, 10.0, 6.0));
    }
}

/// A cubic with one point of four raised by 9 is 9·3t(1−t)² high: 4 at 1/3.
#[test]
fn the_top_of_a_spline() {
    let p = |x: f64, z: f64| v(x, 1.0, z);
    let points = vec![p(0.0, 0.0), p(10.0, 9.0), p(20.0, 0.0), p(30.0, 0.0)];
    let curve = Curve::Bspline(Arc::new(BsplineCurve::bezier(points, None).unwrap()));
    let whole = extents(&wire(&[(curve.clone(), [0.0, 1.0])]).unwrap()).unwrap();
    assert!(!whole.exact);
    assert!(whole.lo.distance(p(0.0, 0.0)) < 1e-8, "{whole:?}");
    assert!(whole.hi.distance(p(30.0, 4.0)) < 1e-8, "{whole:?}");
    // From the middle on it only falls: 9·3/8 there.
    let rest = extents(&wire(&[(curve, [0.5, 1.0])]).unwrap()).unwrap();
    assert!((rest.hi.z - 27.0 / 8.0).abs() < 1e-8, "{rest:?}");
}

/// A bicubic patch with one inner point raised by 81 is 81·(4/9)² = 16 high
/// at (1/3, 1/3), inside the face, and flat along its edges.
#[test]
fn the_top_of_a_free_form_face() {
    let height = |i: usize, j: usize| if (i, j) == (1, 1) { 81.0 } else { 0.0 };
    let points = (0..16)
        .map(|n| {
            v(
                10.0 * (n / 4) as f64,
                10.0 * (n % 4) as f64,
                height(n / 4, n % 4),
            )
        })
        .collect();
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let dome = BsplineSurface::new([3, 3], [knots.clone(), knots], [4, 4], points, None).unwrap();
    let dome = Surface::Bspline(Arc::new(dome));
    let whole = surface_patch(&dome, [0.0, 1.0], [0.0, 1.0]).unwrap();
    let e = extents(&whole).unwrap();
    assert!(!e.exact);
    assert!(e.lo.distance(DVec3::ZERO) < 1e-8, "{e:?}");
    assert!(e.hi.distance(v(30.0, 30.0, 16.0)) < 1e-8, "{e:?}");
    // Without the top: it is highest on the edge u = 1/2, 81·(3/8)·(4/9).
    let side = surface_patch(&dome, [0.5, 1.0], [0.0, 1.0]).unwrap();
    let e = extents(&side).unwrap();
    assert!((e.hi.z - 13.5).abs() < 1e-8, "{e:?}");
}

/// The flank of a helical tooth: a long narrow nearly straight strip of a
/// surface that goes on past its ends, as a cutter does. Its vertices lie a
/// hundredth of the tolerance beside the ends of its edges, as those of a cut
/// do. The box ends with the strip, not with the surface.
#[test]
fn the_surface_past_the_end_of_a_narrow_face_does_not_count() {
    for slope in [-0.3, 0.0, 0.3] {
        let points = (0..16)
            .map(|n| {
                let (across, x) = ((n / 4) as f64, 8.0 * (n % 4) as f64);
                let bow = if x > 0.0 && x < 24.0 { 0.07 } else { 0.0 };
                v(x, across / 3.0 + slope * x, bow)
            })
            .collect();
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let s = BsplineSurface::new([3, 3], [knots.clone(), knots], [4, 4], points, None);
        let s = Surface::Bspline(Arc::new(s.unwrap()));
        for off in [0.0, 1e-8, -1e-8] {
            let mut strip = surface_patch(&s, [0.2, 0.8], [0.1, 0.9]).unwrap();
            for p in &mut strip.vertices {
                p.x += off;
            }
            let e = extents(&strip).unwrap();
            assert!((e.lo.x - 2.4).abs() < 1e-7, "{slope} {off}: {e:?}");
            assert!((e.hi.x - 21.6).abs() < 1e-7, "{slope} {off}: {e:?}");
        }
    }
}

/// Never below any point of the face, and not above the highest by more than
/// points this close to each other can miss.
#[test]
fn a_wavy_face_against_many_of_its_points() {
    for rational in [false, true] {
        let s = wavy(rational);
        let (u, w) = ([0.07, 0.93], [0.11, 0.86]);
        let face = surface_patch(&Surface::Bspline(Arc::new(s.clone())), u, w).unwrap();
        let dirs = [DVec3::X, DVec3::Y, DVec3::Z, v(0.3, -0.5, 0.8)];
        let (spans, _) = along(&face, &dirs).unwrap();
        const N: usize = 300;
        let place = |r: [f64; 2], k: usize| r[0] + (r[1] - r[0]) * k as f64 / N as f64;
        let points: Vec<DVec3> = (0..=N)
            .flat_map(|i| (0..=N).map(move |j| (i, j)))
            .map(|(i, j)| s.eval(DVec2::new(place(u, i), place(w, j))))
            .collect();
        for (d, [lo, hi]) in dirs.iter().zip(spans) {
            let far = |d: DVec3| points.iter().map(|p| p.dot(d)).fold(f64::MIN, f64::max);
            let (least, most) = (-far(-*d), far(*d));
            assert!(lo <= least + 1e-8 && lo > least - 1e-3, "{d}: {lo} {least}");
            assert!(hi >= most - 1e-8 && hi < most + 1e-3, "{d}: {hi} {most}");
        }
    }
}

/// Where two bars cross their common edge has no closed form.
#[test]
fn a_bar_joined_to_another() {
    let along_x = Frame {
        origin: v(-30.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let thick = make_cylinder(&along_x, 10.0, 60.0).unwrap();
    let upright = make_cylinder(&at(0.0, 0.0, 0.0), 6.0, 30.0).unwrap();
    // What is left of the upright bar begins on the other's surface: lowest
    // at its sides, where that is 8 high.
    let rest = made(subtract(&upright, &thick));
    let e = extents(&rest).unwrap();
    assert!(e.lo.distance(v(-6.0, -6.0, 8.0)) < 1e-6, "{e:?}");
    assert!(e.hi.distance(v(6.0, 6.0, 30.0)) < 1e-6, "{e:?}");
}

/// The triangles touch the body from inside: their box never reaches
/// farther, and with many of them hardly less far.
#[test]
fn the_box_holds_the_triangles() {
    let mut rng = Lcg(5);
    for body in 0..12 {
        let f = random_frame(&mut rng);
        let solid = match body % 4 {
            0 => make_cylinder(&f, 4.0, 9.0),
            1 => make_cone(&f, 6.0, 2.0, 7.0),
            2 => make_sphere(&f, 5.0),
            _ => make_torus(&f, 9.0, 2.0),
        };
        let solid = solid.unwrap();
        let e = extents(&solid).unwrap();
        let (lo, hi) = tessellate_with(&solid, 256).bounds().unwrap();
        assert!((lo - e.lo).min_element() > -1e-8, "{body}: {e:?} {lo}");
        assert!((e.hi - hi).min_element() > -1e-8, "{body}: {e:?} {hi}");
        assert!((lo - e.lo).max(e.hi - hi).max_element() < 5e-3, "{body}");
    }
}

#[test]
fn a_moved_body_a_face_and_a_direction() {
    let bar = make_cylinder(&Frame::WORLD, 5.0, 10.0).unwrap();
    let turned = bar.transformed(&Transform::rotation(DVec3::ZERO, DVec3::Y, 0.5).unwrap());
    let (s, c) = 0.5_f64.sin_cos();
    is(
        &turned,
        v(-5.0 * c, -5.0, -5.0 * s),
        v(10.0 * s + 5.0 * c, 5.0, 10.0 * c + 5.0 * s),
    );
    let top = (0..bar.faces.len())
        .find(|f| matches!(&bar.faces[*f].surface, Surface::Plane(p) if p.origin.z > 5.0))
        .unwrap();
    let e = face_extents(&bar, &[top]).unwrap();
    assert!(e.lo.distance(v(-5.0, -5.0, 10.0)) < 1e-9, "{e:?}");
    assert!(e.hi.distance(v(5.0, 5.0, 10.0)) < 1e-9, "{e:?}");
    let (span, exact) = along(&bar, &[v(0.6, 0.0, 0.8)]).unwrap();
    assert!((span[0][0] + 3.0).abs() < 1e-9 && (span[0][1] - 11.0).abs() < 1e-9);
    assert!(exact);
    let (span, _) = faces_along(&bar, &[top], &[DVec3::Z]).unwrap();
    assert_eq!(span, vec![[10.0, 10.0]]);
}

#[test]
fn points_have_a_box_and_nothing_has_none() {
    let points = point_body(&[v(1.0, 5.0, 2.0), v(4.0, 0.0, 2.0)]).unwrap();
    is(&points, v(1.0, 0.0, 2.0), v(4.0, 5.0, 2.0));
    assert_eq!(extents(&Solid::default()), None);
}
