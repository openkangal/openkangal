// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin parts and frames against the formulas for beams
//! (docs/design/shells-and-beams.md, "Doors").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::thin::frame::*;
use kangal_analysis::thin::mixed::MixedPart;
use kangal_analysis::thin::*;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use std::f64::consts::PI;

const YOUNG: f64 = 210_000.0;
/// Without contraction across a strip is a beam.
const PLAIN: Material = Material {
    young: YOUNG,
    poisson: 0.0,
};
const DENSITY: f64 = 7850.0;
const LONG: f64 = 100.0;
const WIDE: f64 = 20.0;
const THICK: f64 = 2.0;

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

/// A strip from x = 0 to `LONG`, y = 0 to `WIDE`, z = 0 to `THICK`.
fn strip() -> Solid {
    block(LONG, WIDE, THICK)
}

fn mesh(solid: &Solid, size: f64) -> ThinMesh {
    watched(|w| mesh_thin(solid, &MeshSpec::of_size(size), &Thin::default(), w)).unwrap()
}

/// The face through a point that looks along `n`.
fn face(solid: &Solid, p: [f64; 3], n: [f64; 3]) -> usize {
    plane_face(solid, p, n)
}

/// The faces x = 0 and x = `LONG`.
fn ends(s: &Solid) -> [usize; 2] {
    [
        face(s, [0.0, 10.0, 1.0], [-1.0, 0.0, 0.0]),
        face(s, [LONG, 10.0, 1.0], [1.0, 0.0, 0.0]),
    ]
}

fn cantilever(solid: &Solid, loads: Vec<Load>) -> ThinCase<'_> {
    ThinCase {
        solid,
        wall: Wall::Even { material: PLAIN },
        restraints: vec![Restraint {
            hold: Hold::Clamp,
            faces: vec![ends(solid)[0]],
            narrow: Vec::new(),
        }],
        loads,
    }
}

fn load(action: Action, face: usize) -> Load {
    Load {
        action,
        faces: vec![face],
    }
}

/// The mean displacement of the nodes at x = `LONG`.
fn tip(r: &StaticResult) -> DVec3 {
    let at = r.nodes.iter().zip(&r.displacement);
    let own: Vec<DVec3> = at
        .filter(|(p, _)| (p.x - LONG).abs() < 1e-6)
        .map(|(_, u)| *u)
        .collect();
    own.iter().sum::<DVec3>() / own.len() as f64
}

#[test]
fn a_strip_bends_as_a_beam() {
    let s = strip();
    let m = mesh(&s, 5.0);
    assert!((m.volume() - 1.0).abs() < 1e-6 && m.left().is_empty() && m.notes().is_empty());
    let end = ends(&s)[1];
    let down = DVec3::Z * -10.0;
    let sag = 4.0 * 10.0 * LONG.powi(3) / (YOUNG * WIDE * THICK.powi(3));
    let direct = cantilever(&s, vec![load(Action::Force(down), end)]);
    let r = watched(|w| compute_thin_on(&m, &direct, w)).unwrap();
    near("the sag", -tip(&r.field).z, sag, 0.01);
    let stress = 6.0 * 10.0 * LONG / (WIDE * THICK * THICK);
    near("the stress", r.field.max_von_mises.value, stress, 0.05);
    let held = r.field.reactions[0];
    assert!((held.force + down).length() < 1e-5, "{held:?}");
    assert!(
        (held.moment + DVec3::Y * 1000.0).length() < 1e-2,
        "{held:?}"
    );
    assert_eq!(r.under.len(), r.field.skin.len());
    // The same from half the length away, with its moment.
    let remote = Action::Remote {
        force: down,
        moment: DVec3::Y * -500.0,
        at: Some(DVec3::new(LONG + 50.0, 10.0, 1.0)),
        follows: false,
    };
    let far = watched(|w| compute_thin_on(&m, &cantilever(&s, vec![load(remote, end)]), w));
    near("a remote force", tip(&far.unwrap().field).z, -sag, 0.012);
}

