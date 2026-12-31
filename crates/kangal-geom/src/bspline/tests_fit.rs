// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface construction tests (docs/design/surface-fitting.md §7): grid
//! fits, compatibility, skinning, Coons patches and fitted offsets.

use super::query::integrate;
use super::tests_surf::wavy;
use super::*;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn grid(a: [f64; 2], b: [f64; 2], n: usize) -> Vec<DVec2> {
    let mut out = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            out.push(DVec2::new(
                a[0] + (a[1] - a[0]) * i as f64 / n as f64,
                b[0] + (b[1] - b[0]) * j as f64 / n as f64,
            ));
        }
    }
    out
}

/// A point on the sphere of radius `r` about the origin at longitude `u`,
/// latitude `v`.
fn sphere(r: f64, uv: DVec2) -> DVec3 {
    let (su, cu) = uv.x.sin_cos();
    let (sv, cv) = uv.y.sin_cos();
    DVec3::new(r * cv * cu, r * cv * su, r * sv)
}

fn saddle(uv: DVec2) -> DVec3 {
    DVec3::new(uv.x, uv.y, 0.05 * (uv.x * uv.x - uv.y * uv.y))
}

#[test]
fn adaptive_fit_of_a_sphere_patch_and_a_saddle_is_within_tolerance() {
    let tol = 1e-6;
    type Case<'a> = (&'a (dyn Fn(DVec2) -> DVec3 + Sync), [f64; 2], [f64; 2]);
    let cases: [Case; 2] = [
        (&|uv| sphere(10.0, uv), [0.0, 1.2], [-0.6, 0.7]),
        (&saddle, [-10.0, 10.0], [-8.0, 8.0]),
    ];
    for (f, a, b) in cases {
        let su = KnotSpace::uniform(3, a[0], a[1], 1, false).unwrap();
        let sv = KnotSpace::uniform(3, b[0], b[1], 1, false).unwrap();
        let target = FitTarget {
            point: f,
            weight: None,
        };
        let fit = BsplineSurface::approximate(&target, su, sv, tol).unwrap();
        assert!(fit.deviation <= tol);
        // Checked independently on a finer grid than the fit's.
        for uv in grid(a, b, 37) {
            let e = fit.surface.eval(uv).distance(f(uv));
            assert!(e <= 2.0 * tol, "{uv}: {e}");
        }
        assert_eq!(fit.surface.domain(), [a, b]);
    }
    // The saddle is a polynomial of degree 2: one span reproduces it.
    let su = KnotSpace::uniform(3, -10.0, 10.0, 1, false).unwrap();
    let sv = KnotSpace::uniform(3, -8.0, 8.0, 1, false).unwrap();
    let fit = BsplineSurface::approximate(
        &FitTarget {
            point: &saddle,
            weight: None,
        },
        su,
        sv,
        1e-9,
    )
    .unwrap();
    assert_eq!(fit.surface.count(), [4, 4]);
    assert!(fit.deviation < 1e-12);
}

#[test]
fn a_rational_target_in_the_space_is_reproduced_with_its_weights() {
    // The NURBS sphere patch fitted in its own space with its denominator
    // comes back exactly.
    let s = crate::surface::Surface::Sphere(crate::surface::Sphere {
        frame: crate::geom::Frame::WORLD,
        radius: 4.0,
    });
    let patch = BsplineSurface::from_surface(&s, [0.2, 2.0], [-0.5, 1.0])
        .unwrap()
        .surface;
    let point = |uv: DVec2| patch.eval(uv);
    let weight = |uv: DVec2| patch.denominator(uv);
    let fit = BsplineSurface::approximate(
        &FitTarget {
            point: &point,
            weight: Some(&weight),
        },
        patch.space(0),
        patch.space(1),
        1e-9,
    )
    .unwrap();
    assert_eq!(fit.surface.count(), patch.count());
    for (a, b) in fit.surface.points().iter().zip(patch.points()) {
        assert!(a.distance(*b) < 1e-9);
    }
    for (a, b) in fit
        .surface
        .weights()
        .unwrap()
        .iter()
        .zip(patch.weights().unwrap())
    {
        assert!((a - b).abs() < 1e-11);
    }
}

