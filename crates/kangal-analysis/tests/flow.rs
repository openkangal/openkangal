// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow through a manifold made with the kernel: from the solid to the
//! pressures and the force on its walls.

use glam::DVec3;
use kangal_analysis::flow::{
    fluid_body, holes, opening, wall_state, wall_temperature, walls, RoomError, KELVIN,
};
use kangal_flow::{
    build, solve, Case, Condition, Entering, Fineness, Flow, Fluid, Heat, Options, Place, Room,
    Triangles, Wall, WallHeat, Watch,
};
use kangal_geom::boolean::{subtract, BooleanResult};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use std::f64::consts::PI;

fn cylinder(at: DVec3, along: DVec3, radius: f64, length: f64) -> Solid {
    let frame = Frame::new(at, along, along.any_orthonormal_vector()).unwrap();
    make_cylinder(&frame, radius, length).unwrap()
}

/// A block of 80 x 40 x 40 mm with a blind bore of 16 mm from its left side
/// and two branches of 10 mm that leave it at the top.
fn manifold() -> Solid {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let block = make_box(&frame, 80.0, 40.0, 40.0).unwrap();
    let cut = |a: &Solid, b: &Solid| match subtract(a, b).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    };
    let main = cylinder(DVec3::new(-1.0, 20.0, 15.0), DVec3::X, 8.0, 71.0);
    let branch = |x| cylinder(DVec3::new(x, 20.0, 15.0), DVec3::Z, 5.0, 30.0);
    cut(&cut(&cut(&block, &main), &branch(25.0)), &branch(55.0))
}

fn flat_face(s: &Solid, at: DVec3, look: DVec3) -> FaceId {
    (0..s.faces.len())
        .find(|f| {
            s.faces[*f].plane().is_some_and(|p| {
                let n = p.x.cross(p.y).normalize();
                n.dot(look) > 0.999 && (p.origin - at).dot(n).abs() < 1e-6
            })
        })
        .unwrap()
}

fn room(s: &Solid) -> (Triangles, Room) {
    let left = flat_face(s, DVec3::ZERO, -DVec3::X);
    let top = flat_face(s, DVec3::Z * 40.0, DVec3::Z);
    let rings: Vec<_> = (holes(s, left).unwrap().into_iter())
        .chain(holes(s, top).unwrap())
        .collect();
    assert_eq!(rings.len(), 3);
    let mut closed: Vec<_> = (rings.iter())
        .map(|r| opening(s, r, 0, 64).unwrap())
        .collect();
    // The inlet, then the branches along the bore.
    closed.sort_by(|a, b| a.through.x.total_cmp(&b.through.x));
    for (i, o) in closed.iter_mut().enumerate() {
        o.id = i as u32;
    }
    (walls(s, 64).unwrap(), Room::Inside(closed))
}

