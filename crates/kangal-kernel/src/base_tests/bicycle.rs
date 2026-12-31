// SPDX-License-Identifier: AGPL-3.0-or-later
//! Booleans of thin tubes: a stem swept from the axis of a hollow steerer clamp
//! (an oblique sweep with a thin elliptic side), and two concentric tubes swept
//! along one bent bar.

use crate::boolean::*;
use crate::brep::Solid;
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::prism::prism_along;
use crate::profile::{find_loops, regions, Curve2, Region};
use crate::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec};
use crate::testing::valid;
use glam::{DVec2, DVec3};
use std::time::{Duration, Instant};

/// Generous: these cases take well under a second in an optimised build.
const BOUND: Duration = Duration::from_secs(60);

/// For the free-form cases still slow (run by hand).
const SLOW_BOUND: Duration = Duration::from_secs(300);

fn xy() -> Plane {
    Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    }
}

fn circles(radii: &[f64]) -> Vec<Region> {
    let curves: Vec<Curve2> = radii
        .iter()
        .map(|&radius| Curve2::Circle {
            center: DVec2::ZERO,
            radius,
        })
        .collect();
    regions(&find_loops(&curves, 1e-9))
}

fn line(a: DVec3, b: DVec3) -> CenterCurve {
    CenterCurve {
        segs: vec![PathSeg::Line { a, b }],
        closed: false,
    }
}