#[test]
fn grid_interpolation_passes_through_every_point() {
    for closed in [[false, false], [false, true]] {
        let (nu, nv) = (6, 9);
        let pts: Vec<Vec<DVec3>> = (0..nu)
            .map(|i| {
                (0..nv)
                    .map(|j| {
                        let a = TAU * j as f64 / nv as f64;
                        let r = 3.0 + 0.4 * (i as f64).sin();
                        if closed[1] {
                            DVec3::new(r * a.cos(), r * a.sin(), 2.0 * i as f64)
                        } else {
                            DVec3::new(i as f64 * 2.0, j as f64 * 1.5, (i * j) as f64 * 0.1)
                        }
                    })
                    .collect()
            })
            .collect();
        for par in [Parametrization::ChordLength, Parametrization::Centripetal] {
            let s = BsplineSurface::interpolate_grid(&pts, [3, 3], par, closed).unwrap();
            assert_eq!(s.periodic(), closed);
            // Every data point is hit at some parameters: the averaged ones.
            for row in &pts {
                for p in row {
                    let uv = s.project(*p);
                    assert!(s.eval(uv).distance(*p) < 1e-9, "{closed:?} {par:?}");
                }
            }
        }
    }
    // Too few points is refused.
    assert!(BsplineSurface::interpolate_grid(
        &[vec![DVec3::ZERO, DVec3::X]],
        [3, 3],
        Parametrization::ChordLength,
        [false, false]
    )
    .is_err());
}

#[test]
fn least_squares_grid_fit_pins_the_boundary_rows() {
    let su = KnotSpace::uniform(3, 0.0, 1.0, 3, false).unwrap();
    let sv = KnotSpace::uniform(3, 0.0, 2.0, 4, false).unwrap();
    let us = su.samples(5);
    let vs = sv.samples(5);
    let f = |u: f64, v: f64| DVec3::new(u, v, (3.0 * u).sin() * (2.0 * v).cos());
    let mut pts = Vec::new();
    for &u in &us {
        for &v in &vs {
            pts.push(f(u, v));
        }
    }
    let s = BsplineSurface::fit_grid(&su, &sv, &us, &vs, &pts).unwrap();
    // The corners are interpolated exactly; the fit is close everywhere.
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 2.0), (1.0, 2.0)] {
        assert!(s.eval(DVec2::new(u, v)).distance(f(u, v)) < 1e-12);
    }
    for uv in grid([0.0, 1.0], [0.0, 2.0], 20) {
        assert!(s.eval(uv).distance(f(uv.x, uv.y)) < 2e-2);
    }
}

/// Samples of a curve over its domain.
fn samples(c: &BsplineCurve, n: usize) -> Vec<DVec3> {
    let [a, b] = c.domain();
    (0..=n)
        .map(|k| c.eval(a + (b - a) * k as f64 / n as f64))
        .collect()
}

