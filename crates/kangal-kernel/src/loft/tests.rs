// SPDX-License-Identifier: AGPL-3.0-or-later
//! Multi-sections solids: cones and frusta against their exact volumes, a
//! square to a circle against the prismoidal formula, three sections,
//! vertex coupling, closing points, orientation, tangent ends and the
//! refusals.

use super::*;
use crate::bspline::Bspline;
use crate::check::check_solid_deep;
use crate::tess::tessellate_with;
use std::f64::consts::{PI, TAU};

fn circle(z: f64, r: f64) -> LoftSection {
    let c = Bspline::circle_arc(DVec3::Z * z, DVec3::X, DVec3::Y, r, 0.0, TAU).unwrap();
    LoftSection::new(vec![c])
}

/// A closed polygon through `points`, in order.
fn polygon(points: &[DVec3]) -> LoftSection {
    let n = points.len();
    LoftSection::new(
        (0..n)
            .map(|i| Bspline::line_segment(points[i], points[(i + 1) % n], 0.0, 1.0).unwrap())
            .collect(),
    )
}

/// A square of half side `h` at height `z`, centred on the axis, from the
/// corner `(h, h)` counter-clockwise (seen from +z).
fn square(z: f64, h: f64) -> LoftSection {
    polygon(&[
        DVec3::new(h, h, z),
        DVec3::new(-h, h, z),
        DVec3::new(-h, -h, z),
        DVec3::new(h, -h, z),
    ])
}

/// Checks the solid and returns its volume (a fine tessellation; the
/// tests' tolerances allow for its chords).
fn valid(l: &Lofted) -> f64 {
    check_solid(&l.solid).unwrap();
    check_solid_deep(&l.solid).unwrap();
    assert_eq!(l.tags.len(), l.solid.faces.len());
    let mesh = tessellate_with(&l.solid, 96);
    crate::testing::assert_watertight(&mesh);
    mesh.volume()
}

fn close(got: f64, expected: f64, rel: f64) {
    assert!(
        (got - expected).abs() <= rel * expected.abs(),
        "{got} vs {expected}"
    );
}

/// Area enclosed by the curve halfway between the first and last rows
/// of the skin at equal `u` (on the rulings of a two-section skin; Green's
/// theorem, dense samples).
fn middle_area(s: &BsplineSurface) -> f64 {
    let n = 20_000;
    let pts: Vec<DVec3> = (0..n)
        .map(|j| {
            let u = j as f64 / n as f64;
            0.5 * (s.eval(DVec2::new(u, 0.0)) + s.eval(DVec2::new(u, 1.0)))
        })
        .collect();
    area_vector(&pts).length()
}

#[test]
fn circles_make_a_frustum_of_a_cone() {
    let l = loft(&[circle(0.0, 4.0), circle(10.0, 2.0)], &LoftSpec::default()).unwrap();
    // Two smooth sections: the side is cut in two halves.
    assert_eq!(
        l.tags,
        vec![
            LoftTag::Side { segment: 0 },
            LoftTag::Side { segment: 1 },
            LoftTag::StartCap,
            LoftTag::EndCap
        ]
    );
    let exact = PI * 10.0 / 3.0 * (16.0 + 8.0 + 4.0);
    close(valid(&l), exact, 2e-3);
}

