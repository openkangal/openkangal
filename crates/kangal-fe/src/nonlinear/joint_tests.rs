// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that yield, joined by faces that can part and by bolts.

use super::test_parts::*;
use super::{Ending, Hardening, Keep, LoadSet, NodeRef, Outcome, Stage, Study};
use crate::coupling::{
    Bolt, Contact, ContactLaw, FaceRef, Link, LinkKind, Model, Point, Section, Standing,
};
use crate::{Material, Problem};
use kangal_field::Mesh;

const SIDE: f64 = 20.0;
pub const AREA: f64 = SIDE * SIDE;

/// A block between two heights over the corner of the axes.
fn piece(from: f64, to: f64, cells: [usize; 3]) -> Mesh {
    block([SIDE, SIDE, to - from], cells, true, |p| {
        [p[0], p[1], p[2] + from]
    })
}

fn in_corner(mesh: &Mesh) -> Problem {
    let mut problem = empty();
    hold(&mut problem, mesh, "x0", 0, 0.0);
    hold(&mut problem, mesh, "y0", 1, 0.0);
    problem
}

/// Two blocks one on the other, the lower one on the ground.
pub fn stack(law: ContactLaw, change: impl Fn(&mut Problem, &Mesh)) -> Model {
    let (lower, upper) = (piece(0.0, 10.0, [3, 3, 2]), piece(10.0, 30.0, [2, 2, 2]));
    let mut a = in_corner(&lower);
    hold(&mut a, &lower, "z0", 2, 0.0);
    let mut b = in_corner(&upper);
    change(&mut b, &upper);
    let mut model = Model::default();
    let i = model.body("Lower", lower, a);
    let j = model.body("Upper", upper, b);
    let faces = [FaceRef::new(i, "z1"), FaceRef::new(j, "z0")];
    let [first, second] = faces;
    model
        .contacts
        .push(Contact::new("Seat", first, second, law));
    model
}

fn last(out: &Outcome) -> &super::HistoryPoint {
    out.history.last().unwrap()
}

/// A soft block pressed past its yield stress by a hard one: as one bar, and
/// the pressure is even.
#[test]
fn a_block_yields_under_a_face_that_can_part() {
    let (stress, tangent) = (300.0, 10_000.0);
    let model = stack(ContactLaw::Smooth, |p, m| {
        force_on(p, m, "z1", [0.0, 0.0, -stress * AREA])
    });
    let hard = Hardening::bilinear(YIELD, tangent, YOUNG);
    let mut study = Study::new(&model, vec![metal(hard), steel()]);
    // Without any load nothing holds the upper block, so a little stays.
    let little = 0.01;
    study = study.then("Off", little);
    let top = nearest(&model.bodies[1].mesh, [0.0, 0.0, 30.0]);
    study.watched.push(NodeRef { body: 1, node: top });
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let flowed = (stress - YIELD) * (1.0 / tangent - 1.0 / YOUNG);
    let down = |k: usize| -out.history[out.kept[k].history].watched[0][2];
    close(
        down(0),
        30.0 * stress / YOUNG + 10.0 * flowed,
        1e-3,
        "pressed",
    );
    let seat = &out.kept[0].contacts[0];
    close(seat.area, AREA, 1e-6, "area");
    close(seat.force[2], -stress * AREA, 1e-3, "force on the lower");
    for (node, p) in &seat.pressure {
        close(*p, stress, 1e-2, &format!("pressure at {node}"));
    }
    // Nearly without force it rests on what stays of the lower one.
    let springs = little * 30.0 * stress / YOUNG;
    close(down(1), 10.0 * flowed + springs, 1e-3, "what stays");
}