#[test]
fn compatible_curves_keep_their_shape() {
    let arc = BsplineCurve::circle_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 3.0, 0.0, 2.5).unwrap();
    let line = Bspline::line_segment(
        DVec3::new(0.0, 0.0, 5.0),
        DVec3::new(4.0, 1.0, 5.0),
        2.0,
        7.0,
    )
    .unwrap();
    let cubic = Bspline::interpolate(
        &[
            DVec3::new(0.0, 0.0, 9.0),
            DVec3::new(1.0, 2.0, 9.0),
            DVec3::new(3.0, 1.0, 9.0),
            DVec3::new(4.0, 3.0, 9.0),
            DVec3::new(6.0, 2.0, 9.0),
        ],
        &Interpolation::default(),
    )
    .unwrap();
    let curves = vec![arc, line, cubic];
    let c = make_compatible(&curves).unwrap();
    for x in &c {
        assert_eq!(x.degree(), 3);
        assert_eq!(x.knots(), c[0].knots());
        assert!(x.is_rational());
        assert_eq!(x.domain(), [0.0, 1.0]);
    }
    for (old, new) in curves.iter().zip(&c) {
        // Same points at the linearly mapped parameters.
        let [a, b] = old.domain();
        for k in 0..=40 {
            let t = k as f64 / 40.0;
            let d = old.eval(a + (b - a) * t).distance(new.eval(t));
            assert!(d < 1e-9, "{d}");
        }
    }
    // A chain joined into one curve passes through the same points.
    let a = Bspline::line_segment(DVec3::ZERO, DVec3::X, 0.0, 1.0).unwrap();
    let b = BsplineCurve::circle_arc(
        DVec3::new(1.0, 1.0, 0.0),
        -DVec3::Y,
        DVec3::X,
        1.0,
        0.0,
        FRAC_PI_2,
    )
    .unwrap();
    let j = join_chain(&[a.clone(), b.clone()], &[0.0, 0.3, 1.0], 1e-9).unwrap();
    for p in samples(&a, 10).into_iter().chain(samples(&b, 10)) {
        let (_, q) = j.closest(p);
        assert!(q.distance(p) < 1e-9);
    }
    assert!(j.eval(0.3).distance(DVec3::X) < 1e-12);
    assert!(join_chain(&[a.clone(), a], &[0.0, 0.5, 1.0], 1e-9).is_err());
}

fn circle(center: DVec3, r: f64) -> Section {
    let c = BsplineCurve::circle_arc(center, DVec3::X, DVec3::Y, r, 0.0, TAU).unwrap();
    Section::new(vec![c])
}

/// A square of half side `h` in the plane `z`, corners on the axes'
/// diagonals, starting at `(h, 0)` and running counter-clockwise in four
/// lines broken at its corners (`split`: each side in two lines).
fn square(z: f64, h: f64) -> Section {
    let p = [
        DVec3::new(h, -h, z),
        DVec3::new(h, h, z),
        DVec3::new(-h, h, z),
        DVec3::new(-h, -h, z),
    ];
    let mut segs = Vec::new();
    let start = DVec3::new(h, 0.0, z);
    let path = [start, p[1], p[2], p[3], p[0], start];
    for w in path.windows(2) {
        segs.push(Bspline::line_segment(w[0], w[1], 0.0, 1.0).unwrap());
    }
    Section::new(segs)
}

#[test]
fn skin_through_three_circles_is_a_surface_of_revolution() {
    let radii = [4.0, 6.0, 5.0];
    let zs = [0.0, 5.0, 12.0];
    let sections: Vec<Section> = (0..3).map(|k| circle(DVec3::Z * zs[k], radii[k])).collect();
    let s = skin(&sections, &SkinSpec::default()).unwrap();
    assert!(s.closed);
    assert_eq!(s.sections.len(), 3);
    let surf = &s.surface;
    // Through every section exactly.
    for k in 0..3 {
        for j in 0..=24 {
            let p = surf.eval(DVec2::new(j as f64 / 24.0, s.sections[k]));
            let r = DVec2::new(p.x, p.y).length();
            assert!((r - radii[k]).abs() < 1e-9 && (p.z - zs[k]).abs() < 1e-9);
        }
    }
    // Between sections every row is a circle about the axis: a surface of
    // revolution of the interpolated profile.
    for vi in 0..=30 {
        let v = vi as f64 / 30.0;
        let p0 = surf.eval(DVec2::new(0.0, v));
        let r0 = DVec2::new(p0.x, p0.y).length();
        for j in 0..=24 {
            let p = surf.eval(DVec2::new(j as f64 / 24.0, v));
            assert!((DVec2::new(p.x, p.y).length() - r0).abs() < 1e-9);
            assert!((p.z - p0.z).abs() < 1e-9);
        }
    }
    // Closed in u: the first and the last control columns coincide.
    let [nu, nv] = surf.count();
    for j in 0..nv {
        assert!(surf.point(0, j).distance(surf.point(nu - 1, j)) < 1e-12);
    }
    // A section in a plane square to the axis can be left square to it.
    let up = SkinSpec::default().with_ends(
        EndCondition::Direction(DVec3::Z),
        EndCondition::Direction(DVec3::Z),
    );
    let t = skin(&sections, &up).unwrap().surface;
    for j in 0..=8 {
        let [_, sv] = t.d1(DVec2::new(j as f64 / 8.0, 0.0));
        assert!(sv.normalize().dot(DVec3::Z) > 1.0 - 1e-12);
        let [_, sv] = t.d1(DVec2::new(j as f64 / 8.0, 1.0));
        assert!(sv.normalize().dot(DVec3::Z) > 1.0 - 1e-12);
    }
}