#[test]
fn square_to_circle_follows_the_prismoidal_formula() {
    let (h, a, r) = (12.0, 3.0, 4.0);
    let l = loft(&[square(0.0, a), circle(h, r)], &LoftSpec::default()).unwrap();
    // The square's corners cut the side into four faces.
    assert_eq!(l.solid.faces.len(), 6);
    // Closing points line up: the square's first corner and the circle's
    // point in the same direction.
    assert!(l.closing[0].distance(DVec3::new(a, a, 0.0)) < 1e-9);
    let c = l.closing[1];
    assert!((c.x - c.y).abs() < 1e-9 && c.x > 0.0, "{c}");
    // A ruled skin: cross-section areas are quadratic in the height, so
    // the prismoidal formula is exact with the area halfway along them.
    let mid = middle_area(&l.skin);
    let exact = h / 6.0 * (4.0 * a * a + 4.0 * mid + PI * r * r);
    close(valid(&l), exact, 2e-3);
    // The middle area lies between the square's and the circle's.
    assert!(mid > 4.0 * a * a && mid < PI * r * r);
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn three_sections_square_circle_smaller_square() {
    let l = loft(
        &[square(0.0, 4.0), circle(8.0, 3.5), square(16.0, 2.0)],
        &LoftSpec::default(),
    )
    .unwrap();
    // The corners of both squares line up: four side faces.
    assert_eq!(l.solid.faces.len(), 6);
    let v = valid(&l);
    // Between the volumes of the inner and outer stepped shapes.
    assert!(v > 16.0 * 4.0 && v < 16.0 * 64.0, "{v}");
}

#[test]
fn vertex_coupling_of_squares_is_a_frustum_of_a_pyramid() {
    let spec = LoftSpec::new(Coupling::Vertex);
    let l = loft(&[square(0.0, 5.0), square(9.0, 2.0)], &spec).unwrap();
    assert_eq!(l.solid.faces.len(), 6);
    let (a0, a1) = (100.0f64, 16.0f64);
    let exact = 9.0 / 3.0 * (a0 + a1 + (a0 * a1).sqrt());
    // Planar trapezoids: the tessellation is exact up to rounding.
    close(valid(&l), exact, 1e-9);
}

#[test]
fn closing_points_and_orientation() {
    // The second square given clockwise and started at another corner:
    // the automatic choices line it up again.
    let cw = polygon(&[
        DVec3::new(-2.0, 2.0, 9.0),
        DVec3::new(2.0, 2.0, 9.0),
        DVec3::new(2.0, -2.0, 9.0),
        DVec3::new(-2.0, -2.0, 9.0),
    ]);
    let spec = LoftSpec::new(Coupling::Vertex);
    let l = loft(&[square(0.0, 5.0), cw.clone()], &spec).unwrap();
    let exact = 3.0 * (100.0 + 16.0 + 40.0);
    close(valid(&l), exact, 1e-9);
    assert!(l.closing[1].distance(DVec3::new(2.0, 2.0, 9.0)) < 1e-12);
    // Reversing every section gives the same solid.
    let both = [
        square(0.0, 5.0).with_reversed(true),
        cw.clone().with_reversed(true),
    ];
    close(valid(&loft(&both, &spec).unwrap()), exact, 1e-9);
    // Reversing one is refused, naming it.
    assert_eq!(
        loft(&[square(0.0, 5.0), cw.clone().with_reversed(true)], &spec).unwrap_err(),
        LoftError::Orientation { section: 1 }
    );
    // An explicit closing point a quarter turn on: a twisted but sound
    // solid of the same volume ends (the side is no longer planar).
    let turned = loft(
        &[
            square(0.0, 5.0),
            cw.clone().with_closing(Closing::Vertex(2)),
        ],
        &spec,
    )
    .unwrap();
    assert!(turned.closing[1].distance(DVec3::new(2.0, -2.0, 9.0)) < 1e-12);
    valid(&turned);
    // Half a turn: every row passes through the axis; refused.
    assert_eq!(
        loft(
            &[
                square(0.0, 5.0),
                cw.clone().with_closing(Closing::Vertex(3))
            ],
            &spec
        )
        .unwrap_err(),
        LoftError::Twisted
    );
    assert_eq!(
        loft(
            &[square(0.0, 5.0), cw.with_closing(Closing::Vertex(7))],
            &spec
        )
        .unwrap_err(),
        LoftError::ClosingPoint { section: 1 }
    );
}

#[test]
fn tangent_end_leaves_along_the_direction() {
    let spec = LoftSpec::default().with_ends(Some(DVec3::NEG_Z), None);
    let l = loft(&[circle(0.0, 4.0), circle(10.0, 2.0)], &spec).unwrap();
    valid(&l);
    for j in 0..8 {
        let [_, dv] = l.skin.d1(DVec2::new(j as f64 / 8.0, 0.0));
        assert!(dv.normalize().dot(DVec3::Z) > 1.0 - 1e-9, "{dv}");
    }
    let flat = LoftSpec::default().with_ends(Some(DVec3::X), None);
    assert_eq!(
        loft(&[circle(0.0, 4.0), circle(10.0, 2.0)], &flat).unwrap_err(),
        LoftError::Tangent { start: true }
    );
}

#[test]
fn refusals() {
    let spec = LoftSpec::default();
    assert_eq!(
        loft(&[square(0.0, 1.0)], &spec).unwrap_err(),
        LoftError::TooFewSections
    );
    let triangle = polygon(&[
        DVec3::new(2.0, 0.0, 5.0),
        DVec3::new(-1.0, 1.5, 5.0),
        DVec3::new(-1.0, -1.5, 5.0),
    ]);
    assert_eq!(
        loft(
            &[square(0.0, 2.0), triangle.clone()],
            &LoftSpec::new(Coupling::Vertex)
        )
        .unwrap_err(),
        LoftError::Coupling {
            section: 1,
            found: 2,
            expected: 3
        }
    );
    // With ratio coupling a square goes to a triangle.
    valid(&loft(&[square(0.0, 2.0), triangle], &spec).unwrap());
    let mut open = square(5.0, 1.0);
    open.curves.pop();
    assert_eq!(
        loft(&[square(0.0, 1.0), open], &spec).unwrap_err(),
        LoftError::NotClosed { section: 1 }
    );
    let bent = polygon(&[
        DVec3::new(1.0, 1.0, 5.0),
        DVec3::new(-1.0, 1.0, 5.0),
        DVec3::new(-1.0, -1.0, 5.5),
        DVec3::new(1.0, -1.0, 5.0),
    ]);
    assert_eq!(
        loft(&[square(0.0, 1.0), bent], &spec).unwrap_err(),
        LoftError::NotPlanar { section: 1 }
    );
    assert_eq!(
        loft(&[square(0.0, 1.0), square(0.0, 2.0)], &spec).unwrap_err(),
        LoftError::SamePlace { section: 1 }
    );
}

/// Sections given out of order would make a skin that runs back through
/// itself; a bend of half a turn is in order.
#[test]
fn sections_out_of_order_are_refused() {
    let spec = LoftSpec::default();
    let named = |heights: &[f64]| {
        let sections: Vec<LoftSection> = (heights.iter().enumerate())
            .map(|(k, &z)| circle(z, 4.0 + 0.5 * k as f64))
            .collect();
        loft(&sections, &spec).map(|l| valid(&l))
    };
    for (heights, section) in [
        (&[0.0, 6.0, 3.0][..], 1),
        (&[0.0, 3.0, 9.0, 6.0], 2),
        (&[0.0, 0.5, 0.2, 6.0], 1),
        (&[5.0, 0.0, 9.0], 1),
    ] {
        let expected = LoftError::OutOfOrder { section };
        assert_eq!(named(heights).unwrap_err(), expected, "{heights:?}");
    }
    // Equal ones too, whose skin is a tube that runs back inside itself.
    let equal = [0.0, 6.0, 3.0].map(|z| circle(z, 3.0));
    let expected = LoftError::OutOfOrder { section: 1 };
    assert_eq!(loft(&equal, &spec).unwrap_err(), expected);
    named(&[0.0, 3.0, 6.0]).unwrap();
    named(&[6.0, 3.0, 0.0]).unwrap();
    // Circles of radius 1 about a bend of radius 5: a half ring.
    let bend: Vec<LoftSection> = (0..=8)
        .map(|k| {
            let (s, c) = (PI * k as f64 / 8.0).sin_cos();
            let out = DVec3::new(c, 0.0, s);
            let c = Bspline::circle_arc(out * 5.0, out, DVec3::Y, 1.0, 0.0, TAU).unwrap();
            LoftSection::new(vec![c])
        })
        .collect();
    let ring = valid(&loft(&bend, &spec).unwrap());
    close(ring, PI * PI * 5.0, 5e-3);
}

#[test]
fn sections_in_tilted_planes() {
    // A square on the ground, a circle in a plane tilted by 30 degrees
    // about x, above it: a bent transition.
    let (c, s) = ((PI / 6.0).cos(), (PI / 6.0).sin());
    let y = DVec3::new(0.0, c, s);
    let arc = Bspline::circle_arc(DVec3::new(0.0, 2.0, 12.0), DVec3::X, y, 3.0, 0.0, TAU).unwrap();
    let l = loft(
        &[square(0.0, 3.0), LoftSection::new(vec![arc])],
        &LoftSpec::default(),
    )
    .unwrap();
    let v = valid(&l);
    assert!(v > 0.0);
}

/// The floors of a twisted tower: an L outline turned `turn` radians a
/// floor about the z axis, scaled by `1 - taper k`, 12 mm a floor.
fn tower(floors: usize, turn: f64, taper: f64) -> Vec<LoftSection> {
    let l = [
        [-15.0, -15.0],
        [15.0, -15.0],
        [15.0, 0.0],
        [0.0, 0.0],
        [0.0, 15.0],
        [-15.0, 15.0],
    ];
    (0..floors)
        .map(|k| {
            let (s, c) = (turn * k as f64).sin_cos();
            let f = 1.0 - taper * k as f64;
            let pts: Vec<DVec3> = l
                .iter()
                .map(|p| {
                    DVec3::new(
                        f * (c * p[0] - s * p[1]),
                        f * (s * p[0] + c * p[1]),
                        12.0 * k as f64,
                    )
                })
                .collect();
            polygon(&pts)
        })
        .collect()
}

/// A twisted tower: six floors of an L outline, each turned 8 degrees more and
/// 4 % smaller. The cross-sections between the floors are straight-sided where
/// the floors are (the skin is linear along them): their samples along a side
/// lie on one line, which is no crossing though rounding puts them beside it.
/// The solid is sound and its volume lies between the prisms of the smallest
/// and the largest floor. A quarter turn over the height (18 degrees a floor)
/// is refused as twisted.
#[test]
fn a_twisted_tower_lofts_through_turned_floors() {
    let area = 675.0;
    for (turn, taper) in [(8.0f64, 0.04), (-8.0, 0.02)] {
        let l = loft(&tower(6, turn.to_radians(), taper), &LoftSpec::default())
            .unwrap_or_else(|e| panic!("turn {turn}: {e}"));
        let v = valid(&l);
        let smallest = area * (1.0 - 5.0 * taper).powi(2);
        assert!(
            v > 0.95 * smallest * 60.0 && v <= area * 60.0 * (1.0 + 1e-3),
            "turn {turn}: {v}"
        );
    }
    // Sides on one line are not a crossing; a real one still is.
    let n = DVec3::Z;
    let line: Vec<DVec3> = (0..12)
        .map(|i| DVec3::new(i as f64 * 0.7, 0.3 * i as f64 * 0.7, 0.0))
        .chain([DVec3::new(3.0, 9.0, 0.0)])
        .collect();
    assert!(!self_crossing(&line, n));
    let bow = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(4.0, 4.0, 0.0),
        DVec3::new(4.0, 0.0, 0.0),
        DVec3::new(0.0, 4.0, 0.0),
    ];
    assert!(self_crossing(&bow, n));
}