/// Pressure pushes into the part on both sides; weight and force are what they
/// say.
#[test]
fn loads_have_their_size_and_way() {
    let s = strip();
    let m = mesh(&s, 7.0);
    let top = face(&s, [50.0, 10.0, THICK], [0.0, 0.0, 1.0]);
    let bottom = face(&s, [50.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
    let end = ends(&s)[1];
    let area = LONG * WIDE;
    let down = DVec3::NEG_Z;
    let weight = DENSITY * 1e-12 * 9810.0 * area * THICK;
    let gravity = Action::Gravity {
        pull: down * 9810.0,
        density: DENSITY,
    };
    for (what, action, on, want) in [
        ("top", Action::Pressure(0.01), top, down * (0.01 * area)),
        (
            "bottom",
            Action::Pressure(0.01),
            bottom,
            down * (-0.01 * area),
        ),
        (
            "end",
            Action::Pressure(2.0),
            end,
            DVec3::NEG_X * (2.0 * WIDE * THICK),
        ),
        ("even", Action::NormalForce(30.0), top, down * 30.0),
        ("force", Action::Force(DVec3::Y * 7.0), top, DVec3::Y * 7.0),
        ("weight", gravity, top, down * weight),
    ] {
        let case = cantilever(&s, vec![load(action, on)]);
        let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
        let off = (r.field.applied - want).length();
        println!("on {what}: {} for {want}", r.field.applied);
        assert!(off < 1e-6 * want.length(), "error in {what}");
        assert!((r.field.reaction + want).length() < 1e-5 * want.length());
    }
}

/// Pulled on slides a strip grows longer and narrower; warmed it only grows.
#[test]
fn slides_let_a_strip_grow() {
    let s = strip();
    let m = mesh(&s, 7.0);
    let [start, end] = ends(&s);
    let side = face(&s, [50.0, 0.0, 1.0], [0.0, -1.0, 0.0]);
    let mut case = ThinCase {
        wall: Wall::Even {
            material: Material {
                young: YOUNG,
                poisson: 0.3,
            },
        },
        restraints: vec![
            Restraint {
                hold: Hold::Directions {
                    axes: Axes::Part,
                    values: [Some(0.0), None, Some(0.0)],
                },
                faces: vec![start],
                narrow: Vec::new(),
            },
            Restraint {
                hold: Hold::Slide,
                faces: vec![side],
                narrow: Vec::new(),
            },
        ],
        ..cantilever(&s, vec![load(Action::Force(DVec3::X * 1000.0), end)])
    };
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
    let strain = 1000.0 / (WIDE * THICK * YOUNG);
    near("the length", tip(&r.field).x, strain * LONG, 1e-6);
    near("the width", tip(&r.field).y, -0.15 * strain * WIDE, 1e-6);
    near("the stress", r.field.max_von_mises.value, 25.0, 1e-6);
    let heat = Action::Heat {
        rise: 100.0,
        expansion: 12e-6,
    };
    case.loads = vec![load(heat, end)];
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
    near("the warm length", tip(&r.field).x, 1.2e-3 * LONG, 1e-6);
    assert!(r.field.max_von_mises.value < 1e-6 * YOUNG * 1.2e-3);
}

#[test]
fn a_strip_vibrates_and_buckles_as_a_beam() {
    let s = strip();
    let m = mesh(&s, 5.0);
    let case = cantilever(&s, vec![load(Action::Force(DVec3::NEG_X), ends(&s)[1])]);
    let modes = watched(|w| compute_thin_modes_on(&m, &case, DENSITY, 2, w)).unwrap();
    let ei = YOUNG * WIDE * THICK.powi(3) / 12.0;
    let mass = DENSITY * 1e-12 * WIDE * THICK;
    let want = 1.875_104f64.powi(2) / (2.0 * PI * LONG * LONG) * (ei / mass).sqrt();
    near("the frequency", modes.modes[0].frequency, want, 0.01);
    near(
        "the mass",
        modes.mass,
        DENSITY * 1e-9 * LONG * WIDE * THICK,
        1e-6,
    );
    let b = watched(|w| compute_thin_buckling_on(&m, &case, 1, w)).unwrap();
    near(
        "the factor",
        b.factors[0].factor,
        ei * (PI / (2.0 * LONG)).powi(2),
        0.01,
    );
    near("its stress", b.stress, 1.0 / (WIDE * THICK), 0.2);
    assert_eq!(b.factors[0].shape.len(), b.nodes.len());
}

#[test]
fn what_is_not_thin_is_refused() {
    let s = block(30.0, 25.0, 20.0);
    let e = watched(|w| mesh_thin(&s, &MeshSpec::of_size(8.0), &Thin::default(), w)).unwrap_err();
    assert!(e.to_string().contains("solid elements"), "{e}");
}

/// Pressed on a bed a strip sinks evenly by the pressure over the stiffness.
#[test]
fn a_strip_lies_on_a_bed_of_springs() {
    let s = strip();
    let m = mesh(&s, 7.0);
    let top = face(&s, [50.0, 10.0, THICK], [0.0, 0.0, 1.0]);
    let bottom = face(&s, [50.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
    let mut case = cantilever(&s, vec![load(Action::Pressure(0.02), top)]);
    case.restraints = vec![Restraint {
        hold: Hold::Elastic {
            across: 5.0,
            along: 2.0,
        },
        faces: vec![bottom],
        narrow: Vec::new(),
    }];
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
    near("the sinking", -tip(&r.field).z, 0.02 / 5.0, 1e-6);
    let area = LONG * WIDE;
    let held = r.field.reactions[0];
    near("the bed", held.force.z, 0.02 * area, 1e-6);
    assert!(held.moment.length() < 1e-3, "{held:?}");
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    // Pushed along the bed it slips by the force over the area, and it tips a
    // little: the springs hold its lower side.
    case.loads = vec![load(Action::Force(DVec3::Y * 80.0), top)];
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
    near("the slip", tip(&r.field).y, 80.0 / area / 2.0, 0.02);
}

/// A pin pulls at the hole of a sheet: the whole force arrives and acts through
/// the middle of the hole.
#[test]
fn a_pin_presses_in_a_hole() {
    let frame =
        kangal_geom::geom::Frame::new(DVec3::new(70.0, 10.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let pin = kangal_geom::primitive::make_cylinder(&frame, 4.0, 10.0).unwrap();
    let s = subtract(&strip(), &pin);
    let m = mesh(&s, 3.0);
    let force = DVec3::new(300.0, 100.0, 0.0);
    let mut case = cantilever(&s, Vec::new());
    case.loads = vec![Load {
        action: Action::Bearing {
            force,
            point: DVec3::new(70.0, 10.0, 0.0),
            direction: DVec3::Z,
        },
        faces: cylinder_faces(&s, 4.0),
    }];
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
    assert!((r.field.applied - force).length() < 1e-6);
    let held = r.field.reactions[0];
    let turned = (DVec3::new(70.0, 10.0, 1.0) - held.at).cross(force);
    assert!((held.moment + turned).length() < 1.0, "{held:?}");
    // A flat face cannot be pressed by a pin.
    case.loads[0].faces = vec![ends(&s)[1]];
    let e = watched(|w| compute_thin_on(&m, &case, w)).unwrap_err();
    assert!(e.to_string().contains("round face"), "{e}");
}

/// Layers given cell by cell do as those given for all walls, and warm ones grow
/// as they are made to.
#[test]
fn laid_layers_do_as_even_ones() {
    use kangal_shell::{Layer, Layers, Ply};
    let s = strip();
    let m = mesh(&s, 7.0);
    let ply = Ply {
        e1: 120_000.0,
        e2: 9_000.0,
        nu12: 0.3,
        g12: 4_500.0,
        g13: 4_500.0,
        g23: 3_200.0,
        density: 1.6e-9,
    };
    let across = 0.5 * PI;
    let one = Layers {
        layers: [0.0, across, across, 0.0]
            .map(|angle| Layer {
                thickness: 0.5,
                ply,
                angle,
                free: [0.0; 3],
            })
            .to_vec(),
        offset: 0.0,
    };
    let heat = vec![[1e-6, 30e-6]; 4];
    let end = ends(&s)[1];
    let mut case = cantilever(&s, vec![load(Action::Force(DVec3::Z * -5.0), end)]);
    case.wall = Wall::Layered {
        layers: one.clone(),
        along: DVec3::X,
        heat: heat.clone(),
    };
    let field = |case: &ThinCase| {
        let r = watched(|w| compute_thin_on(&m, case, w));
        r.unwrap().field
    };
    // Place by place: where cells of different layers meet there are nodes for
    // each, so a mean over the nodes would weigh the places otherwise.
    let same = |a: &StaticResult, b: &StaticResult, off: f64| {
        a.nodes.iter().zip(&a.displacement).all(|(p, u)| {
            let there = b.nodes.iter().position(|q| q.distance(*p) < 1e-9);
            there.is_some_and(|n| (b.displacement[n] - *u).length() < off)
        })
    };
    let whole = field(&case);
    let mut laid = case.clone();
    laid.wall = Wall::Laid {
        layers: vec![one.clone(), one],
        of: (0..m.cells().len())
            .map(|n| (n as u32 % 2, DVec3::X))
            .collect(),
        heat: vec![heat; 2],
    };
    let sag = tip(&whole).length();
    assert!(sag > 0.0 && same(&field(&laid), &whole, 1e-9 * sag));
    // As much of both ways: half of the layers lie along, half across.
    let warm = Action::Heat {
        rise: 50.0,
        expansion: 1.0,
    };
    (case.loads, laid.loads) = (vec![load(warm, end)], vec![load(warm, end)]);
    let warmed = field(&case);
    let grown = tip(&warmed).x / LONG / 50.0;
    assert!((1e-6..30e-6).contains(&grown), "{grown}");
    assert!(same(&field(&laid), &warmed, 1e-9 * LONG));
    if let Wall::Layered { heat, .. } = &mut case.wall {
        heat.clear();
    }
    let e = watched(|w| compute_thin_on(&m, &case, w)).unwrap_err();
    assert!(e.to_string().contains("grow with heat"), "{e}");
}

/// The lower side of a strip as the shell, with the wall above it: the same sag as
/// the shell in the middle.
#[test]
fn a_shell_beside_its_wall_bends_alike() {
    let s = strip();
    let bottom = face(&s, [50.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
    let top = face(&s, [50.0, 10.0, THICK], [0.0, 0.0, 1.0]);
    let mesh = kangal_volmesh::MeshOptions::new(5.0);
    let mut middle = kangal_midsurface::on_faces(&s, &[bottom], &mesh, Cells::Quads).unwrap();
    middle.bottoms.iter_mut().for_each(|b| *b = Some(top));
    // The top of the shell looks down, out of the solid.
    let mut wall = kangal_shell::Layers::even(THICK, kangal_shell::Ply::even(YOUNG, 0.0, 0.0));
    wall.offset = -0.5 * THICK;
    let m = ThinMesh::of(middle);
    let mut case = cantilever(
        &s,
        vec![load(Action::Force(DVec3::NEG_Z * 10.0), ends(&s)[1])],
    );
    case.wall = Wall::Laid {
        of: vec![(0, DVec3::X); m.cells().len()],
        layers: vec![wall],
        heat: Vec::new(),
    };
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
    let sag = 4.0 * 10.0 * LONG.powi(3) / (YOUNG * WIDE * THICK.powi(3));
    near("the sag", -tip(&r.field).z, sag, 0.01);
    // Pulled through the middle of the wall it does not bend.
    case.loads[0].action = Action::Force(DVec3::X * 1000.0);
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap();
    let long = 1000.0 * LONG / (YOUNG * WIDE * THICK);
    near("the length", tip(&r.field).x, long, 1e-3);
    assert!(tip(&r.field).z.abs() < 1e-3 * long);
}

fn member(ends: [usize; 2], profile: Profile) -> Member {
    Member {
        name: format!("Member {}", ends[1]),
        ends,
        profile,
        material: Material {
            young: YOUNG,
            poisson: 0.3,
        },
        density: Some(DENSITY),
        up: DVec3::Z,
        offset: [0.0; 2],
        warp: [Warp::Free; 2],
    }
}

/// A beam on two supports under its weight: `q l² / 8` in the middle.
#[test]
fn a_beam_carries_its_weight() {
    let profile = Profile::I {
        height: 200.0,
        width: 100.0,
        web: 5.6,
        flange: 8.5,
        round: 12.0,
    };
    let long = 6000.0;
    let mut second = Support::pin(1);
    second.values[0] = None;
    let mut first = Support::pin(0);
    first.values[3] = Some(0.0);
    let f = Frame {
        points: vec![DVec3::ZERO, DVec3::X * long],
        members: vec![member([0, 1], profile)],
        supports: vec![first, second],
    };
    let pull = DVec3::Z * -9810.0;
    let r = watched(|w| compute_frame(&f, &[FrameLoad::Gravity { pull }], w)).unwrap();
    let s = &r.members[0].section;
    let q = DENSITY * 1e-12 * 9810.0 * s.area;
    let stress = q * long * long / 8.0 * 100.0 / s.second[1];
    near("the largest stress", r.members[0].most, stress, 1e-3);
    near("its place", r.members[0].at, 0.5, 1e-9);
    near(
        "the drawn stress",
        r.field.max_von_mises.value,
        stress,
        1e-3,
    );
    near(
        "a support",
        r.field.reactions[0].force.z,
        0.5 * q * long,
        1e-6,
    );
    assert_eq!(r.members_of.len(), r.field.nodes.len());
}

/// A mast held at its foot: its frequency and Euler's load.
#[test]
fn a_mast_vibrates_and_buckles() {
    let long = 1000.0;
    let mut own = member([0, 1], Profile::Rod { diameter: 10.0 });
    own.up = DVec3::X;
    let f = Frame {
        points: vec![DVec3::ZERO, DVec3::Z * long],
        members: vec![own],
        supports: vec![Support::clamp(0)],
    };
    let (area, ei) = (25.0 * PI, YOUNG * PI / 64.0 * 1e4);
    let modes = watched(|w| compute_frame_modes(&f, 2, w)).unwrap();
    let want =
        1.875_104f64.powi(2) / (2.0 * PI * long * long) * (ei / (DENSITY * 1e-12 * area)).sqrt();
    near("the frequency", modes.modes[0].frequency, want, 3e-3);
    let press = FrameLoad::Point {
        point: 1,
        force: DVec3::Z * -1.0,
        moment: DVec3::ZERO,
    };
    let b = watched(|w| compute_frame_buckling(&f, &[press], 1, w)).unwrap();
    near(
        "Euler's load",
        b.factors[0].factor,
        ei * (PI / (2.0 * long)).powi(2),
        2e-3,
    );
}

/// A rolled beam under an even moment gives way sideways, and one whose ends stay
/// flat does so later.
#[test]
fn a_beam_gives_way_sideways() {
    let profile = Profile::I {
        height: 200.0,
        width: 100.0,
        web: 5.6,
        flange: 8.5,
        round: 12.0,
    };
    let long = 5000.0;
    let mut second = Support::pin(1);
    (second.values[0], second.values[3]) = (None, Some(0.0));
    let mut first = Support::pin(0);
    first.values[3] = Some(0.0);
    let mut f = Frame {
        points: vec![DVec3::ZERO, DVec3::X * long],
        members: vec![member([0, 1], profile)],
        supports: vec![first, second],
    };
    let bend = |point, by: f64| FrameLoad::Point {
        point,
        force: DVec3::ZERO,
        moment: DVec3::Y * by,
    };
    let loads = [bend(0, 1e6), bend(1, -1e6)];
    let b = watched(|w| compute_frame_buckling(&f, &loads, 1, w)).unwrap();
    let s = profile.section().unwrap();
    let want = kangal_shell::hand::sideways_buckling(
        YOUNG * s.second[0],
        YOUNG / 2.6 * s.twist,
        YOUNG * s.warping,
        long,
    );
    near("the moment", 1e6 * b.factors[0].factor, want, 0.01);
    assert!(b.notes.iter().any(|n| n.contains("warp")));
    f.members[0].warp = [Warp::Flat; 2];
    let flat = watched(|w| compute_frame_buckling(&f, &loads, 1, w)).unwrap();
    assert!(flat.factors[0].factor > 1.05 * b.factors[0].factor);
}

/// Two strips welded over their large faces bend as one that is as thick as
/// both; half the thickness each would give four times the sag.
#[test]
fn two_strips_welded_flat_bend_as_one() {
    let low = strip();
    let high = strip().transformed(&Transform::translation(DVec3::Z * THICK));
    let meshes = [mesh(&low, 5.0), mesh(&high, 5.0)];
    let down = DVec3::Z * -10.0;
    let share = [0.5, 0.5];
    let parts: Vec<ThinPart> = [&low, &high]
        .into_iter()
        .enumerate()
        .map(|(n, s)| {
            let z = THICK * (n as f64 + 0.5);
            let end = |x: f64, out: f64| face(s, [x, 10.0, z], [out, 0.0, 0.0]);
            ThinPart {
                name: ["low", "high"][n],
                mesh: &meshes[n],
                case: ThinCase {
                    solid: s,
                    wall: Wall::Even { material: PLAIN },
                    restraints: vec![Restraint {
                        hold: Hold::Clamp,
                        faces: vec![end(0.0, -1.0)],
                        narrow: Vec::new(),
                    }],
                    loads: vec![load(Action::Force(down * share[n]), end(LONG, 1.0))],
                },
                density: DENSITY,
            }
        })
        .collect();
    let weld = Weld {
        name: "weld".into(),
        bodies: [0, 1],
        faces: [
            vec![face(&low, [50.0, 10.0, THICK], [0.0, 0.0, 1.0])],
            vec![face(&high, [50.0, 10.0, THICK], [0.0, 0.0, -1.0])],
        ],
        gap: 0.0,
    };
    let welds = [weld];
    let r = watched(|w| compute_thin_parts(&parts, &welds, w)).unwrap();
    let sag = 4.0 * 10.0 * LONG.powi(3) / (YOUNG * WIDE * (2.0 * THICK).powi(3));
    near("the sag of both", -tip(&r.field).z, sag, 0.03);
    // Every node and triangle belongs to one of them, and both hold.
    assert_eq!(r.bodies.len(), 2);
    assert_eq!(r.bodies[0].nodes.end, r.bodies[1].nodes.start);
    assert_eq!(r.bodies[1].nodes.end, r.field.nodes.len());
    assert_eq!(r.bodies[1].skin.end, r.field.skin.len());
    assert!((r.field.reactions[0].force + down).length() < 1e-4);
    let modes = watched(|w| compute_thin_parts_modes(&parts, &welds, 1, w)).unwrap();
    let inertia = WIDE * (2.0 * THICK).powi(3) / 12.0;
    let along = DENSITY * 1e-12 * WIDE * 2.0 * THICK;
    let first = 3.516 / (2.0 * PI * LONG * LONG) * (YOUNG * inertia / along).sqrt();
    near(
        "the first frequency",
        modes.field.modes[0].frequency,
        first,
        0.03,
    );
}

/// A strip of 60 by 30 that is 6 thick on its first 25 and 2 on the rest, with
/// one flat side: the pull on its thin end runs beside the middle of the thick
/// part and bends it. By hand: moment F e over 25 with e = 2.
#[test]
fn a_step_in_thickness_is_pulled_out_of_line() {
    use glam::DVec2;
    use kangal_geom::geom::Plane;
    use kangal_geom::prism::prism;
    use kangal_geom::profile::{find_loops, regions, Curve2};
    let outline = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 2.0],
        [25.0, 2.0],
        [25.0, 6.0],
        [0.0, 6.0],
    ];
    let curves: Vec<Curve2> = (0..outline.len())
        .map(|n| Curve2::Line {
            a: DVec2::from_array(outline[n]),
            b: DVec2::from_array(outline[(n + 1) % outline.len()]),
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let solid = prism(&plane, &regions(&find_loops(&curves, 1e-9)), 0.0, 30.0).0;
    let flat = face(&solid, [30.0, 0.0, 15.0], [0.0, -1.0, 0.0]);
    let start = face(&solid, [0.0, 3.0, 15.0], [-1.0, 0.0, 0.0]);
    let end = face(&solid, [60.0, 1.0, 15.0], [1.0, 0.0, 0.0]);
    let chosen = [Chosen {
        faces: vec![flat],
        thickness: Thickness::Everywhere,
        lies: Lies::Middle,
    }];
    let spec = MeshSpec::of_size(5.0);
    let thin = Thin::default();
    let m = watched(|w| mesh_walls(&solid, &spec, &thin, &chosen, w)).unwrap();
    let case = ThinCase {
        solid: &solid,
        wall: Wall::Even { material: PLAIN },
        restraints: vec![Restraint {
            hold: Hold::Clamp,
            faces: vec![start],
            narrow: Vec::new(),
        }],
        loads: vec![load(Action::Force(DVec3::X * 1000.0), end)],
    };
    let r = watched(|w| compute_thin_on(&m, &case, w)).unwrap().field;
    let tips = r.nodes.iter().zip(&r.displacement);
    let tips: Vec<f64> = (tips.filter(|(p, _)| (p.x - 60.0).abs() < 1e-6))
        .map(|(_, u)| u.y)
        .collect();
    let tip = tips.iter().sum::<f64>() / tips.len() as f64;
    let inertia = 30.0 * 6.0_f64.powi(3) / 12.0;
    let by_hand = 1000.0 * 2.0 * (60.0 * 25.0 - 0.5 * 25.0 * 25.0) / (YOUNG * inertia);
    near("the tip", tip, by_hand, 0.02);
}

/// Two strips 1 mm apart, bonded over the gap: the arms carry the shear, so that
/// both bend as one section with a slot. Without the gap they are not joined.
#[test]
fn a_bond_goes_over_a_gap_that_is_allowed() {
    let apart = 1.0;
    let low = strip();
    let high = strip().transformed(&Transform::translation(DVec3::Z * (THICK + apart)));
    let meshes = [mesh(&low, 5.0), mesh(&high, 5.0)];
    let part = |n: usize| {
        let s = [&low, &high][n];
        let z = 0.5 * THICK + n as f64 * (THICK + apart);
        let end = |x: f64, out: f64| face(s, [x, 10.0, z], [out, 0.0, 0.0]);
        ThinPart {
            name: ["low", "high"][n],
            mesh: &meshes[n],
            case: ThinCase {
                solid: s,
                wall: Wall::Even { material: PLAIN },
                restraints: vec![Restraint {
                    hold: Hold::Clamp,
                    faces: vec![end(0.0, -1.0)],
                    narrow: Vec::new(),
                }],
                loads: vec![load(Action::Force(DVec3::Z * -5.0), end(LONG, 1.0))],
            },
            density: DENSITY,
        }
    };
    let parts = [part(0), part(1)];
    let run = |gap: f64| {
        let weld = Weld {
            name: "bond".into(),
            bodies: [0, 1],
            faces: [
                vec![face(&low, [50.0, 10.0, THICK], [0.0, 0.0, 1.0])],
                vec![face(&high, [50.0, 10.0, THICK + apart], [0.0, 0.0, -1.0])],
            ],
            gap,
        };
        watched(|w| compute_thin_parts(&parts, &[weld], w))
    };
    assert!(matches!(run(0.0), Err(AnalysisError::Condition(_))));
    let inertia = WIDE * ((2.0 * THICK + apart).powi(3) - apart.powi(3)) / 12.0;
    let sag = 10.0 * LONG.powi(3) / (3.0 * YOUNG * inertia);
    near("the sag", -tip(&run(apart).unwrap().field).z, sag, 0.04);
}

/// A strip bends far as a thin rod does (`P L² / (E I)` = 4), and folds down on its
/// plastic moment when it yields.
#[test]
fn a_strip_bends_far() {
    let s = strip();
    let mesh = mesh(&s, 10.0);
    let inertia = WIDE * THICK.powi(3) / 12.0;
    let run = |force: f64, wall: FarWall| {
        let case = cantilever(&s, vec![load(Action::Force(DVec3::Z * force), ends(&s)[1])]);
        let part = ThinPart {
            name: "strip",
            mesh: &mesh,
            case,
            density: DENSITY,
        };
        let asked = FarAsked {
            walls: vec![wall],
            largest: 0.2,
        };
        watched(|w| compute_thin_far(&[part], &[], &asked, w)).unwrap()
    };
    let force = 4.0 * YOUNG * inertia / (LONG * LONG);
    let r = run(force, FarWall::Elastic);
    assert_eq!(r.way.early, None);
    let way = LONG * 0.6707f64.hypot(0.3288);
    near("the way", r.way.steps.last().unwrap().moved, way, 0.02);
    near("the reaction", -r.last.field.reaction.z, force, 1e-4);

    // Below the moment at which it yields nothing flows, above it something does.
    let first = 200.0 * WIDE * THICK * THICK / 6.0 / LONG;
    let wall = || FarWall::Yielding {
        hardening: kangal_fe::nonlinear::Hardening::ideal(200.0),
        points: 5,
    };
    let most = |r: &ThinFar| {
        let all = r.kept.last().unwrap().plastic_strain.iter();
        all.copied().fold(0.0, f64::max)
    };
    assert_eq!(most(&run(0.8 * first, wall())), 0.0);
    let r = run(1.25 * first, wall());
    assert!(most(&r) > 0.0 && r.last.field.max_von_mises.value < 1.1 * 200.0);
}

fn blow(striker: Striker, toward: DVec3, speed: f64, time: f64) -> BlowAsked {
    BlowAsked {
        striker,
        toward,
        speed,
        friction: 0.0,
        yields: vec![None],
        ropes: Vec::new(),
        points: 3,
        time,
        samples: 100,
        frames: 4,
    }
}

fn struck(case: ThinCase, asked: &BlowAsked) -> Result<ThinBlow, AnalysisError> {
    let mesh = watched(|w| {
        let thin = Thin {
            cells: Cells::Triangles,
            ..Thin::default()
        };
        mesh_thin(case.solid, &MeshSpec::of_size(5.0), &thin, w)
    })
    .unwrap();
    let part = ThinPart {
        name: "strip",
        mesh: &mesh,
        case,
        density: DENSITY,
    };
    let part = MixedPart::Wall { part, joint: None };
    watched(|w| compute_thin_blow(&[part], &[], asked, w, &mut |_| true))
}

/// A block against the end of a strip that is held at the other one: until the
/// wave is back it pushes with `sqrt(E rho) v` on the section.
#[test]
fn a_block_against_the_end_of_a_strip_feels_its_wave() {
    let s = strip();
    let speed = 1000.0;
    let asked = blow(Striker::Block { mass: 1.0 }, -DVec3::X, speed, 3.5e-5);
    let r = struck(cantilever(&s, Vec::new()), &asked).unwrap();
    assert_eq!(r.early, None);
    let force = (YOUNG * DENSITY * 1e-12).sqrt() * speed * WIDE * THICK;
    let late: Vec<f64> = (r.history.iter())
        .filter(|h| h.time > 1.2e-5)
        .map(|h| h.force)
        .collect();
    let mean = late.iter().sum::<f64>() / late.len() as f64;
    near("the push of the block", mean, force, 0.1);
    let last = r.states.last().unwrap();
    near("the time", last.time, 3.5e-5, 1e-6);
    assert!(r.off < 0.02, "{}", r.off);
    // Its held end stays; the other one goes with the block.
    let moved = |x: f64| {
        let own = last.field.nodes.iter().zip(&last.field.displacement);
        let own: Vec<f64> = own
            .filter(|(p, _)| (p.x - x).abs() < 1e-6)
            .map(|(_, u)| u.x)
            .collect();
        own.iter().sum::<f64>() / own.len() as f64
    };
    assert!(moved(0.0).abs() < 1e-9);
    let way = r.history.last().unwrap().way;
    // The spring of the contact gives way a little.
    near("the way of the end", -moved(LONG), way, 0.2);
}

/// It flies flat against a wall and comes back as fast; held it cannot fly.
#[test]
fn a_strip_flies_against_a_wall() {
    let s = strip();
    let asked = blow(Striker::Wall, -DVec3::Z, 2000.0, 1e-4);
    let free = ThinCase {
        restraints: Vec::new(),
        ..cantilever(&s, Vec::new())
    };
    let r = struck(free, &asked).unwrap();
    let mass = DENSITY * 1e-12 * LONG * WIDE * THICK;
    let given = 0.5 * mass * 2000.0 * 2000.0;
    near("what it brought", r.history[0].motion, given, 1e-6);
    near("what is left", r.history.last().unwrap().motion, given, 0.1);
    let push: f64 = (r.history.windows(2))
        .map(|w| (w[1].time - w[0].time) * w[1].force)
        .sum();
    near("the push of the wall", push, 2.0 * mass * 2000.0, 0.05);
    assert_eq!(r.bodies[0].nodes.len(), r.thickness.len());
    assert!(r.thickness.iter().all(|h| (h - THICK).abs() < 1e-6));
    assert!(struck(cantilever(&s, Vec::new()), &asked).is_err());
}