#[test]
fn skin_from_squares_to_a_circle_couples_corners_and_closes() {
    let circle_section = {
        // Five arcs that meet where the square's corners and start are.
        let a = [
            0.0,
            PI / 4.0,
            3.0 * PI / 4.0,
            5.0 * PI / 4.0,
            7.0 * PI / 4.0,
            TAU,
        ];
        let segs = a
            .windows(2)
            .map(|w| {
                BsplineCurve::circle_arc(DVec3::Z * 10.0, DVec3::X, DVec3::Y, 4.0, w[0], w[1])
                    .unwrap()
            })
            .collect();
        Section::new(segs)
    };
    let sections = vec![square(0.0, 3.0), square(4.0, 2.5), circle_section];
    for coupling in [Coupling::Ratio, Coupling::Vertex] {
        let s = skin(&sections, &SkinSpec::default().with_coupling(coupling)).unwrap();
        assert!(s.closed);
        let surf = &s.surface;
        // Through the sections: square sides and the circle.
        for k in 0..2 {
            let h = [3.0, 2.5][k];
            for j in 0..=40 {
                let p = surf.eval(DVec2::new(j as f64 / 40.0, s.sections[k]));
                assert!(
                    (p.x.abs().max(p.y.abs()) - h).abs() < 1e-9,
                    "{coupling:?} {p}"
                );
            }
        }
        for j in 0..=40 {
            let p = surf.eval(DVec2::new(j as f64 / 40.0, 1.0));
            assert!((DVec2::new(p.x, p.y).length() - 4.0).abs() < 1e-9);
        }
        if coupling == Coupling::Vertex {
            // Corners couple: the square's corner rows end on the circle at
            // the matching angle.
            assert_eq!(s.couplings.len(), 4);
            for (g, &u) in s.couplings.iter().enumerate() {
                let corner = surf.eval(DVec2::new(u, 0.0));
                let on_circle = surf.eval(DVec2::new(u, 1.0));
                let angle = on_circle.y.atan2(on_circle.x).rem_euclid(TAU);
                assert!((angle - (PI / 4.0 + FRAC_PI_2 * g as f64)).abs() < 1e-9);
                assert!((corner.x.abs() - 3.0).abs() < 1e-9 && (corner.y.abs() - 3.0).abs() < 1e-9);
            }
        }
    }
    // A section with a different number of vertices cannot couple them.
    let three = vec![square(0.0, 3.0), circle(DVec3::Z * 5.0, 2.0)];
    assert!(matches!(
        skin(&three, &SkinSpec::default().with_coupling(Coupling::Vertex)),
        Err(SkinError::CouplingCount {
            section: 1,
            found: 0,
            expected: 4
        })
    ));
    // Tangency coupling ignores the circle's smooth joints but needs the
    // square's four corners on every section.
    assert!(matches!(
        skin(
            &sections,
            &SkinSpec::default().with_coupling(Coupling::Tangency)
        ),
        Err(SkinError::CouplingCount {
            section: 2,
            found: 0,
            expected: 4
        })
    ));
}