/// A slot on the plane x = `x`: centres (±`h`, `z`) in (y, z), radius `r`,
/// its four curves from the `start`-th; `eps` moves the first line's start
/// off the last arc's end (the rounding a sketch solve leaves).
fn slot_x(x: f64, h: f64, r: f64, z: f64, start: usize, eps: f64) -> LoftSection {
    let p = |u: f64, v: f64| DVec3::new(x, u, v);
    let (ey, ez) = (DVec3::Y, DVec3::Z);
    let mut c = vec![
        Bspline::line_segment(p(-h, z - r + eps), p(h, z - r), 0.0, 1.0).unwrap(),
        Bspline::circle_arc(p(h, z), ey, ez, r, -PI / 2.0, PI / 2.0).unwrap(),
        Bspline::line_segment(p(h, z + r), p(-h, z + r), 0.0, 1.0).unwrap(),
        Bspline::circle_arc(p(-h, z), ey, ez, r, PI / 2.0, 1.5 * PI).unwrap(),
    ];
    c.rotate_left(start);
    LoftSection::new(c)
}

/// A saddle shell: four slots across x, from a wide back to a narrow nose.
fn saddle(start: usize, eps: f64) -> Vec<LoftSection> {
    [
        (-120.0, 55.0, 20.0, 45.0),
        (-50.0, 42.0, 18.0, 44.0),
        (60.0, 16.0, 14.0, 42.0),
        (140.0, 5.0, 12.0, 44.0),
    ]
    .iter()
    .map(|&(x, h, r, z)| slot_x(x, h, r, z, start, eps))
    .collect()
}

