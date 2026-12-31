// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known answers of docs/design/bent-light.md: closed forms of prisms,
//! gratings, two mirrors, a mirror that leans and a rhomb.

use super::*;
use crate::layers::Swing;

const GLASS: f64 = 1.5168;
const CLEAR: Does = Does::Through(Coating::Bare);
const MIRROR: Does = Does::Mirror(1.0);
const RED: f64 = 632.8;

fn about(axis: DVec3, degrees: f64) -> DMat3 {
    DMat3::from_axis_angle(axis, degrees.to_radians())
}

/// Air and glass.
fn light(nm: f64) -> Light<'static> {
    Light {
        nm,
        indices: &[1.0, GLASS],
        losses: &[0.0, 0.0],
    }
}

fn flat(at: DVec3, axes: DMat3, does: Does) -> Face {
    Face::new(at, axes, Profile::plane(), does)
}

fn towards(degrees: f64) -> DVec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    DVec3::new(s, 0.0, c)
}

fn prism() -> BentPath {
    let of = |z: f64, lean: f64| {
        let axes = about(DVec3::X, lean);
        flat(DVec3::Z * z, axes, CLEAR)
    };
    BentPath {
        faces: vec![of(0.0, 30.0).between(0, 1), of(10.0, -30.0).between(1, 0)],
    }
}

/// How far light is turned that meets the first face at `degrees`.
fn turn(degrees: f64) -> f64 {
    let normal = about(DVec3::X, 30.0) * DVec3::Z;
    let ray = Ray::new(DVec3::ZERO, about(DVec3::X, degrees) * normal);
    // On the wrong side it cannot get out again.
    let Ok(walk) = prism().trace(&ray, &light(550.0), false) else {
        return f64::INFINITY;
    };
    ray.along.dot(walk.ends.along).acos().to_degrees()
}

/// The least turn is 2·asin(n·sin 30°) - 60°.
#[test]
fn a_prism_turns_light_least_when_it_goes_through_evenly() {
    let closed = 2.0 * (GLASS * 0.5).asin().to_degrees() - 60.0;
    assert!((closed - 38.646_695).abs() < 1e-6);
    let best = 49.323_347;
    // Which way round the light leans is seen by trying both.
    let side = if turn(best) < turn(-best) { 1.0 } else { -1.0 };
    assert!((turn(side * best) - closed).abs() < 1e-6);
    for off in [-1.0, 1.0] {
        assert!(turn(side * (best + off)) > closed + 1e-3);
    }
}

fn grating(order: i32) -> BentPath {
    let mut face = flat(DVec3::ZERO, DMat3::IDENTITY, MIRROR);
    face.lines = Some(Lines {
        per_mm: 600.0,
        order,
    });
    BentPath { faces: vec![face] }
}

/// The angle in the plane across the lines, and out of it.
fn sent(order: i32, along: DVec3) -> Option<[f64; 2]> {
    let ray = Ray::new(-along, along);
    let walk = grating(order).trace(&ray, &light(RED), true).ok()?;
    let d = walk.ends.along;
    Some([d.x.atan2(-d.z), d.y.asin()].map(f64::to_degrees))
}

#[test]
fn a_grating_sends_each_order_its_own_way() {
    let near = |found: Option<[f64; 2]>, want: [f64; 2]| {
        let found = found.unwrap();
        for (a, b) in found.iter().zip(want) {
            assert!((a - b).abs() < 1e-5, "{found:?} {want:?}");
        }
    };
    near(sent(1, DVec3::Z), [22.313_863, 0.0]);
    let lean = towards(20.0);
    let orders = [(-2, -24.666_76), (-1, -2.158_26), (0, 20.0), (1, 46.195_03)];
    for (order, want) in orders {
        near(sent(order, lean), [want, 0.0]);
    }
    let none = grating(2).trace(&Ray::new(-lean, lean), &light(RED), true);
    assert_eq!(none.unwrap_err(), Ends::NoOrder(0));
    // Turned out of the plane across the lines by 35 degrees.
    let (s, c) = 35f64.to_radians().sin_cos();
    let out = DVec3::new(lean.x * c, lean.x * s, lean.z);
    let orders = [
        (-2, -29.254_47),
        (-1, -5.824_72),
        (0, 16.601_79),
        (1, 42.292_99),
    ];
    for (order, want) in orders {
        near(sent(order, out), [want, 11.313_35]);
    }
}