#[test]
fn closing_points_and_orientation_of_closed_sections() {
    let a = square(0.0, 3.0);
    // The same square started at a corner and run the other way.
    let b = square(5.0, 3.0)
        .with_closing_point(DVec3::new(-3.0, 3.0, 5.0))
        .with_reversed(true);
    let s = skin(&[a.clone(), b], &SkinSpec::default()).unwrap();
    let p = s.surface.eval(DVec2::new(0.0, 1.0));
    assert!(p.distance(DVec3::new(-3.0, 3.0, 5.0)) < 1e-9);
    // Run backwards: at a small u the top section is at negative x.
    let q = s.surface.eval(DVec2::new(0.1, 1.0));
    assert!(q.distance(DVec3::new(-0.6, 3.0, 5.0)) < 1e-9, "{q}");
    // A closing point in the middle of a side splits it.
    let c = square(5.0, 3.0).with_closing_point(DVec3::new(0.0, 3.0, 5.0));
    let s = skin(&[a.clone(), c], &SkinSpec::default()).unwrap();
    assert!(
        s.surface
            .eval(DVec2::new(0.0, 1.0))
            .distance(DVec3::new(0.0, 3.0, 5.0))
            < 1e-9
    );
    // A closing point off the section is refused, and so is one on an
    // open section, and mixing open and closed sections.
    let off = square(5.0, 3.0).with_closing_point(DVec3::new(9.0, 9.0, 5.0));
    assert!(matches!(
        skin(&[a.clone(), off], &SkinSpec::default()),
        Err(SkinError::ClosingPoint { section: 1 })
    ));
    let open = Section::new(vec![
        Bspline::line_segment(DVec3::ZERO, DVec3::X, 0.0, 1.0).unwrap()
    ]);
    assert!(matches!(
        skin(&[a, open.clone()], &SkinSpec::default()),
        Err(SkinError::MixedClosure)
    ));
    assert!(matches!(
        skin(
            &[open.clone().with_closing_point(DVec3::ZERO), open.clone()],
            &SkinSpec::default()
        ),
        Err(SkinError::ClosingPoint { section: 0 })
    ));
    assert!(matches!(
        skin(&[open], &SkinSpec::default()),
        Err(SkinError::TooFewSections)
    ));
}

#[test]
fn open_skin_through_a_line_an_arc_and_a_spline() {
    let line = Section::new(vec![Bspline::line_segment(
        DVec3::new(-4.0, 0.0, 0.0),
        DVec3::new(4.0, 0.0, 0.0),
        0.0,
        1.0,
    )
    .unwrap()]);
    let arc = Section::from_curves(&[(
        crate::curve::Curve::Circle(crate::curve::Circle {
            center: DVec3::new(0.0, -2.0, 6.0),
            x: DVec3::X,
            y: DVec3::Y,
            radius: 4.0,
        }),
        0.0,
        PI,
    )])
    .unwrap()
    .with_reversed(true);
    let spline = Section::new(vec![Bspline::interpolate(
        &[
            DVec3::new(-4.0, 0.0, 12.0),
            DVec3::new(-1.0, 1.0, 12.0),
            DVec3::new(2.0, -1.0, 12.0),
            DVec3::new(4.0, 0.0, 12.0),
        ],
        &Interpolation::default(),
    )
    .unwrap()]);
    let s = skin(&[line, arc, spline], &SkinSpec::default()).unwrap();
    assert!(!s.closed);
    let surf = &s.surface;
    // The arc section is met exactly, from (-4, -2) over the top to (4, -2).
    for j in 0..=20 {
        let p = surf.eval(DVec2::new(j as f64 / 20.0, s.sections[1]));
        assert!(((p - DVec3::new(0.0, -2.0, 6.0)).length() - 4.0).abs() < 1e-9);
    }
    assert!(
        surf.eval(DVec2::new(0.0, s.sections[1]))
            .distance(DVec3::new(-4.0, -2.0, 6.0))
            < 1e-9
    );
}

