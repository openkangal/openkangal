// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs of pipe drawn as solids: bends that go oval, inner pressure, corners
//! (docs/design/frame-case.md, "Pipes and bends").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::{DVec2, DVec3};
use kangal_analysis::thin::bars::*;
use kangal_analysis::thin::mixed::{compute_mixed, MixedPart};
use kangal_analysis::thin::Weld;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::primitive::make_cylinder;
use kangal_geom::profile::{find_loops, regions, Curve2};
use std::f64::consts::{FRAC_PI_2, PI};

const STEEL: Material = Material {
    young: 200_000.0,
    poisson: 0.3,
};
const OUTER: f64 = 109.55;
const INNER: f64 = 101.37;
const RADIUS: f64 = 304.8;
const LONG: f64 = 2000.0;

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    println!("on {what}: {got:.6e}, wanted {want:.6e}");
    assert!((got - want).abs() <= off * want.abs(), "error in {what}");
}

/// Along `d` from `from`.
fn straight(from: DVec3, d: DVec3, long: f64) -> Solid {
    let x = d.any_orthonormal_vector();
    let frame = Frame {
        origin: from,
        x,
        y: d.cross(x),
        z: d,
    };
    let beyond = Frame {
        origin: from - d * 50.0,
        ..frame
    };
    subtract(
        &make_cylinder(&frame, OUTER, long).unwrap(),
        &make_cylinder(&beyond, INNER, long + 100.0).unwrap(),
    )
}

/// The bend from (0, 0, 0) along x, to the left, up to y.
fn elbow() -> Solid {
    // The section stands across x; the axis is z at (0, RADIUS).
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let circle = |radius| Curve2::Circle {
        center: DVec2::ZERO,
        radius,
    };
    let own = [circle(OUTER), circle(INNER)];
    let regs = regions(&find_loops(&own, 1e-9));
    let about = DVec2::new(RADIUS, 0.0);
    let made = kangal_kernel::revolve::revolve(&plane, &regs, about, DVec2::Y, FRAC_PI_2);
    made.unwrap_or_else(|e| panic!("revolve: {e:?}")).0
}

fn shape(s: &Solid) -> BarShape {
    bar_of(s, || false).unwrap()
}

/// Which end of `s` is at `x`.
fn end(s: &BarShape, x: DVec3) -> usize {
    usize::from(s.ends[1].distance(x) < s.ends[0].distance(x))
}

fn part<'a>(name: &'a str, solid: &'a Solid, shape: &'a BarShape) -> BarPart<'a> {
    BarPart {
        name,
        solid,
        shape,
        material: STEEL,
        density: 7850.0,
        restraints: Vec::new(),
        loads: Vec::new(),
        hinges: Vec::new(),
        waves: Vec::new(),
    }
}

fn weld(bodies: [usize; 2], shapes: [&BarShape; 2], at: DVec3) -> Weld {
    Weld {
        name: "weld".into(),
        bodies,
        faces: shapes.map(|s| s.end_faces[end(s, at)].clone()),
        gap: 0.0,
    }
}

/// Clamps, one of each part that has one, in one restraint.
fn clamped(parts: &mut [BarPart], at: &[(usize, DVec3)]) {
    for (n, x) in at {
        for (k, part) in parts.iter_mut().enumerate() {
            let own = part.shape.end_faces[end(part.shape, *x)].clone();
            part.restraints.push(Restraint {
                hold: Hold::Clamp,
                faces: if k == *n { own } else { Vec::new() },
                narrow: Vec::new(),
            });
        }
    }
}

fn warmed(parts: &mut [BarPart]) {
    for part in parts {
        part.loads.push(Load {
            action: Action::Heat {
                rise: 100.0,
                expansion: 12e-6,
            },
            faces: Vec::new(),
        });
    }
}