/// The largest distance between the spline faces of two solids built alike,
/// at the same places of their charts.
fn apart(a: &crate::brep::Solid, b: &crate::brep::Solid) -> f64 {
    let splines = |s: &crate::brep::Solid| -> Vec<BsplineSurface> {
        let of = |f: &crate::brep::Face| match &f.surface {
            Surface::Bspline(b) => Some((**b).clone()),
            _ => None,
        };
        s.faces.iter().filter_map(of).collect()
    };
    let (a, b) = (splines(a), splines(b));
    assert!(!a.is_empty() && a.len() == b.len());
    let at = |s: &BsplineSurface, i: usize, j: usize| {
        let place = |dir: usize, k: usize| {
            let t = s.breaks(dir);
            t[0] + (t[t.len() - 1] - t[0]) * k as f64 / 40.0
        };
        s.eval(DVec2::new(place(0, i), place(1, j)))
    };
    let mut most = 0.0f64;
    for (a, b) in a.iter().zip(&b) {
        for k in 0..41 * 41 {
            most = most.max(at(a, k / 41, k % 41).distance(at(b, k / 41, k % 41)));
        }
    }
    most
}

#[test]
fn the_saddle_shell_lofts_the_same_from_any_start_curve_and_rounding() {
    // The same sections always give the same shell; the rounding of a slot's
    // joints moves nothing, and the curve a slot starts with (its closing
    // point) only moves the seams.
    let spec = LoftSpec::new(Coupling::Ratio);
    let volume = |l: &Lofted| tessellate_with(&l.solid, crate::CIRCLE_SEGMENTS).volume();
    let first = volume(&loft(&saddle(0, 0.0), &spec).expect("the saddle lofts"));
    for start in 0..4 {
        let base = loft(&saddle(start, 0.0), &spec).expect("the saddle lofts");
        assert_eq!(base.solid.faces.len(), 4, "start {start}");
        let v = volume(&base);
        assert!(
            (v - first).abs() < 1e-3 * first,
            "start {start}: {v} != {first}"
        );
        for eps in [0.0, 1e-12, 1e-9] {
            let again = loft(&saddle(start, eps), &spec).expect("the saddle lofts");
            assert_eq!(again.solid.faces.len(), 4, "start {start}, eps {eps}");
            for (a, b) in again.closing.iter().zip(&base.closing) {
                assert!(
                    a.distance(*b) < 1e-6,
                    "start {start}, eps {eps}: {a} != {b}"
                );
            }
            // The faces themselves, point by point: the volumes of meshes
            // differ by a few 1e-5 however fine they are.
            assert!(
                apart(&again.solid, &base.solid) < 1e-6,
                "start {start}, eps {eps}"
            );
            let w = volume(&again);
            assert!(
                (w - v).abs() < 1e-3 * v,
                "start {start}, eps {eps}: {w} != {v}"
            );
        }
    }
}