#[test]
fn coons_patch_has_its_four_boundaries() {
    let c0 = Bspline::interpolate(
        &[
            DVec3::ZERO,
            DVec3::new(3.0, 0.0, 1.0),
            DVec3::new(6.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 0.5),
        ],
        &Interpolation::default(),
    )
    .unwrap();
    let c1 = Bspline::interpolate(
        &[
            DVec3::new(0.0, 8.0, 1.0),
            DVec3::new(5.0, 9.0, 2.0),
            DVec3::new(10.0, 8.0, 0.0),
        ],
        &Interpolation::default(),
    )
    .unwrap();
    let d0 = Bspline::line_segment(DVec3::ZERO, DVec3::new(0.0, 8.0, 1.0), 0.0, 1.0).unwrap();
    // A rational boundary: an arc from (10, 0, 0.5) to (10, 8, 0) is not
    // planar with those ends, so use a quarter ellipse in a plane through
    // them.
    let e = BsplineCurve::ellipse_arc(
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(0.0, 0.0, 0.5),
        DVec3::new(0.0, 8.0, 0.0),
        0.0,
        FRAC_PI_2,
    )
    .unwrap();
    let s = coons(&c0, &c1, &d0, &e).unwrap();
    let check = |c: &BsplineCurve, f: &dyn Fn(f64) -> DVec2, tol: f64| {
        let [a, b] = c.domain();
        for k in 0..=50 {
            let t = k as f64 / 50.0;
            let d = s.eval(f(t)).distance(c.eval(a + (b - a) * t));
            assert!(d < tol, "{d}");
        }
    };
    check(&c0, &|t| DVec2::new(t, 0.0), 1e-9);
    check(&c1, &|t| DVec2::new(t, 1.0), 1e-9);
    check(&d0, &|t| DVec2::new(0.0, t), 1e-9);
    // The rational side is met within its approximation (a tenth of the
    // modelling tolerance, at the same point: compare by distance).
    for k in 0..=50 {
        let p = s.eval(DVec2::new(1.0, k as f64 / 50.0));
        let (_, q) = e.closest(p);
        assert!(p.distance(q) < 2e-7);
    }
    // Corners that do not meet are refused.
    let far = Bspline::line_segment(
        DVec3::new(0.0, 0.0, 3.0),
        DVec3::new(0.0, 8.0, 1.0),
        0.0,
        1.0,
    )
    .unwrap();
    assert_eq!(coons(&c0, &c1, &far, &e), Err(SkinError::Corners));
}

/// A bicubic patch with a bump, 20 × 16.
fn bicubic() -> BsplineSurface {
    let k = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
    let mut pts = Vec::new();
    for i in 0..5 {
        for j in 0..5 {
            let h = [
                [0.0, 1.0, 2.0, 1.0, 0.0],
                [1.0, 3.0, 4.0, 2.0, 1.0],
                [0.5, 2.0, 5.0, 3.0, 0.0],
                [1.0, 2.0, 3.0, 1.0, 1.0],
                [0.0, 0.5, 1.0, 0.5, 0.0],
            ];
            pts.push(DVec3::new(5.0 * i as f64, 4.0 * j as f64, h[i][j]));
        }
    }
    BsplineSurface::new([3, 3], [k.clone(), k], [5, 5], pts, None).unwrap()
}