#[test]
fn a_bend_is_found_in_its_solid() {
    let s = elbow();
    let own = shape(&s);
    near("the length", own.length(), FRAC_PI_2 * RADIUS, 1e-6);
    let tube = own.tube.as_ref().unwrap();
    assert_eq!((tube.outer, tube.inner), (OUTER, INNER));
    assert_eq!(own.run.as_ref().unwrap().0.len(), 1);
    let to = DVec3::new(RADIUS, RADIUS, 0.0);
    assert!(own.ends[end(&own, to)].distance(to) < 1e-6);
    // One that is no pipe is still refused.
    assert!(bar_of(&bracket(), || false).is_err());
    let plain = straight(DVec3::ZERO, DVec3::X, LONG);
    assert!(shape(&plain).tube.is_some());
}

/// Two legs of 2 m with the bend drawn, both ends held, 100 K warmer.
#[test]
fn a_soft_bend_eases_the_forces_of_heat() {
    let first = straight(DVec3::X * -LONG, DVec3::X, LONG);
    let bend = elbow();
    let to = DVec3::new(RADIUS, RADIUS, 0.0);
    let last = straight(to, DVec3::Y, LONG);
    let shapes = [&first, &bend, &last].map(shape);
    let [a, b, c] = &shapes;
    let mut parts = [
        part("first", &first, a),
        part("bend", &bend, b),
        part("last", &last, c),
    ];
    clamped(
        &mut parts,
        &[(0, DVec3::X * -LONG), (2, to + DVec3::Y * LONG)],
    );
    warmed(&mut parts);
    let welds = [weld([0, 1], [a, b], DVec3::ZERO), weld([1, 2], [b, c], to)];
    let r = watched(|w| compute_bars(&parts, &welds, FlatEnds::Clamped, w)).unwrap();
    // The bend between straight pipes: 6.31566 times as soft.
    near("the softness", r.bends[0].soft, 6.31566, 1e-3);
    assert!(r.stiff.is_none());
    let held = r.field.reactions[0].force;
    // Between those of the long bend and of one that is not soft.
    assert!(held.x > 9058.0 && held.x < 10_500.0, "{held:?}");
    near("the other force", held.y.abs(), held.x, 1e-3);
    assert!(r.bends[0].times > 2.0, "{}", r.bends[0].times);

    // Among walls and solids the bend goes oval too.
    let mixed: Vec<MixedPart> = parts.iter().cloned().map(MixedPart::Bar).collect();
    let m = watched(|w| compute_mixed(&mixed, &welds, w)).unwrap();
    let own = m.bars.iter().find(|b| b.0 == 1).unwrap().1;
    near(
        "the stress of the bend",
        own.von_mises,
        r.bends[0].von_mises,
        1e-6,
    );
    let picture = [&m.all.field, &r.field].map(|f| f.max_von_mises.value);
    near("its picture", picture[0], picture[1], 1e-6);
}

/// The same drawn as two pipes that meet in a corner.
fn corner(how: Asked) -> BarsResult {
    let at = DVec3::X * RADIUS;
    let first = straight(DVec3::X * -LONG, DVec3::X, LONG + RADIUS);
    let last = straight(at, DVec3::Y, LONG + RADIUS);
    let shapes = [&first, &last].map(shape);
    let [a, b] = &shapes;
    let mut parts = [part("first", &first, a), part("last", &last, b)];
    clamped(
        &mut parts,
        &[(0, DVec3::X * -LONG), (1, at + DVec3::Y * (LONG + RADIUS))],
    );
    warmed(&mut parts);
    let welds = [weld([0, 1], [a, b], at)];
    watched(|w| compute_bars(&parts, &welds, how, w)).unwrap()
}