/// A saddle: the shell lofted through four slots united with the seat post (Ø26
/// down the seat tube's slope), the clamp (R12 across y) and the two rails (Ø7
/// along x), each a cylinder; the rails run into the shell.
#[test]
fn the_saddle_shell_unites_with_its_post_clamp_and_rails() {
    use crate::boolean::{unite, BooleanResult};
    use crate::geom::Frame;
    use crate::primitive::make_cylinder;
    let solid = |r: BooleanResult| match r {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty"),
    };
    let cyl = |o: DVec3, z: DVec3, r: f64, h: f64| {
        let f = Frame::new(o, z, z.any_orthonormal_vector()).unwrap();
        make_cylinder(&f, r, h).unwrap()
    };
    let a = 16.5f64.to_radians();
    let down = DVec3::new(a.sin(), 0.0, -a.cos());
    let post = cyl(DVec3::new(0.0, 0.0, 10.0), down, 13.0, 300.0);
    let clamp = cyl(DVec3::new(0.0, -25.0, 12.0), DVec3::Y, 12.0, 50.0);
    let rail = |y: f64| cyl(DVec3::new(-70.0, y, 26.0), DVec3::X, 3.5, 140.0);
    let mut body = solid(unite(&post, &clamp).unwrap());
    for y in [20.0, -20.0] {
        body = solid(unite(&body, &rail(y)).unwrap());
    }
    let shell = loft(&saddle(0, 0.0), &LoftSpec::new(Coupling::Ratio))
        .expect("the saddle lofts")
        .solid;
    let t = std::time::Instant::now();
    let r = solid(unite(&body, &shell).expect("the saddle unites"));
    let took = t.elapsed();
    eprintln!("saddle union: {took:?}, {} faces", r.faces.len());
    assert_eq!(check_solid_deep(&r), Ok(()));
    let v = |s: &crate::brep::Solid| crate::measure::solid_properties(s).unwrap().volume;
    assert!(
        v(&r) > v(&shell) && v(&r) < v(&shell) + v(&body),
        "{}",
        v(&r)
    );
}