#[test]
fn offset_of_a_bicubic_patch_lies_at_the_distance_along_the_normals() {
    let s = bicubic();
    for d in [1.5, -0.8] {
        let o = s.offset(d).unwrap();
        assert!(o.deviation <= OFFSET_TOLERANCE);
        let off = &o.surface;
        // Same parameters over the old domain; grown into the extension.
        let [du, dv] = off.domain();
        assert!(du[0] < 0.0 && du[1] > 1.0 && dv[0] < 0.0 && dv[1] > 1.0);
        for uv in grid([0.0, 1.0], [0.0, 1.0], 23) {
            let q = s.eval(uv) + s.normal(uv) * d;
            assert!(
                off.eval(uv).distance(q) < 2.0 * OFFSET_TOLERANCE,
                "{d} {uv}"
            );
            // And as a distance: the old point is |d| from the offset.
            let back = off.project(s.eval(uv));
            assert!((off.eval(back).distance(s.eval(uv)) - d.abs()).abs() < 1e-6);
        }
    }
}

#[test]
fn offset_of_rational_and_periodic_surfaces() {
    // A NURBS sphere patch moved out by 2 lies on the sphere of radius 9.
    let sphere_surface = crate::surface::Surface::Sphere(crate::surface::Sphere {
        frame: crate::geom::Frame::WORLD,
        radius: 7.0,
    });
    let patch = BsplineSurface::from_surface(&sphere_surface, [0.3, 2.4], [-0.9, 1.1])
        .unwrap()
        .surface;
    // Outward or inward, depending on the patch's own normal.
    let out = patch
        .normal(DVec2::new(1.0, 0.0))
        .dot(patch.eval(DVec2::new(1.0, 0.0)))
        > 0.0;
    let d = if out { 2.0 } else { -2.0 };
    let o = patch.offset(d).unwrap().surface;
    for uv in grid([0.3, 2.4], [-0.9, 1.1], 15) {
        let st = patch.project(sphere(7.0, uv));
        assert!((o.eval(st).length() - 9.0).abs() < 2.0 * OFFSET_TOLERANCE);
    }
    // The periodic wavy tube keeps its period.
    let t = super::tests_surf::tube();
    let o = t.offset(0.5).unwrap().surface;
    assert_eq!(o.periodic(), t.periodic());
    for uv in grid([0.0, t.period(0).unwrap()], [0.0, 1.0], 19) {
        let q = t.eval(uv) + t.normal(uv) * 0.5;
        assert!(o.eval(uv).distance(q) < 2.0 * OFFSET_TOLERANCE);
    }
    let _ = wavy(false);
}

#[test]
fn offset_reaching_a_radius_of_curvature_is_refused() {
    let sphere_surface = crate::surface::Surface::Sphere(crate::surface::Sphere {
        frame: crate::geom::Frame::WORLD,
        radius: 3.0,
    });
    let patch = BsplineSurface::from_surface(&sphere_surface, [0.0, 1.5], [-0.5, 0.5])
        .unwrap()
        .surface;
    let out = patch
        .normal(DVec2::new(0.7, 0.0))
        .dot(patch.eval(DVec2::new(0.7, 0.0)))
        > 0.0;
    let inward = if out { -1.0 } else { 1.0 };
    match patch.offset(3.0 * inward) {
        Err(OffsetFitError::Vanishes { radius }) => {
            assert!((radius - 3.0).abs() < 1e-6, "{radius}")
        }
        r => panic!("{r:?}"),
    }
    // Just short of the radius (within the margin) is refused as well; well
    // short of it works.
    assert!(patch.offset(2.99 * inward).is_err());
    assert!(patch.offset(2.0 * inward).is_ok());
}