/// The upper block is pulled along after it was pressed down: it slides when
/// the friction is used up.
#[test]
fn friction_gives_way_at_its_limit() {
    let (press, friction) = (20_000.0, 0.3);
    let (lower, upper) = (piece(0.0, 10.0, [3, 3, 2]), piece(10.0, 20.0, [2, 2, 1]));
    let (mut a, mut b) = (empty(), empty());
    a.restrain_set(&lower, "z0", [true; 3], 0.0).unwrap();
    hold(&mut b, &upper, "z1", 0, 0.05);
    hold(&mut b, &upper, "z1", 1, 0.0);
    force_on(&mut b, &upper, "z1", [0.0, 0.0, -press]);
    let mut model = Model::default();
    let i = model.body("Lower", lower, a);
    let j = model.body("Upper", upper, b);
    let (first, second) = (FaceRef::new(i, "z1"), FaceRef::new(j, "z0"));
    let law = ContactLaw::Friction(friction);
    model
        .contacts
        .push(Contact::new("Seat", first, second, law));
    let mut study = Study::new(&model, vec![steel(), steel()]);
    study.stages = vec![
        Stage {
            moved: 0.0,
            ..Stage::all("Press", 1, 1.0)
        },
        Stage::all("Pull", 1, 1.0),
    ];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    println!("{:?}", out.kept[1].contacts[0]);
    let held = last(&out).held[0];
    close(-held[0], friction * press, 5e-3, "sliding force");
    close(held[2], press, 1e-3, "press");
    assert_eq!(out.kept[1].contacts[0].standing, Standing::Sliding);
}

/// A cover pressed on its seat by a bolt, then pulled: the tension rises by
/// the share of the bolt until the cover lifts, and is the load from there on.
#[test]
fn a_bolt_is_tightened_first() {
    let (preload, small, large) = (20_000.0, 10_000.0, 30_000.0);
    let mut model = stack(ContactLaw::Smooth, |_, _| {});
    let head = model.point(Point::new("Head", [0.5 * SIDE, 0.5 * SIDE, 30.0]));
    let mut root = Point::new("Root", [0.5 * SIDE, 0.5 * SIDE, 0.0]);
    root.held = [Some(0.0); 6];
    let root = model.point(root);
    model.links.push(Link {
        name: "Under the head".into(),
        point: head,
        face: FaceRef::new(1, "z1"),
        kind: LinkKind::Spreading,
        zone: None,
    });
    let section = Section::round(10.0);
    model.bolts.push(Bolt {
        name: "Bolt".into(),
        ends: [root, head],
        section,
        material: Material {
            e: YOUNG,
            nu: POISSON,
        },
        preload: Some(preload),
    });
    let mut pull = LoadSet::of_model(&model);
    pull.bodies[1] = {
        let mut p = empty();
        force_on(&mut p, &model.bodies[1].mesh, "z1", [0.0, 0.0, small]);
        p.loads
    };
    let mut study = Study::new(&model, vec![steel(), steel()]);
    study.loads = vec![pull];
    study.stages = vec![Stage::all("Pull", 1, 1.0)];
    assert!(super::run(
        &study,
        &mut super::Watch {
            progress: &mut |_| true,
            stopped: &|| false,
            memory: usize::MAX
        }
    )
    .is_err());
    study.stages = vec![
        Stage::tighten("Bolts", 1, 0.0),
        Stage::all("Pull", 1, 1.0),
        Stage::all("Lift", 1, large / small),
    ];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let tension = |k: usize| out.history[out.kept[k].history].tensions[0];
    close(tension(0), preload, 1e-9, "preload");
    let share = section.area / (section.area + AREA);
    close(
        tension(1),
        preload + small * share,
        1e-3,
        "tension under load",
    );
    let seat = |k: usize| out.kept[k].contacts[0].force[2];
    close(
        -seat(1),
        preload + small * share - small,
        1e-3,
        "what is left",
    );
    close(tension(2), large, 1e-3, "tension when lifted");
    assert_eq!(out.kept[2].contacts[0].standing, Standing::Open);
}