/// A tall rectangle close before a narrow circle: the smooth skin would swing
/// through itself behind the circle.
#[test]
fn a_wide_section_close_before_a_narrow_one() {
    let block = |z: f64, a: f64, b: f64| {
        let p = |x: f64, y: f64| DVec3::new(x, y, z);
        polygon(&[p(-a, -b), p(a, -b), p(a, b), p(-a, b)])
    };
    let sections = [
        block(0.0, 30.0, 25.0),
        block(90.0, 30.0, 40.0),
        circle(120.0, 18.0),
        circle(200.0, 13.0),
    ];
    let l = loft(&sections, &LoftSpec::default()).unwrap();
    let v = valid(&l);
    // Between the sums of the smaller and of the larger ends of its pieces.
    let ring = |r: f64| PI * r * r;
    let low = 90.0 * 3000.0 + 30.0 * ring(18.0) + 80.0 * ring(13.0);
    let high = 120.0 * 4800.0 + 80.0 * ring(18.0);
    assert!(v > low && v < high, "{v}: {low} to {high}");
}

/// A rectangle of half sides 3 and 2 with corners rounded by 1, without a
/// corner to line up, its curves listed from `first` on, times `scale`.
fn rounded(z: f64, first: usize, scale: f64) -> LoftSection {
    let mut curves = Vec::new();
    for (k, (x, y)) in [(2.0, 1.0), (-2.0, 1.0), (-2.0, -1.0), (2.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        let c = DVec3::new(x * scale, y * scale, z);
        let a = PI / 2.0 * k as f64;
        curves.push(Bspline::circle_arc(c, DVec3::X, DVec3::Y, scale, a, a + PI / 2.0).unwrap());
    }
    let sides: Vec<_> = (0..4)
        .map(|k| {
            let (a, b) = (curves[k].end(), curves[(k + 1) % 4].start());
            Bspline::line_segment(a, b, 0.0, 1.0).unwrap()
        })
        .collect();
    let mut all: Vec<_> = curves
        .into_iter()
        .zip(sides)
        .flat_map(|(a, b)| [a, b])
        .collect();
    all.rotate_left(first);
    LoftSection::new(all)
}

/// Equal sections make a prism and similar ones a frustum, to the last digits,
/// wherever the list of their curves starts.
#[test]
fn smooth_sections_of_one_shape_are_joined_straight() {
    let area = 24.0 - (4.0 - PI);
    for first in 0..8 {
        for scale in [1.0, 0.5] {
            let l = loft(
                &[rounded(0.0, first, 1.0), rounded(6.0, first, scale)],
                &LoftSpec::default(),
            )
            .unwrap();
            check_solid(&l.solid).unwrap();
            let got = crate::measure::solid_properties(&l.solid).unwrap().volume;
            let want = 6.0 * area * (1.0 + scale + scale * scale) / 3.0;
            close(got, want, 1e-8);
        }
    }
}

/// A slot over its like: its farthest point in the direction of a joint is not
/// the joint.
#[test]
fn a_slot_over_its_like_is_a_prism() {
    let slot = |z: f64, first: usize| {
        let p = |x: f64, y: f64| DVec3::new(x, y, z);
        let side = |a: DVec3, b: DVec3| Bspline::line_segment(a, b, 0.0, 1.0).unwrap();
        let end = |x: f64, from: f64| {
            Bspline::circle_arc(p(x, 0.0), DVec3::X, DVec3::Y, 1.0, from, from + PI).unwrap()
        };
        let mut curves = vec![
            side(p(-3.0, -1.0), p(3.0, -1.0)),
            end(3.0, -PI / 2.0),
            side(p(3.0, 1.0), p(-3.0, 1.0)),
            end(-3.0, PI / 2.0),
        ];
        curves.rotate_left(first);
        LoftSection::new(curves)
    };
    for first in 0..4 {
        for other in 0..4 {
            let sections = [slot(0.0, first), slot(5.0, other)];
            let l = loft(&sections, &LoftSpec::default()).unwrap();
            check_solid(&l.solid).unwrap();
            let got = crate::measure::solid_properties(&l.solid).unwrap().volume;
            close(got, 5.0 * (12.0 + PI), 1e-8);
        }
    }
}
