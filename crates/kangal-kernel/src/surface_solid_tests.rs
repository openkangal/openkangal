// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thick Surface and Close Surface against reference values measured for
//! the same inputs.

use super::*;
use crate::body::{extract_faces, planar_sheet};
use crate::geom::Frame;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere};

/// The exact volume (the mesh of a sphere falls short by 0.4%).
fn volume(s: &Solid) -> f64 {
    crate::measure::solid_properties(s).expect("a solid").volume
}

/// What `f` makes, and how often its long loops asked whether to stop: a
/// measure of its work that does not depend on what else the computer does.
fn with_work<T>(f: impl FnOnce() -> T) -> (T, u64) {
    use std::sync::atomic::{AtomicU64, Ordering};
    let asked = std::sync::Arc::new(AtomicU64::new(0));
    let count = asked.clone();
    let check: crate::interrupt::Check = std::sync::Arc::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
        false
    });
    let made = crate::interrupt::run(Some(check), f).expect("nothing stops it");
    (made, asked.load(Ordering::Relaxed))
}

fn plate() -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let rect = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 20.0),
        DVec2::new(0.0, 20.0),
    ];
    let region = Region {
        outer: Loop::polygon(rect, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    planar_sheet(&plane, &[region]).unwrap()
}

fn faces_of(s: &Solid, f: impl Fn(&Surface) -> bool) -> Vec<FaceId> {
    (0..s.faces.len())
        .filter(|&k| f(&s.faces[k].surface))
        .collect()
}

#[test]
fn a_plate_thickened_two_and_one_has_the_volume_of_three() {
    // Reference: an 800 mm² surface, offsets 2 and 1: 2400 mm³.
    let t = thicken(&plate(), 2.0, 1.0).unwrap();
    assert!((volume(&t.solid) - 2400.0).abs() < 1e-6);
    check_solid(&t.solid).unwrap();
    assert!(t.faces.contains(&SlabFace::Front { face: 0 }));
    assert!(t.faces.contains(&SlabFace::Back { face: 0 }));
}

#[test]
fn a_cylinder_wall_thickened_outward_and_inward() {
    let cyl = make_cylinder(&Frame::WORLD, 10.0, 20.0).unwrap();
    let side = faces_of(&cyl, |s| matches!(s, Surface::Cylinder(_)));
    let sheet = extract_faces(&cyl, &side).unwrap().sheet;
    let t = thicken(&sheet, 2.0, 1.0).unwrap();
    // Reference: π·20·(12² − 9²) = 3958.41.
    let want = std::f64::consts::PI * 20.0 * (144.0 - 81.0);
    assert!((volume(&t.solid) - want).abs() < 2e-3 * want);
}

/// A cone's wall thickened 1 each way is its section (the slant length by 2,
/// square to the wall) turned about the axis: by Pappus, 2π · 7.5 · √125 · 2.
#[test]
fn a_cone_wall_thickened_both_ways() {
    let cone = make_cone(&Frame::WORLD, 10.0, 5.0, 10.0).unwrap();
    let side = faces_of(&cone, |s| matches!(s, Surface::Cone(_)));
    let sheet = extract_faces(&cone, &side).unwrap().sheet;
    let t = thicken(&sheet, 1.0, 1.0).unwrap();
    check_solid(&t.solid).unwrap();
    let want = std::f64::consts::TAU * 7.5 * 125f64.sqrt() * 2.0;
    assert!((volume(&t.solid) - want).abs() < 1e-3 * want);
}

/// A sphere thickened 2 out and 1 in is the shell between radii 12 and 9.
#[test]
fn a_sphere_thickened_is_a_hollow_ball() {
    let ball = make_sphere(&Frame::WORLD, 10.0).unwrap();
    let all: Vec<FaceId> = (0..ball.faces.len()).collect();
    let sheet = extract_faces(&ball, &all).unwrap().sheet;
    let t = thicken(&sheet, 2.0, 1.0).unwrap();
    check_solid(&t.solid).unwrap();
    let want = 4.0 / 3.0 * std::f64::consts::PI * (12f64.powi(3) - 9f64.powi(3));
    assert!((volume(&t.solid) - want).abs() < 1e-3 * want);
}

#[test]
fn no_thickness_is_refused() {
    assert_eq!(
        thicken(&plate(), 1.0, -1.0).unwrap_err(),
        ThickenError::BadThickness
    );
}

#[test]
fn a_closed_sphere_sheet_becomes_its_ball() {
    let ball = make_sphere(&Frame::WORLD, 10.0).unwrap();
    let all: Vec<FaceId> = (0..ball.faces.len()).collect();
    let sheet = extract_faces(&ball, &all).unwrap().sheet;
    let c = close(&sheet).unwrap();
    assert_eq!(c.caps, 0);
    // Reference: 4188.79.
    let v = volume(&c.solid);
    assert!((v - 4188.79).abs() < 2e-3 * 4188.79, "{v}");
}

#[test]
fn an_open_tube_is_capped_at_both_ends() {
    let cyl = make_cylinder(&Frame::WORLD, 5.0, 20.0).unwrap();
    let side = faces_of(&cyl, |s| matches!(s, Surface::Cylinder(_)));
    let sheet = extract_faces(&cyl, &side).unwrap().sheet;
    let c = close(&sheet).unwrap();
    assert_eq!(c.caps, 2);
    // Reference: 1570.80.
    assert!((volume(&c.solid) - 1570.80).abs() < 2e-3 * 1570.80);
}

#[test]
fn a_flat_plate_cannot_be_closed_into_a_solid() {
    assert!(close(&plate()).is_err());
}

/// The three faces of a cube at one corner leave a skew hexagon open; it is
/// filled like Fill does it and the corner becomes a solid inside the cube.
#[test]
fn a_skew_opening_is_filled() {
    let cube = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let corner = (0..cube.faces.len())
        .filter(|&k| {
            let n = cube.faces[k].normal(DVec2::ZERO);
            n.x + n.y + n.z < 0.0
        })
        .collect::<Vec<_>>();
    assert_eq!(corner.len(), 3);
    let sheet = extract_faces(&cube, &corner).unwrap().sheet;
    let c = close(&sheet).unwrap();
    assert_eq!(c.caps, 1);
    check_solid(&c.solid).unwrap();
    let v = volume(&c.solid);
    assert!(v > 0.0 && v < 1000.0, "{v}");
}

/// A free-form patch (a flat Coons patch of four lines, 10 by 10) thickened 1
/// each way is a 10 x 10 x 2 block.
#[test]
fn a_free_form_patch_is_thickened() {
    use crate::bspline::{coons, BsplineCurve};
    let l = |a: DVec3, b: DVec3| BsplineCurve::line_segment(a, b, 0.0, 1.0).unwrap();
    let (p00, p10, p01, p11) = (
        DVec3::ZERO,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(0.0, 10.0, 0.0),
        DVec3::new(10.0, 10.0, 0.0),
    );
    let patch = coons(&l(p00, p10), &l(p01, p11), &l(p00, p01), &l(p10, p11)).unwrap();
    let sheet = crate::gsd_surface::grid_sheet(&[vec![patch]], false, false).unwrap();
    let t = thicken(&sheet, 1.0, 1.0).unwrap();
    check_solid(&t.solid).unwrap();
    assert_eq!(t.solid.faces.len(), 6);
    assert!(
        (volume(&t.solid) - 200.0).abs() < 1e-3,
        "{}",
        volume(&t.solid)
    );
}

/// A thin rib: a spline through nine points rising 180 and turning a quarter
/// round a bulging radius of about 80, piped with radius 2 and capped. The
/// orientation check needs no fine mesh of its two long thin tube faces.
#[test]
fn a_thin_pipe_along_a_long_spline_is_closed_quickly() {
    use crate::bspline::{BsplineCurve, Interpolation};
    use crate::curve::Curve;
    use std::sync::Arc;
    let pts: Vec<DVec3> = (0..=8)
        .map(|k| {
            let t = k as f64 / 8.0;
            let r = 80.0 * (1.0 - 0.4 * t) + 12.0 * (t * std::f64::consts::PI).sin();
            let a = (90.0 * t).to_radians();
            DVec3::new(r * a.cos(), r * a.sin(), 180.0 * t)
        })
        .collect();
    let b = BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap();
    let dom = b.domain();
    let length = b.length();
    let chain = crate::gsd_surface::chain(&[(Curve::Bspline(Arc::new(b)), dom)]).unwrap();
    let t = std::time::Instant::now();
    let sheet = crate::gsd_surface::sweep_circle(&chain, 2.0).unwrap();
    let swept = t.elapsed();
    let t = std::time::Instant::now();
    let c = close(&sheet).unwrap();
    let closed = t.elapsed();
    let t = std::time::Instant::now();
    let mesh = tessellate(&c.solid);
    let meshed = t.elapsed();
    eprintln!(
        "pipe r2 along {length:.0}: sweep {swept:?}, close {closed:?}, mesh {meshed:?} ({} triangles)",
        mesh.tris.len()
    );
    assert_eq!(c.caps, 2);
    let want = std::f64::consts::PI * 4.0 * length;
    let v = volume(&c.solid);
    assert!((v - want).abs() < 1e-3 * want, "{v} != {want}");
    assert!(closed < std::time::Duration::from_secs(5), "{closed:?}");
}

/// A wire of 1.15 radius through fourteen points that sway from side to side.
/// Which way its faces look is told without a fine mesh of the tube.
#[test]
fn a_wire_through_many_points_has_a_light_mesh() {
    use crate::bspline::{BsplineCurve, Interpolation};
    use crate::curve::Curve;
    use std::sync::Arc;
    let sway = [
        0.0, 2.1, 4.2, 1.8, 3.9, 6.0, 3.6, 5.7, 7.8, 5.4, 7.5, 9.6, 7.2, 9.3,
    ];
    let pts: Vec<DVec3> = (sway.iter().enumerate())
        .map(|(k, &y)| DVec3::new(250.0 - 18.0 * k as f64, y, 3.0 - 2.0 * k as f64))
        .collect();
    let b = BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap();
    let (dom, length) = (b.domain(), b.length());
    let chain = crate::gsd_surface::chain(&[(Curve::Bspline(Arc::new(b)), dom)]).unwrap();
    let c = close(&crate::gsd_surface::sweep_circle(&chain, 1.15).unwrap()).unwrap();
    let triangles = tessellate(&c.solid).tris.len();
    assert!(triangles < 32_000, "{triangles}");
    let want = std::f64::consts::PI * 1.15 * 1.15 * length;
    let v = volume(&c.solid);
    assert!((v - want).abs() < 1e-3 * want, "{v} != {want}");
}

/// A volute: a circle growing along a spiral, two faces that meet smoothly
/// along their whole length, which no union of their slabs can decide.
#[test]
fn a_tube_of_two_smooth_halves_gets_its_wall() {
    use crate::bspline::{BsplineCurve, Interpolation};
    use crate::curve::Curve;
    use std::sync::Arc;
    let pts: Vec<DVec3> = (0..=24)
        .map(|k| {
            let a = 5.5 * k as f64 / 24.0;
            DVec3::new((49.0 + 2.0 * a) * a.cos(), (49.0 + 2.0 * a) * a.sin(), 0.0)
        })
        .collect();
    let b = BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap();
    let (dom, length) = (b.domain(), b.length());
    let center = Curve::Bspline(Arc::new(b));
    let chain = crate::gsd_surface::chain(&[(center.clone(), dom)]).unwrap();
    let sheet = crate::gsd_surface::sweep_circle(&chain, 8.0).unwrap();
    assert!(sheet.faces.len() > 1);
    // Between the stations too the pipe keeps its radius.
    let Surface::Bspline(half) = &sheet.faces[0].surface else {
        panic!("a free-form pipe");
    };
    let [[u0, u1], [v0, v1]] = half.domain();
    for k in 0..=500 {
        let v = v0 + (v1 - v0) * k as f64 / 500.0;
        let p = half.eval(glam::DVec2::new(u0 + 0.43 * (u1 - u0), v));
        let r = p.distance(center.eval(center.project_in(p, dom[0], dom[1])));
        assert!((r - 8.0).abs() < 1.5e-3, "{r} at {v}");
    }
    for (front, back, ring) in [
        (2.5, 0.0, 10.5f64.powi(2) - 64.0),
        (0.5, 1.0, 8.5f64.powi(2) - 49.0),
    ] {
        let (made, work) = with_work(|| thicken(&sheet, front, back).unwrap());
        // In one piece it asks about 900 times, united from slabs over 2100.
        assert!(work < 1500, "{work}");
        // Two faces in front, two behind, two half rings at each end.
        assert_eq!(made.solid.faces.len(), 8);
        let rings = faces_of(&made.solid, |s| matches!(s, Surface::Plane(_)));
        assert_eq!(rings.len(), 4);
        // The section is square to the curve through its centre (Pappus).
        let want = std::f64::consts::PI * ring * length;
        let v = volume(&made.solid);
        assert!((v - want).abs() < 1e-3 * want, "{v} != {want}");
    }
}

/// A scroll whose end, extended, passes over its own start. A point of the one
/// must not get the parameters of the other, or no union with a flat or round
/// body is found.
#[test]
fn a_scroll_joins_the_body_it_runs_round() {
    use crate::bspline::{BsplineCurve, Interpolation};
    use crate::curve::Curve;
    use std::sync::Arc;
    let end = 350f64.to_radians();
    let pts: Vec<DVec3> = (0..=70)
        .map(|k| {
            let a = end * k as f64 / 70.0;
            let r = 49.0 + 10.0 * a / end;
            DVec3::new(r * a.cos(), r * a.sin(), 6.0)
        })
        .collect();
    let b = BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap();
    let dom = b.domain();
    let chain = crate::gsd_surface::chain(&[(Curve::Bspline(Arc::new(b)), dom)]).unwrap();
    let sheet = crate::gsd_surface::sweep_circle_law(&chain, &|t| 6.5 + 10.0 * t).unwrap();
    let Surface::Bspline(half) = &sheet.faces[0].surface else {
        panic!("a free-form pipe");
    };
    let past = glam::DVec2::new(0.4 * half.domain()[0][1], 1.0 + 0.4 * half.extension(1));
    let p = half.eval(past);
    assert!(half.eval(half.project(p)).distance(p) < 1e-6);

    let scroll = close(&sheet).unwrap().solid;
    let disc = crate::primitive::make_cylinder(&crate::geom::Frame::WORLD, 49.0, 12.0).unwrap();
    let one = |r: crate::boolean::BooleanResult| volume(r.solid().expect("one solid"));
    let both = one(crate::boolean::unite(&scroll, &disc).unwrap());
    let shared = one(crate::boolean::intersect(&scroll, &disc).unwrap());
    let sum = volume(&scroll) + volume(&disc);
    assert!(
        (both + shared - sum).abs() < 1e-6 * sum,
        "{both} + {shared} != {sum}"
    );
}

/// Two walls at a right angle, 40 and 30 long and 20 high: the first is 2
/// thick, the second 4 by offsets of its own.
#[test]
fn a_wall_of_two_faces_with_a_thickness_each() {
    let block = make_box(&Frame::WORLD, 40.0, 30.0, 20.0).unwrap();
    let walls = faces_of(&block, |s| {
        let Surface::Plane(p) = s else { return false };
        let n = p.normal();
        (n.y.abs() > 0.5 && p.origin.y.abs() < 1e-9)
            || (n.x.abs() > 0.5 && (p.origin.x - 40.0).abs() < 1e-9)
    });
    assert_eq!(walls.len(), 2);
    let sheet = extract_faces(&block, &walls).unwrap().sheet;
    let across = (0..2)
        .find(|&f| matches!(&sheet.faces[f].surface, Surface::Plane(p) if p.normal().x.abs() > 0.5))
        .unwrap();
    let t = thicken_faces(&sheet, 1.0, 1.0, &[(across, [2.0, 2.0])], WallCorners::Open).unwrap();
    println!("volume {}", volume(&t.solid));
    // 40 x 2 and 30 x 4, less the 2 x 1 they share, 20 high.
    assert!((volume(&t.solid) - 20.0 * (80.0 + 120.0 - 2.0)).abs() < 1e-6);
    assert_eq!(t.solid.faces.len(), t.faces.len());
    let same = thicken_faces(&sheet, 1.0, 1.0, &[(across, [1.0, 1.0])], WallCorners::Open).unwrap();
    let plain = thicken(&sheet, 1.0, 1.0).unwrap();
    assert!((volume(&same.solid) - volume(&plain.solid)).abs() < 1e-9);
    assert_eq!(
        thicken_faces(
            &sheet,
            1.0,
            1.0,
            &[(across, [1.0, -1.0])],
            WallCorners::Open
        )
        .unwrap_err(),
        ThickenError::BadThickness
    );
}