#[test]
fn a_corner_is_stiff_and_says_so_or_gets_its_bend() {
    let stiff = corner(FlatEnds::Clamped.into());
    let force = stiff.field.reactions[0].force.x;
    // The section is meshed with sides of a 24th of its diagonal, 54 or more around: the
    // polygon has up to 0.45 % less second moment than the circles.
    near("the force of a stiff corner", force, 15_181.9, 4.5e-3);
    assert!(stiff.bends.is_empty());
    let said = stiff.stiff.unwrap();
    assert!(
        said.contains("first") && said.contains("more stress"),
        "{said}"
    );

    let bent = corner(Asked {
        pipes: Pipes {
            bent: Some(RADIUS / (2.0 * OUTER)),
            ..Pipes::default()
        },
        ..Asked::default()
    });
    assert!(bent.stiff.is_none());
    near("the radius", bent.bends[0].radius, RADIUS, 1e-9);
    near("the softness", bent.bends[0].soft, 6.31566, 1e-3);
    let eased = bent.field.reactions[0].force.x;
    assert!(eased < 0.7 * force, "{eased} of {force}");
    // The skin has the stress of the bend too.
    near(
        "the picture",
        bent.field.max_von_mises.value,
        bent.bars
            .iter()
            .map(|b| b.worst().unwrap().von_mises)
            .fold(0.0, f64::max),
        0.05,
    );
}

/// 10 MPa in a pipe that is held at one end and closed at the other.
#[test]
fn pressure_stretches_a_closed_pipe_and_pulls_its_wall() {
    let s = straight(DVec3::ZERO, DVec3::X, LONG);
    let own = shape(&s);
    let mut parts = [part("pipe", &s, &own)];
    clamped(&mut parts, &[(0, DVec3::ZERO)]);
    let bore = own.tube.as_ref().unwrap().bore.clone();
    parts[0].loads.push(Load {
        action: Action::Pressure(10.0),
        faces: bore[..1].to_vec(),
    });
    let r = watched(|w| compute_bars(&parts, &[], FlatEnds::Clamped, w)).unwrap();
    let push = 10.0 * PI * INNER * INNER;
    near("the pull", r.bars[0].places[0].tension, push, 1e-4);
    let moved = r.field.max_displacement.value;
    near("the stretch", moved, 1.191181e-4 * LONG, 2e-2);
    // Around 129.118 on the inside, along half of the thin one.
    let along = push / (PI * (OUTER * OUTER - INNER * INNER));
    let around = 129.118f64;
    let both = (along * along - along * around + around * around).sqrt();
    near(
        "the stress",
        r.bars[0].worst().unwrap().von_mises,
        both,
        1e-3,
    );

    // Open, only what the hoop stress does is left.
    let open = Asked {
        pipes: Pipes {
            open: true,
            ..Pipes::default()
        },
        ..Asked::default()
    };
    let r = watched(|w| compute_bars(&parts, &[], open, w)).unwrap();
    assert!(r.bars[0].places[0].tension.abs() < 1e-3 * push);
}

/// A pile held by its ground alone.
#[test]
fn a_pile_stands_in_its_ground() {
    let s = straight(DVec3::ZERO, DVec3::Z, 20_000.0);
    let own = shape(&s);
    let mut parts = [part("pile", &s, &own)];
    parts[0].loads.push(Load {
        action: Action::Force(DVec3::X * 1e4),
        faces: own.end_faces[end(&own, DVec3::Z * 20_000.0)].clone(),
    });
    let how = |soil| Asked {
        ground: vec![Ground {
            bar: 0,
            up: DVec3::Z,
            level: 20_000.0,
            soil,
            grip: 1.0,
        }],
        ..Asked::default()
    };
    let r = watched(|w| compute_bars(&parts, &[], how(Soil::Even(10.0)), w)).unwrap();
    let bends = STEEL.young * PI / 4.0 * (OUTER.powi(4) - INNER.powi(4));
    let beta = (10.0 / (4.0 * bends)).powf(0.25);
    let way = 2.0 * 1e4 * beta / 10.0;
    // The wall gives way to shear too.
    near("the way", r.field.max_displacement.value, way, 0.04);
    let clay = Soil::Clay {
        soft: true,
        strength: 0.05,
        growth: 0.0,
        strain: None,
        weight: 8e-6,
        firm: 0.5,
    };
    let r = watched(|w| compute_bars(&parts, &[], how(clay), w)).unwrap();
    assert!(r.ground[0].used.unwrap() > 0.1);
    near("the balance", -r.field.reaction.x, 1e4, 1e-4);
    // Frequencies cannot follow a curve.
    let modes = watched(|w| compute_bars_modes(&parts, &[], how(clay), 2, w));
    assert!(modes.is_err());
}