/// The lower block is stretched along x by its supports, which takes 21 000 N;
/// the 10 N on the upper one still have to arrive in the joint.
#[test]
fn a_light_push_counts_beside_a_stretched_body() {
    let push = 10.0;
    let mut model = stack(ContactLaw::Smooth, |p, m| {
        force_on(p, m, "z1", [0.0, 0.0, -push])
    });
    let mesh = model.bodies[0].mesh.clone();
    hold(&mut model.bodies[0].problem, &mesh, "x1", 0, 0.01);
    let study = Study::new(&model, vec![metal(Hardening::ideal(YIELD)), steel()]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let force = out.kept[0].contacts[0].force;
    println!("{force:?}, left {:.1e}", last(&out).quality.left);
    close(force[2], -push, 1e-3, "force on the lower");
}

/// A cover pressed near one edge lifts at the other. What touches follows from
/// the loads alone, so one step does, and gives what many give; those are
/// taken when every one is asked for.
#[test]
fn smooth_faces_of_elastic_bodies_need_no_steps() {
    let mut model = stack(ContactLaw::Smooth, |_, _| {});
    let mesh = model.bodies[1].mesh.clone();
    let mut led = empty();
    hold(&mut led, &mesh, "y0", 1, 0.0);
    let edge = |p: &[f64; 3]| (p[2] - 30.0).abs() < 1e-9 && (p[0] - 5.0).abs() < 1e-9;
    for (n, _) in (0u32..).zip(&mesh.nodes).filter(|n| edge(n.1)) {
        pin(&mut led, n, 0);
        let force = [0.0, 0.0, -1_000.0];
        led.loads.push(crate::Load::Nodal { node: n, force });
    }
    model.bodies[1].problem = led;
    let seat = |keep: Keep| {
        let mut study = Study::new(&model, vec![steel(), steel()]);
        study.keep = keep;
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let own = out.kept.last().unwrap().contacts[0].clone();
        println!("{} steps, {own:?}", out.history.len() - 1);
        (out.history.len() - 1, own)
    };
    let ((one, at_once), (many, stepped)) = (seat(Keep::Ends), seat(Keep::All));
    assert!(one == 1 && many > 3, "{one} {many}");
    assert_eq!(at_once.standing, Standing::PartlyOpen);
    close(at_once.force[2], stepped.force[2], 1e-3, "force");
    close(at_once.area, stepped.area, 1e-2, "area");
    close(at_once.gap, stepped.gap, 1e-2, "gap");
}

/// Two blocks pressed together and turned by a sixth of a circle meanwhile:
/// the faces press as if they had not been turned.
#[test]
fn faces_press_the_same_when_they_turn() {
    let pressed = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        // Turned about the x axis, `down` nearer to each other.
        let to = |p: [f64; 3], down: f64| {
            let (y, z) = (p[1], p[2] - down);
            [0.0, cos * y - sin * z - p[1], sin * y + cos * z - p[2]]
        };
        let (lower, upper) = (piece(0.0, 10.0, [3, 3, 2]), piece(10.0, 20.0, [2, 2, 2]));
        let place = |mesh: &Mesh, set: &str, down: f64| {
            let mut problem = empty();
            for &n in &mesh.node_sets[set] {
                let u = to(mesh.nodes[n as usize], down);
                for (k, value) in u.into_iter().enumerate() {
                    pin(&mut problem, n, k as u8);
                    problem.restraints.last_mut().unwrap().value = value;
                }
            }
            problem
        };
        let (a, b) = (place(&lower, "z0", 0.0), place(&upper, "z1", 0.02));
        let mut model = Model::default();
        let i = model.body("Lower", lower, a);
        let j = model.body("Upper", upper, b);
        let (first, second) = (FaceRef::new(i, "z1"), FaceRef::new(j, "z0"));
        let law = ContactLaw::Smooth;
        model
            .contacts
            .push(Contact::new("Seat", first, second, law));
        let study = Study {
            large: true,
            ..Study::new(&model, vec![steel(), steel()])
        };
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        out.kept[0].contacts[0].force
    };
    let (still, turned) = (pressed(0.0), pressed(std::f64::consts::FRAC_PI_3));
    let size = |f: [f64; 3]| f.iter().map(|x| x * x).sum::<f64>().sqrt();
    println!("{still:?} {turned:?}");
    assert!(size(still) > 10_000.0);
    close(size(turned), size(still), 2e-3, "force");
    // It turned with the faces.
    close(-turned[2], 0.5 * size(still), 1e-2, "its part along z");
}