/// Two mirrors, the second one before the first (the closed form of
/// Cassegrain's telescope): the focus lies 250 behind the first one and the
/// focal length is 5000.
fn telescope() -> BentPath {
    let (first, whole, behind) = (1000.0, 5.0, 250.0);
    let p = (first + behind) / (whole + 1.0);
    let radius = 2.0 * p * whole / (whole - 1.0);
    let conic = -((whole + 1.0f64) / (whole - 1.0)).powi(2);
    let of = |z: f64, r: f64, k: f64| {
        let shape = Profile::conic(-r, k);
        Face::new(DVec3::Z * z, DMat3::IDENTITY, shape, MIRROR)
    };
    BentPath {
        faces: vec![of(0.0, 2.0 * first, -1.0), of(p - first, radius, conic)],
    }
}

#[test]
fn two_mirrors_bring_light_together_in_a_point() {
    let path = telescope();
    let mut ways = Vec::new();
    for x in [20.0, 60.0, 100.0] {
        let ray = Ray::new(DVec3::new(x, 0.0, -1500.0), DVec3::Z);
        let walk = path.trace(&ray, &light(550.0), true).unwrap();
        let far = (250.0 - walk.ends.at.z) / walk.ends.along.z;
        assert!(walk.ends.to(far).truncate().length() < 1e-9);
        ways.push(walk.way + far);
    }
    assert!((ways[0] - ways[1]).abs() < 1e-9 && (ways[0] - ways[2]).abs() < 1e-9);
    let base = Ray::new(DVec3::Z * -1500.0, DVec3::Z);
    let near = Near::of(&path, &base, &light(550.0)).unwrap();
    let foci = near.foci(f64::INFINITY);
    // From the second mirror on.
    let want = 250.0 + 791.666_667;
    assert_eq!(foci.len(), 2, "{near:?}");
    assert!(
        foci.iter().all(|f| (f / want - 1.0).abs() < 1e-5),
        "{foci:?}"
    );
    assert!(near.focal().iter().all(|f| (f / 5000.0 - 1.0).abs() < 1e-5));
    // A thing stands on its head on the screen; left and right are kept.
    let (turned, swapped) = near.picture(Some(want));
    assert!((turned.abs() - std::f64::consts::PI).abs() < 1e-6 && !swapped);
}

/// R·cos(i)/2 and R/(2·cos i).
#[test]
fn a_ball_mirror_that_leans_has_two_foci() {
    let shape = Profile::sphere(-500.0);
    let face = Face::new(DVec3::ZERO, about(DVec3::Y, 30.0), shape, MIRROR);
    let path = BentPath { faces: vec![face] };
    let base = Ray::new(DVec3::Z * -100.0, DVec3::Z);
    let near = Near::of(&path, &base, &light(550.0)).unwrap();
    let foci = near.foci(f64::INFINITY);
    let want = [216.506_351, 288.675_135];
    for (a, b) in foci.iter().zip(want) {
        assert!((a / b - 1.0).abs() < 1e-5, "{foci:?}");
    }
    // One mirror swaps left and right.
    assert!(near.picture(None).1);
}