/// A swept fillet along a sampled spine has many pieces along it and few
/// across. Where the row count is past `MAX_FIT_COUNT`, that direction stays as
/// it is while the other one is refined.
#[test]
fn a_dense_direction_does_not_stop_the_other_from_being_refined() {
    let tube = |uv: DVec2| DVec3::new(100.0 * uv.x, 10.0 * uv.y.cos(), 10.0 * uv.y.sin());
    let su = KnotSpace::uniform(3, 0.0, 1.0, MAX_FIT_COUNT, false).unwrap();
    assert!(su.count() > MAX_FIT_COUNT);
    let sv = KnotSpace::uniform(3, 0.0, FRAC_PI_2, 1, false).unwrap();
    let tol = 1e-7;
    let fit = BsplineSurface::approximate(
        &FitTarget {
            point: &tube,
            weight: None,
        },
        su,
        sv,
        tol,
    )
    .unwrap();
    assert!(fit.deviation <= tol);
    assert_eq!(fit.surface.count()[0], MAX_FIT_COUNT + 3);
    assert!(fit.surface.count()[1] > 4);
}

/// A periodic space wraps the band of its normal equations into the corners;
/// the projector factorises the envelope (the band and the last rows), not the
/// whole matrix, so a closed fillet's offset with some 2000 coefficients along
/// it fits in milliseconds per round. A periodic element of the space is
/// reproduced: the projector of 1500 coefficients interpolates at its Greville
/// points.
#[test]
fn a_long_periodic_space_is_projected_through_its_envelope() {
    let n = 1500;
    let space = KnotSpace::uniform(3, 0.0, n as f64, n, true).unwrap();
    assert_eq!(space.count(), n);
    let section: Vec<DVec3> = (0..n)
        .map(|k| {
            let a = k as f64 * TAU / n as f64;
            let r = 6.0 + 0.8 * (7.0 * a).sin();
            DVec3::new(a.cos() * r, a.sin() * r, (3.0 * a).cos())
        })
        .collect();
    let knots: Vec<f64> = (0..=n).map(|k| k as f64).collect();
    let curve = BsplineCurve::periodic(3, &knots, section, None).unwrap();
    let us = space.greville();
    let projector = Projector::new(&space, &us).unwrap();
    let values: Vec<[f64; 4]> = us
        .iter()
        .map(|&u| {
            let p = curve.eval(u);
            [p.x, p.y, p.z, 1.0]
        })
        .collect();
    let coeffs = projector.apply(&values);
    // The coefficients are the curve's control points, up to where the
    // periodic numbering starts.
    let distinct: Vec<DVec3> = curve.points()[..n].to_vec();
    let at = |c: [f64; 4]| DVec3::new(c[0], c[1], c[2]);
    let shift = (0..n)
        .find(|&s| at(coeffs[0]).distance(distinct[s]) < 1e-9)
        .expect("the first coefficient is a control point");
    for (i, &c) in coeffs.iter().enumerate() {
        let e = at(c).distance(distinct[(i + shift) % n]);
        assert!(e < 1e-9, "coefficient {i}: {e}");
    }
}

/// A tolerance below the rounding of the sums: the length of a large wire
/// with many points once took hours.
#[test]
fn lengths_below_the_rounding_come_to_an_end() {
    for size in [250.0, 1000.0, 10_000.0] {
        let points: Vec<DVec2> = (0..=120)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 120.0;
                size * DVec2::new(a.cos(), 0.12 * a.sin() * (1.0 - 0.4 * a.cos()))
            })
            .collect();
        let c = Bspline::interpolate(&points, &Interpolation::default()).unwrap();
        let [a, b] = c.domain();
        let calls = std::cell::Cell::new(0usize);
        let speed = |t: f64| {
            calls.set(calls.get() + 1);
            c.ders(t)[1].length()
        };
        let whole: f64 = c.length_between(a, b, 1e-12);
        let polygon: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!(
            whole > polygon && whole < 1.001 * polygon,
            "{whole} {polygon}"
        );
        let one = integrate(&speed, a, a + (b - a) / 120.0, 1e-15);
        assert!(one > 0.0 && calls.get() < 20_000, "{} calls", calls.get());
    }
}