#[test]
fn a_manifold_shares_the_flow_out() {
    let part = manifold();
    let (skin, room) = room(&part);
    let fine = Fineness::even(1e-3);
    let region = build(&skin, &room, &fine, &|| false).unwrap();
    let mesh = &region.mesh;
    assert!(mesh.is_sound());
    assert!(mesh.worst_gap() < 1e-7, "{}", mesh.worst_gap());
    println!("{} cells", mesh.cells());

    let oil = Fluid {
        density: 870.0,
        viscosity: 0.05,
        ..Fluid::WATER
    };
    let flow = 1e-4;
    let cool = Entering {
        temperature: 20.0,
        ..Entering::default()
    };
    let mut case = Case::new(oil)
        .with(Place::Opening(0), Condition::VolumeFlow(flow, cool))
        .with(
            Place::Opening(1),
            Condition::Pressure(0.0, Entering::default()),
        )
        .with(
            Place::Opening(2),
            Condition::Pressure(0.0, Entering::default()),
        );
    case.heat = Heat::Carried;
    let wet = |p: &Place| matches!(p, Place::Wall(_));
    for face in mesh.places().into_iter().filter(wet) {
        let warm = Wall {
            heat: WallHeat::Temperature(80.0),
            ..Wall::default()
        };
        case = case.with(face, Condition::Wall(warm));
    }
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |r| {
            if r.round % 50 == 0 {
                println!("{r:?}");
            }
        },
    };
    let t = std::time::Instant::now();
    let f = solve(mesh, &case, &Options::default(), &mut watch).unwrap();
    println!(
        "{} rounds, {:.1?}, {:?}",
        f.rounds.len(),
        t.elapsed(),
        f.openings
    );
    assert!(f.converged, "{:?}", f.rounds.last());
    assert!(f.mass_error.abs() < 1e-8, "{}", f.mass_error);
    let out = |i| -f.opening(Place::Opening(i)).unwrap().volume_flow / flow;
    // The stream slows behind the first branch and gains more pressure by that
    // (81 Pa) than friction takes (46 Pa): the far branch gets a little more.
    assert!((out(1) + out(2) - 1.0).abs() < 1e-8);
    assert!(out(2) > out(1) && out(2) < 0.55, "{} {}", out(1), out(2));
    // The force on the walls holds the fluid: pressure at the inlet and what
    // the streams bring and take, along the bore.
    let inlet = f.opening(Place::Opening(0)).unwrap();
    let area = PI * 64e-6;
    let brings = oil.density * flow * flow / area;
    let force = f
        .force(|p| matches!(p, Place::Wall(_)), DVec3::ZERO)
        .total();
    let balance = inlet.pressure * area + brings;
    assert!((force.x / balance - 1.0).abs() < 0.02, "{force} {balance}");
    hands_over(&f);
}

/// Force and heat of the skin arrive in the units of the part, the film gives
/// the heat back, and so does the temperature.
fn hands_over(f: &Flow) {
    let skin = wall_state(f, 2, KELVIN);
    assert!(skin.is_sound() && skin.pieces.iter().all(|p| p.body == 2));
    let force = f.force(|_| true, DVec3::ZERO).total();
    assert!((DVec3::from_array(skin.force()) - force).length() < 1e-9 * force.length());
    let heat = f.wall_heat(|_| true);
    assert!(heat > 0.0 && (skin.heat() / (-1000.0 * heat) - 1.0).abs() < 1e-9);
    for i in 0..skin.pieces.len() {
        let by_film = skin.film[i] * (skin.around[i] - skin.temperature[i]);
        assert!(
            skin.film[i] > 0.0 && (by_film - skin.flux[i]).abs() < 1e-9 * (1.0 + by_film.abs())
        );
    }
    let face = skin.pieces[0].face;
    let Some(WallHeat::TemperatureBy(back)) = wall_temperature(&skin, 2, face, KELVIN) else {
        panic!("the temperature of the face is known");
    };
    assert!(((back.0)(f.walls[0].centre) - 80.0).abs() < 1e-9);
    assert!(wall_temperature(&skin, 1, face, KELVIN).is_none());
}

/// The same room given as a body of fluid instead of its housing.
#[test]
fn a_body_of_fluid_is_a_room_too() {
    let pipe = cylinder(
        DVec3::ZERO,
        DVec3::new(1.0, 0.2, 0.0).normalize(),
        8.0,
        50.0,
    );
    let ends: Vec<FaceId> = (0..pipe.faces.len())
        .filter(|f| pipe.faces[*f].plane().is_some())
        .collect();
    let (skin, closed) = fluid_body(&pipe, &ends, 64).unwrap();
    let mesh = build(
        &skin,
        &Room::Inside(closed),
        &Fineness::even(1.5e-3),
        &|| false,
    )
    .unwrap()
    .mesh;
    let volume: f64 = mesh.volume.iter().sum();
    assert!(
        (volume / (PI * 64e-6 * 0.05) - 1.0).abs() < 0.02,
        "{volume}"
    );
    assert_eq!(mesh.places().len(), 3);
}

#[test]
fn what_is_no_opening_is_refused() {
    let part = manifold();
    let bottom = flat_face(&part, DVec3::ZERO, -DVec3::Z);
    assert_eq!(holes(&part, bottom), Err(RoomError::NoOpening(bottom)));
    assert_eq!(opening(&part, &[0], 0, 64), Err(RoomError::NotARing));
}