/// On the circle whose diameter is the radius of the grating (H. Rowland)
/// light from a point comes together again.
#[test]
fn a_hollow_grating_gathers_light_on_its_circle() {
    let mut face = Face::new(DVec3::ZERO, DMat3::IDENTITY, Profile::sphere(500.0), MIRROR);
    face.lines = Some(Lines {
        per_mm: 600.0,
        order: 1,
    });
    let path = BentPath { faces: vec![face] };
    let along = DVec3::new(20f64.to_radians().sin(), 0.0, -20f64.to_radians().cos());
    let base = Ray::new(-along * 469.846_310, along);
    let near = Near::of(&path, &base, &light(RED)).unwrap();
    let out = path.trace(&base, &light(RED), false).unwrap().ends.along;
    assert!((out.x.atan2(out.z).to_degrees() - 46.195_026).abs() < 1e-5);
    // The start is the point itself: nothing lies before it.
    let foci = near.foci(0.0);
    assert!(foci.iter().any(|f| (f - 346.103).abs() < 2e-3), "{foci:?}");
}

#[test]
fn a_mirror_turns_a_beam_by_twice_its_own_turn() {
    let mirror = flat(DVec3::ZERO, DMat3::IDENTITY, MIRROR);
    let ray = Ray::new(DVec3::Z * -5.0, DVec3::Z);
    let turned = mirror.turned(DVec3::ZERO, DVec3::X, 25f64.to_radians());
    let path = BentPath {
        faces: vec![turned],
    };
    let out = path.trace(&ray, &light(550.0), true).unwrap().ends.along;
    assert!((out.dot(-DVec3::Z).acos().to_degrees() - 50.0).abs() < 1e-9);
    // About a line beside it the face moves too.
    let aside = mirror.turned(DVec3::Y * 10.0, DVec3::X, 0.1);
    assert!((aside.at.distance(DVec3::Y * 10.0) - 10.0).abs() < 1e-12);
    assert!(aside.at.z.abs() > 0.9);
}

/// From z to x to y: what swings along x leaves along z, what swings along y
/// leaves along x.
#[test]
fn two_mirrors_across_turn_the_swing() {
    let square_to = |n: DVec3| {
        let z = n.normalize();
        let x = z.any_orthonormal_vector();
        DMat3::from_cols(x, z.cross(x), z)
    };
    let of = |at: DVec3, n: DVec3| flat(at, square_to(n), MIRROR);
    let path = BentPath {
        faces: vec![
            of(DVec3::ZERO, DVec3::new(-1.0, 0.0, 1.0)),
            of(DVec3::X * 10.0, DVec3::new(1.0, -1.0, 0.0)),
        ],
    };
    let base = Ray::new(DVec3::Z * -10.0, DVec3::Z);
    let walk = path.trace(&base, &light(550.0), true).unwrap();
    assert!((walk.ends.along - DVec3::Y).length() < 1e-12);
    let out = swung(&path, &base, &walk, 550.0).unwrap();
    let (before, after) = (frame(DVec3::Z), frame(DVec3::Y));
    // Which of the two frames' directions are x and z.
    for (given, leaves) in [(DVec3::X, DVec3::Z), (DVec3::Y, DVec3::X)] {
        let i = usize::from(before[1].dot(given).abs() > 0.5);
        let level = after[0].dot(leaves).abs() > 0.5;
        let part = if level { out[i].level } else { out[i].upright };
        assert!((part - 1.0).abs() < 1e-12, "{out:?}");
    }
}