fn vol(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// The steerer clamp: an R18 tube with a R14.3 bore, 40 long, centred on
/// the origin, its axis 18 degrees from z in the zx plane; a Rib of a
/// circle on the xy plane with Thick Profile, the profile moved to the
/// path.
fn clamp() -> Solid {
    let a = 72f64.to_radians();
    let d = DVec3::new(-a.cos(), 0.0, a.sin());
    let spec = SweepSpec::new(Control::Pulling(DVec3::Y)).with_move_to_path(true);
    sweep(
        &xy(),
        &circles(&[18.0, 14.3]),
        &line(-20.0 * d, 20.0 * d),
        &spec,
    )
    .unwrap()
    .solid
}

/// Unite, subtract and intersect `b` with `a` within `bound` each; every
/// result valid (deep check) and the volumes consistent.
fn identities(name: &str, a: &Solid, b: &Solid, bound: Duration) {
    let mut v = [0.0; 3];
    for (k, op) in [Operation::Unite, Operation::Subtract, Operation::Intersect]
        .into_iter()
        .enumerate()
    {
        let t = Instant::now();
        let r = boolean(op, a, b).unwrap_or_else(|e| panic!("{name} {op:?}: {e}"));
        let took = t.elapsed();
        eprintln!("{name} {op:?}: {took:?}");
        assert!(took < bound, "{name} {op:?} took {took:?}");
        let s = valid(&r, a, b).unwrap_or_else(|| panic!("{name} {op:?}: empty"));
        assert_eq!(crate::check::check_solid_deep(&s), Ok(()), "{name} {op:?}");
        v[k] = vol(&s);
    }
    let (va, vb) = (vol(a), vol(b));
    let [u, d, i] = v;
    assert!(i > 0.0 && i < vb, "{name}: common {i} of {vb}");
    assert!(
        (u - (va + vb - i)).abs() < 1e-5 * u,
        "{name}: {u} {va} {vb} {i}"
    );
    assert!((d - (va - i)).abs() < 1e-5 * va, "{name}: {d} {va} {i}");
}

/// The stem along a gentle arc (R 1000) with Keep angle: a thin elliptic
/// B-spline tube, whose intersections with the clamp are marched. The
/// step followed the sharp ends of the ellipse all the way round before
/// (thousands of points, minutes).
#[test]
#[ignore = "slow: the union about 30 s in an optimised test build, its deep check about 4 min (the union 80 s before the curves were traced on the sweep, over 400 s before the local marching step); open"]
fn a_b_spline_stem_from_the_axis_of_a_hollow_clamp_unites() {
    let clamp = clamp();
    let end = DVec3::new(100.0, 0.0, 10.0);
    let r = 1000.0;
    let mid = 0.5 * end;
    let center = mid + DVec3::Y * (r * r - mid.length_squared()).sqrt();
    let (u, w) = (-center, end - center);
    let path = CenterCurve {
        segs: vec![PathSeg::Arc {
            center,
            axis: u.cross(w).normalize(),
            start: DVec3::ZERO,
            angle: u.normalize().dot(w.normalize()).clamp(-1.0, 1.0).acos(),
        }],
        closed: false,
    };
    let stem = sweep(
        &xy(),
        &circles(&[16.0]),
        &path,
        &SweepSpec::new(Control::KeepAngle),
    )
    .unwrap();
    assert!(stem.approximate, "a B-spline sweep");
    let t = Instant::now();
    let r = unite(&clamp, &stem.solid).expect("unite");
    eprintln!("b-spline stem Unite: {:?}", t.elapsed());
    assert!(t.elapsed() < SLOW_BOUND, "took {:?}", t.elapsed());
    let s = valid(&r, &clamp, &stem.solid).expect("material");
    assert_eq!(crate::check::check_solid_deep(&s), Ok(()));
}

/// The stem from the clamp's axis to the bar at (100, 0, 10): its start
/// cap in the bore, its side through both walls of the clamp. The final
/// rib (profile moved to the path) is a cylinder: closed forms, fast.
#[test]
fn a_stem_from_the_axis_of_a_hollow_clamp_unites_in_seconds() {
    let clamp = clamp();
    let end = DVec3::new(100.0, 0.0, 10.0);
    let path = line(DVec3::ZERO, end);
    let moved = SweepSpec::new(Control::Pulling(DVec3::Y)).with_move_to_path(true);
    let moved = sweep(&xy(), &circles(&[16.0]), &path, &moved).unwrap();
    identities("moved to the path", &clamp, &moved.solid, BOUND);
}

/// A circle swept along an oblique line with the profile left on the xy plane
/// is a thin elliptic tube (16 by 1.6 across); an oblique pad of the circle is
/// the same tube. Both are an oblique prism, and its side against the clamp's
/// cylinders is solved along the profile in closed form.
#[test]
fn an_oblique_stem_from_the_axis_of_a_hollow_clamp_unites() {
    let clamp = clamp();
    let end = DVec3::new(100.0, 0.0, 10.0);
    let profile = circles(&[16.0]);
    let kept = sweep(
        &xy(),
        &profile,
        &line(DVec3::ZERO, end),
        &SweepSpec::new(Control::KeepAngle),
    )
    .unwrap();
    // A profile translated along a line: an oblique prism, exact.
    assert!(!kept.approximate, "an oblique prism");
    identities("kept angle", &clamp, &kept.solid, BOUND);
    let (padded, _) = prism_along(&xy(), &profile, 0.0, end.length(), end.normalize());
    identities("oblique pad", &clamp, &padded, BOUND);
}

/// Line, R60 arc, line, R60 arc, line through the handlebar's four points.
fn bent_bar() -> CenterCurve {
    let p = [
        DVec3::new(40.0, -300.0, 40.0),
        DVec3::new(100.0, -200.0, 10.0),
        DVec3::new(100.0, 200.0, 10.0),
        DVec3::new(40.0, 300.0, 40.0),
    ];
    let r = 60.0;
    let mut segs = Vec::new();
    let mut from = p[0];
    for k in 1..3 {
        let u = (p[k] - p[k - 1]).normalize();
        let w = (p[k + 1] - p[k]).normalize();
        let theta = u.dot(w).clamp(-1.0, 1.0).acos();
        let d = r * (theta / 2.0).tan();
        let (t1, t2) = (p[k] - u * d, p[k] + w * d);
        let center = p[k] + (w - u).normalize() * (r / (theta / 2.0).cos());
        segs.push(PathSeg::Line { a: from, b: t1 });
        segs.push(PathSeg::Arc {
            center,
            axis: u.cross(w).normalize(),
            start: t1,
            angle: theta,
        });
        from = t2;
    }
    segs.push(PathSeg::Line { a: from, b: p[3] });
    CenterCurve {
        segs,
        closed: false,
    }
}

/// A d 33 grip swept along the whole bent bar over the d 22.2 bar swept
/// along it: the two concentric tubes unite into the outer one.
#[test]
fn concentric_sweeps_along_one_bent_bar_unite_into_the_outer_one() {
    let spec = SweepSpec::new(Control::Pulling(DVec3::Z)).with_move_to_path(true);
    let path = bent_bar();
    let bar = sweep(&xy(), &circles(&[11.1]), &path, &spec).unwrap().solid;
    let grip = sweep(&xy(), &circles(&[16.5]), &path, &spec).unwrap().solid;
    for (name, a, b) in [("bar, grip", &bar, &grip), ("grip, bar", &grip, &bar)] {
        let t = Instant::now();
        let r = unite(a, b).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(t.elapsed() < BOUND, "{name} took {:?}", t.elapsed());
        let s = valid(&r, a, b).expect("material");
        assert_eq!(crate::check::check_solid_deep(&s), Ok(()), "{name}");
        let (v, outer) = (vol(&s), vol(&grip));
        assert!((v - outer).abs() < 1e-6 * outer, "{name}: {v} != {outer}");
    }
}

/// The grip as first built: a d 33 tube along a short line on the bar's
/// first straight (from 3 past its start to just over half of it), then a
/// d 33 tube along the whole bent bar. The two share a cylinder; the long
/// one's first bend is a torus tangent to the short one's cylinder along
/// the circle where the bend begins, which lies beyond the short tube.
#[test]
fn a_tube_along_a_bent_bar_unites_with_a_coaxial_tube_on_its_straight() {
    let spec = SweepSpec::new(Control::Pulling(DVec3::Z)).with_move_to_path(true);
    let profile = circles(&[16.5]);
    let path = bent_bar();
    let (a, b) = (
        DVec3::new(38.5, -302.5, 40.75),
        DVec3::new(73.0, -245.0, 23.5),
    );
    let long = sweep(&xy(), &profile, &path, &spec).unwrap().solid;
    let short = sweep(&xy(), &profile, &line(a, b), &spec).unwrap().solid;
    let bar = sweep(&xy(), &circles(&[11.1]), &path, &spec).unwrap().solid;
    let body = valid(&unite(&bar, &short).unwrap(), &bar, &short).unwrap();
    // The short tube sticks out of the long one's start cap by 3.
    let over = std::f64::consts::PI * 16.5 * 16.5 * a.distance(DVec3::new(40.0, -300.0, 40.0));
    let want = vol(&long) + over;
    for (name, x, y) in [
        ("short, long", &short, &long),
        ("long, short", &long, &short),
        ("body, long", &body, &long),
    ] {
        let t = Instant::now();
        let r = unite(x, y).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(t.elapsed() < BOUND, "{name} took {:?}", t.elapsed());
        let s = valid(&r, x, y).expect("material");
        assert_eq!(crate::check::check_solid_deep(&s), Ok(()), "{name}");
        let v = vol(&s);
        assert!((v - want).abs() < 1e-6 * want, "{name}: {v} != {want}");
    }
}

/// One chain link at x = `x0` (the run along x, the chain line at y 43):
/// a roller Ø7.8 over y 38.2..47.8 and two plates (slots R4.5 to the next
/// roller, 1.2 thick at y 37.9..39.1 and 46.9..48.1).
fn chain_link(x0: f64) -> [Solid; 3] {
    use crate::geom::Frame;
    let pitch = 12.7;
    let f = Frame::new(DVec3::new(x0, 38.2, 0.0), DVec3::Y, DVec3::X).unwrap();
    let roller = crate::primitive::make_cylinder(&f, 3.9, 9.6).unwrap();
    // (u, v) = (z, x): the plane's normal z × x is +y.
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Z,
        y: DVec3::X,
    };
    let (x1, r) = (x0 + pitch, 4.5);
    let v = |u: f64, v: f64| DVec2::new(u, v);
    let slot = vec![
        Curve2::Line {
            a: v(r, x0),
            b: v(r, x1),
        },
        Curve2::Arc {
            center: v(0.0, x1),
            start: v(r, x1),
            end: v(-r, x1),
        },
        Curve2::Line {
            a: v(-r, x1),
            b: v(-r, x0),
        },
        Curve2::Arc {
            center: v(0.0, x0),
            start: v(-r, x0),
            end: v(r, x0),
        },
    ];
    let rs = regions(&find_loops(&slot, 1e-9));
    let plate = |h0: f64| crate::prism::prism(&plane, &rs, h0, h0 + 1.2).0;
    [roller, plate(46.9), plate(37.9)]
}

/// A chain run: 32 links patterned along x at the 12.7 pitch, each plate
/// overlapping the next link's (Rectangular Pattern with overlapping instances:
/// applied in order, a roller then its two plates side by side, as the
/// pattern's batches do).
#[test]
fn a_chain_run_of_overlapping_links_unites_in_order() {
    let solid = |r: BooleanResult| match r {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty"),
    };
    let t = Instant::now();
    let mut body: Option<Solid> = None;
    let n = 32;
    for k in 0..n {
        let [roller, a, b] = chain_link(12.7 * k as f64);
        let plates = Solid::side_by_side(&[&a, &b]);
        for tool in [roller, plates] {
            body = Some(match body {
                None => tool,
                Some(s) => solid(unite(&s, &tool).expect("unite")),
            });
        }
    }
    let took = t.elapsed();
    let body = body.unwrap();
    eprintln!("chain of {n}: {took:?}, {} faces", body.faces.len());
    assert_eq!(crate::check::check_solid_deep(&body), Ok(()));
    assert!(took < BOUND, "{took:?}");
}