/// A. Fresnel's rhomb: two reflections inside glass of the index 1.51 set the
/// two directions a quarter of a wave apart.
#[test]
fn a_rhomb_makes_a_quarter_of_a_wave() {
    for degrees in [48.0 + 37.0 / 60.0, 54.0 + 37.0 / 60.0f64] {
        let (s, c) = degrees.to_radians().sin_cos();
        // Two walls square to y; light runs between them.
        let along = DVec3::new(0.0, c, s);
        let wall = |at: DVec3| {
            let axes = about(DVec3::X, 90.0);
            flat(at, axes, Does::Inside(Coating::Bare)).between(1, 0)
        };
        let path = BentPath {
            faces: vec![
                wall(DVec3::Y * 5.0),
                wall(DVec3::new(0.0, -5.0, 15.0 * s / c)),
            ],
        };
        let own = Light {
            nm: 550.0,
            indices: &[1.0, 1.51],
            losses: &[0.0, 0.0],
        };
        let base = Ray::new(DVec3::ZERO, along);
        let walk = path.trace(&base, &own, true).unwrap();
        assert!((walk.light - 1.0).abs() < 1e-12);
        let out = swung(&path, &base, &walk, 550.0).unwrap();
        // The phase of each on its own way.
        let glass = kangal_response::Complex::from(1.51);
        let ends = [glass, kangal_response::Complex::ONE];
        let one = |swing| crate::layers::meet(&[], ends, 1.51 * s, 550.0, swing).unwrap();
        let apart = one(Swing::Within).back.phase() - one(Swing::Across).back.phase();
        let twice = (2.0 * apart).to_degrees().rem_euclid(360.0);
        let quarter = twice.min(360.0 - twice);
        assert!((quarter - 90.0).abs() < 0.02, "{degrees}: {quarter}");
        assert!((out[0].level - 1.0).abs() < 1e-9 && (out[1].upright - 1.0).abs() < 1e-9);
    }
}

fn plate(shapes: [Profile; 2], thick: f64) -> BentPath {
    let [a, b] = shapes;
    let of = |z: f64, s: Profile| Face::new(DVec3::Z * z, DMat3::IDENTITY, s, CLEAR);
    BentPath {
        faces: vec![of(0.0, a).between(0, 1), of(thick, b).between(1, 0)],
    }
}

#[test]
fn a_plate_has_one_ghost_and_a_lens_a_sharp_one() {
    let base = Ray::new(DVec3::Z * -10.0, DVec3::Z);
    let flat = plate([Profile::plane(), Profile::plane()], 5.0);
    let all = ghosts(&flat, &base, &light(550.0), f64::INFINITY, 100.0);
    assert_eq!(all.len(), 1);
    assert!((all[0].share - 0.001_777_85).abs() < 1e-8, "{all:?}");
    assert!((all[0].bright / all[0].share - 1.0).abs() < 1e-6);
    assert_eq!(all[0].walk.bounces.len(), 4);

    let lens = plate([Profile::sphere(100.0), Profile::sphere(-100.0)], 8.0);
    let near = Near::of(&lens, &base, &light(550.0)).unwrap();
    let foci = near.foci(f64::INFINITY);
    assert!(
        foci.iter().all(|f| (f - 95.412_442).abs() < 1e-3),
        "{foci:?}"
    );
    let all = ghosts(&lens, &base, &light(550.0), f64::INFINITY, foci[0]);
    let own = &all[0].foci;
    assert!(
        own.len() == 2 && own.iter().all(|f| (f - 7.862_613).abs() < 1e-3),
        "{own:?}"
    );
}

#[test]
fn a_rim_and_a_critical_angle_end_a_ray() {
    let mut path = prism();
    path.faces[0].rim = Rim::Round(1.0);
    let beside = Ray::new(DVec3::new(2.0, 0.0, -5.0), DVec3::Z);
    let ends = path.trace(&beside, &light(550.0), true).unwrap_err();
    assert_eq!((ends, ends.face()), (Ends::Rim(0), 0));
    path.faces[0].rim = Rim::Patches {
        tris: vec![[
            DVec2::new(-3.0, -3.0),
            DVec2::new(3.0, -3.0),
            DVec2::new(3.0, 3.0),
        ]],
        within: None,
    };
    let inside = Ray::new(DVec3::new(2.0, 0.0, -5.0), DVec3::Z);
    assert_ne!(path.trace(&inside, &light(550.0), true), Err(Ends::Rim(0)));
    // Out of glass under 60 degrees nothing gets.
    let steep = flat(DVec3::ZERO, DMat3::IDENTITY, CLEAR).between(1, 0);
    let path = BentPath { faces: vec![steep] };
    let ray = Ray::new(-towards(60.0), towards(60.0));
    assert_eq!(path.trace(&ray, &light(550.0), true), Err(Ends::Kept(0)));
}
