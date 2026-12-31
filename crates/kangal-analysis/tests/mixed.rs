// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls, bars and solids in one model against the formulas for beams
//! (docs/design/thin-part-case.md, "Walls, bars and solids in one study").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::thin::bars::*;
use kangal_analysis::thin::mixed::*;
use kangal_analysis::thin::*;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use std::f64::consts::{FRAC_PI_2, PI};

/// Without contraction a strip is a beam in every kind.
const PLAIN: Material = Material {
    young: 210_000.0,
    poisson: 0.0,
};
const DENSITY: f64 = 7850.0;
/// Of one piece of the strip.
const LONG: f64 = 100.0;
const WIDE: f64 = 20.0;
const THICK: f64 = 4.0;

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

#[derive(Clone, Copy, Debug, PartialEq)]
enum As {
    Wall,
    Bar,
    Solid,
}
use As::{Bar, Solid as Full, Wall as Thinly};

/// What a body needs before it is a part.
struct Ready {
    kind: As,
    solid: Solid,
    walls: Option<ThinMesh>,
    shape: Option<BarShape>,
    mesh: Option<Meshed>,
}

fn ready(kind: As, solid: Solid, size: f64) -> Ready {
    let spec = MeshSpec::of_size(size);
    let walls = (kind == Thinly)
        .then(|| watched(|w| mesh_thin(&solid, &spec, &Thin::default(), w)).unwrap());
    let shape = (kind == Bar).then(|| bar_of(&solid, || false).unwrap());
    let mesh = (kind == Full).then(|| {
        let parabolic = MeshSpec {
            parabolic: true,
            ..spec.clone()
        };
        watched(|w| kangal_analysis::mesh(&solid, &parabolic, w)).unwrap()
    });
    Ready {
        kind,
        solid,
        walls,
        shape,
        mesh,
    }
}

impl Ready {
    fn part(&self, restraints: Vec<Restraint>, loads: Vec<Load>) -> MixedPart<'_> {
        match self.kind {
            Thinly => MixedPart::Wall {
                part: ThinPart {
                    name: "wall",
                    mesh: self.walls.as_ref().unwrap(),
                    case: ThinCase {
                        solid: &self.solid,
                        wall: Wall::Even { material: PLAIN },
                        restraints,
                        loads,
                    },
                    density: DENSITY,
                },
                joint: None,
            },
            Bar => MixedPart::Bar(BarPart {
                name: "bar",
                solid: &self.solid,
                shape: self.shape.as_ref().unwrap(),
                material: PLAIN,
                density: DENSITY,
                restraints,
                loads,
                hinges: Vec::new(),
                waves: Vec::new(),
            }),
            Full => MixedPart::Solid(SolidPart {
                name: "solid",
                solid: &self.solid,
                mesh: self.mesh.as_ref().unwrap(),
                material: PLAIN,
                density: DENSITY,
                restraints,
                loads,
            }),
        }
    }
}

fn clamp(faces: Vec<usize>) -> Vec<Restraint> {
    vec![Restraint {
        hold: Hold::Clamp,
        faces,
        narrow: Vec::new(),
    }]
}

/// The strip in pieces one after the other along x.
fn strip(kinds: &[As]) -> Vec<Ready> {
    let at = |n: usize| Transform::translation(DVec3::X * (n as f64 * LONG));
    let piece = |(n, kind): (usize, &As)| {
        let solid = block(LONG, WIDE, THICK).transformed(&at(n));
        ready(*kind, solid, 5.0)
    };
    kinds.iter().enumerate().map(piece).collect()
}

/// The faces of piece `n` at its start and its end.
fn ends(r: &Ready, n: usize) -> [usize; 2] {
    let x = n as f64 * LONG;
    [
        plane_face(&r.solid, [x, 10.0, 2.0], [-1.0, 0.0, 0.0]),
        plane_face(&r.solid, [x + LONG, 10.0, 2.0], [1.0, 0.0, 0.0]),
    ]
}

/// Held at the start, with `load` at the end.
fn parts(all: &[Ready], load: Option<Action>) -> (Vec<MixedPart<'_>>, Vec<Weld>) {
    let last = all.len() - 1;
    let part = |(n, r): (usize, &'_ Ready)| -> (Vec<Restraint>, Vec<Load>) {
        let own = ends(r, n);
        let held = if n == 0 { vec![own[0]] } else { Vec::new() };
        let loads = load.filter(|_| n == last).map(|action| Load {
            action,
            faces: vec![own[1]],
        });
        (clamp(held), loads.into_iter().collect())
    };
    let made = all.iter().enumerate().map(|(n, r)| {
        let (held, loads) = part((n, r));
        r.part(held, loads)
    });
    let weld = |n: usize| Weld {
        name: format!("weld {n}"),
        bodies: [n, n + 1],
        faces: [vec![ends(&all[n], n)[1]], vec![ends(&all[n + 1], n + 1)[0]]],
        gap: 0.0,
    };
    (made.collect(), (0..last).map(weld).collect())
}

const ORDERS: [[As; 3]; 6] = [
    [Full, Thinly, Bar],
    [Full, Bar, Thinly],
    [Thinly, Full, Bar],
    [Thinly, Bar, Full],
    [Bar, Full, Thinly],
    [Bar, Thinly, Full],
];

/// A strip of three kinds bends as one beam, whichever comes first, across its
/// thickness and across its width.
#[test]
fn a_strip_of_three_kinds_is_one_beam() {
    let whole = 3.0 * LONG;
    for kinds in ORDERS {
        let all = strip(&kinds);
        for (force, inertia) in [
            (DVec3::Z * -10.0, WIDE * THICK.powi(3) / 12.0),
            (DVec3::Y * 100.0, THICK * WIDE.powi(3) / 12.0),
        ] {
            let (parts, welds) = parts(&all, Some(Action::Force(force)));
            let r = watched(|w| compute_mixed(&parts, &welds, w)).unwrap();
            let f = &r.all.field;
            let shear = PLAIN.young / 2.0 * WIDE * THICK * 5.0 / 6.0;
            let p = force.length();
            let sag = p * whole.powi(3) / (3.0 * PLAIN.young * inertia) + p * whole / shear;
            near(
                &format!("{kinds:?} {force}"),
                f.max_displacement.value,
                sag,
                0.01,
            );
            assert!((f.applied - force).length() < 1e-6 * p, "{}", f.applied);
            let held = f.reactions[0];
            assert!((held.force + force).length() < 1e-4 * p, "{held:?}");
            near("the moment", held.moment.length(), p * whole, 1e-3);
            // The bodies share the fields among them in their order.
            assert_eq!(r.all.bodies.len(), 3);
            assert_eq!(r.all.bodies[2].nodes.end, f.nodes.len());
            assert_eq!(r.all.bodies[2].skin.end, f.skin.len());
            assert_eq!(r.all.under.len(), f.skin.len());
            assert_eq!(r.all.thickness.len(), f.nodes.len());
            let bar = kinds.iter().position(|k| *k == Bar).unwrap();
            assert_eq!(r.bars[0].0, bar);
            let from = whole - bar as f64 * LONG;
            near("the moment of the bar", r.bars[0].1.moment, p * from, 0.01);
        }
    }
}

#[test]
fn a_strip_of_three_kinds_swings_and_buckles() {
    let whole = 3.0 * LONG;
    let ei = PLAIN.young * WIDE * THICK.powi(3) / 12.0;
    let along = DENSITY * 1e-12 * WIDE * THICK;
    for kinds in [ORDERS[0], ORDERS[3]] {
        let all = strip(&kinds);
        let (still, welds) = parts(&all, None);
        let r = watched(|w| compute_mixed_modes(&still, &welds, 2, w)).unwrap();
        let first = 3.516 / (2.0 * PI * whole * whole) * (ei / along).sqrt();
        near("the frequency", r.field.modes[0].frequency, first, 0.01);
        near("the mass", r.field.mass, 1000.0 * along * whole, 1e-6);
        let critical = PI * PI * ei / (4.0 * whole * whole);
        let press = Action::Force(DVec3::NEG_X * critical);
        let (pressed, welds) = parts(&all, Some(press));
        let r = watched(|w| compute_mixed_buckling(&pressed, &welds, 1, w)).unwrap();
        near("the factor", r.factors[0].factor, 1.0, 0.015);
        assert_eq!(r.factors[0].shape.len(), r.nodes.len());
    }
}

/// A portal of two posts and a beam on solid feet, pushed at its corner. Every
/// post carries half of the push `V` at the middle line of the beam, `e` over its
/// end: `Mb (h + L/6) = V (h²/2 + e h)` for the moment at the end of the beam,
/// one section everywhere. The feet give way a little under the posts.
#[test]
fn a_portal_stands_on_solid_feet() {
    const HIGH: f64 = 300.0;
    const SPAN: f64 = 300.0;
    const SIDE: f64 = 10.0;
    let up = Transform::rotation(DVec3::ZERO, DVec3::Y, -FRAC_PI_2).unwrap();
    let post = |x: f64| {
        let own = block(HIGH, SIDE, SIDE).transformed(&up);
        // Turned it lies on the other side of x = 0.
        own.transformed(&Transform::translation(DVec3::new(x + SIDE, 0.0, 0.0)))
    };
    let foot = |x: f64| {
        let own = block(50.0, 50.0, 20.0);
        own.transformed(&Transform::translation(DVec3::new(x - 20.0, -20.0, -20.0)))
    };
    let beam = block(SPAN + SIDE, SIDE, SIDE).transformed(&Transform::translation(DVec3::Z * HIGH));
    let all = [
        ready(Full, foot(0.0), 8.0),
        ready(Full, foot(SPAN), 8.0),
        ready(Bar, post(0.0), 8.0),
        ready(Bar, post(SPAN), 8.0),
        ready(Bar, beam, 8.0),
    ];
    let bottom = |n: usize, x: f64| {
        let z = if n < 2 { -20.0 } else { 0.0 };
        plane_face(&all[n].solid, [x + 5.0, 5.0, z], [0.0, 0.0, -1.0])
    };
    let top =
        |n: usize, x: f64, z: f64| plane_face(&all[n].solid, [x + 5.0, 5.0, z], [0.0, 0.0, 1.0]);
    let push = Load {
        action: Action::Force(DVec3::X * 100.0),
        faces: vec![plane_face(
            &all[4].solid,
            [0.0, 5.0, HIGH + 5.0],
            [-1.0, 0.0, 0.0],
        )],
    };
    let parts = [
        all[0].part(clamp(vec![bottom(0, 0.0)]), Vec::new()),
        all[1].part(clamp(vec![bottom(1, SPAN)]), Vec::new()),
        all[2].part(clamp(Vec::new()), Vec::new()),
        all[3].part(clamp(Vec::new()), Vec::new()),
        all[4].part(clamp(Vec::new()), vec![push]),
    ];
    let under = plane_face(&all[4].solid, [150.0, 5.0, HIGH], [0.0, 0.0, -1.0]);
    let weld = |bodies: [usize; 2], faces: [usize; 2]| Weld {
        name: "weld".into(),
        bodies,
        faces: faces.map(|f| vec![f]),
        gap: 0.0,
    };
    let welds = [
        weld([0, 2], [top(0, 0.0, 0.0), bottom(2, 0.0)]),
        weld([1, 3], [top(1, SPAN, 0.0), bottom(3, SPAN)]),
        weld([2, 4], [top(2, 0.0, HIGH), under]),
        weld([3, 4], [top(3, SPAN, HIGH), under]),
    ];
    let r = watched(|w| compute_mixed(&parts, &welds, w)).unwrap();
    let range = r.all.bodies[4].nodes.clone();
    let own = &r.all.field.displacement[range];
    let sway = own.iter().map(|u| u.x).sum::<f64>() / own.len() as f64;
    let ei = PLAIN.young * SIDE.powi(4) / 12.0;
    let (push, arm) = (50.0, 0.5 * SIDE);
    let of_beam = push * (0.5 * HIGH * HIGH + arm * HIGH) / (HIGH + SPAN / 6.0);
    let of_post = of_beam - push * arm;
    let turn = of_beam * SPAN / 6.0;
    let want = (push * HIGH.powi(3) / 3.0 - of_post * HIGH * HIGH / 2.0 + turn * arm) / ei;
    near("the sway", sway, want, 0.03);
}

/// A solid that lies on a plate, and two solids on each other, carry over what
/// they are pushed with; faces apart are refused.
#[test]
fn sides_that_lie_on_each_other_hold() {
    let plate = ready(Thinly, block(100.0, 60.0, 3.0), 8.0);
    let on = |z: f64| {
        block(20.0, 20.0, 15.0).transformed(&Transform::translation(DVec3::new(40.0, 20.0, z)))
    };
    let (low, high) = (ready(Full, on(3.0), 6.0), ready(Full, on(18.0), 5.0));
    let face = |r: &Ready, p: [f64; 3], n: [f64; 3]| plane_face(&r.solid, p, n);
    let (down, up) = ([0.0, 0.0, -1.0], [0.0, 0.0, 1.0]);
    let held = vec![
        face(&plate, [0.0, 30.0, 1.5], [-1.0, 0.0, 0.0]),
        face(&plate, [100.0, 30.0, 1.5], [1.0, 0.0, 0.0]),
    ];
    let force = DVec3::new(20.0, 0.0, -50.0);
    let push = Load {
        action: Action::Force(force),
        faces: vec![face(&high, [50.0, 30.0, 33.0], up)],
    };
    let parts = [
        plate.part(clamp(held), Vec::new()),
        low.part(clamp(Vec::new()), Vec::new()),
        high.part(clamp(Vec::new()), vec![push]),
    ];
    let weld = |bodies: [usize; 2], faces: [usize; 2]| Weld {
        name: "Bond.1".into(),
        bodies,
        faces: faces.map(|f| vec![f]),
        gap: 0.0,
    };
    let first = [
        face(&plate, [50.0, 30.0, 3.0], up),
        face(&low, [50.0, 30.0, 3.0], down),
    ];
    let second = [
        face(&low, [50.0, 30.0, 18.0], up),
        face(&high, [50.0, 30.0, 18.0], down),
    ];
    let welds = [weld([0, 1], first), weld([1, 2], second)];
    let r = watched(|w| compute_mixed(&parts, &welds, w)).unwrap();
    let answer = r.all.field.reactions[0];
    assert!((answer.force + force).length() < 1e-4, "{answer:?}");
    // About the middle of the held ends the push has an arm.
    let arm = DVec3::new(50.0, 30.0, 33.0) - answer.at;
    let want = -arm.cross(force);
    assert!((answer.moment - want).length() < 0.01 * want.length());
    // The upper solid does not come near the plate.
    let apart = weld([0, 2], [first[0], second[1]]);
    let e = watched(|w| compute_mixed(&parts, &[welds[0].clone(), apart], w)).unwrap_err();
    assert!(e.to_string().contains("Bond.1"), "{e}");
}

/// A pulled strip that stands on three planes: each carries only what is along
/// its own normal, though they share edges, whichever is named first.
#[test]
fn planes_that_meet_carry_each_its_own() {
    for kind in [Thinly, Full] {
        let strip = ready(kind, block(LONG, WIDE, THICK), 5.0);
        let [start, end] = ends(&strip, 0);
        let side = plane_face(&strip.solid, [50.0, 0.0, 2.0], [0.0, -1.0, 0.0]);
        let below = plane_face(&strip.solid, [50.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
        let slides = |face: usize| Restraint {
            hold: Hold::Slide,
            faces: vec![face],
            narrow: Vec::new(),
        };
        let force = DVec3::X * 1000.0;
        for order in [[start, side, below], [below, side, start]] {
            let pull = Load {
                action: Action::Force(force),
                faces: vec![end],
            };
            let parts = [strip.part(order.map(slides).to_vec(), vec![pull])];
            let r = watched(|w| compute_mixed(&parts, &[], w)).unwrap();
            for (own, face) in r.all.field.reactions.iter().zip(order) {
                let want = if face == start { -force } else { DVec3::ZERO };
                assert!((own.force - want).length() < 0.01, "{kind:?} {own:?}");
            }
        }
    }
}

fn blow(striker: Striker, toward: DVec3, speed: f64, time: f64) -> BlowAsked {
    BlowAsked {
        striker,
        toward,
        speed,
        friction: 0.0,
        yields: vec![None; 2],
        ropes: Vec::new(),
        points: 3,
        time,
        samples: 100,
        frames: 4,
    }
}

/// The strip in two pieces, of triangles where it is a wall and with straight
/// sides where it is a solid.
fn struck(kinds: [As; 2], held: bool, asked: &BlowAsked) -> Result<ThinBlow, AnalysisError> {
    let mut all = strip(&kinds);
    for r in &mut all {
        let spec = MeshSpec::of_size(5.0);
        let thin = Thin {
            cells: Cells::Triangles,
            ..Thin::default()
        };
        if r.kind == Thinly {
            r.walls = Some(watched(|w| mesh_thin(&r.solid, &spec, &thin, w)).unwrap());
        }
        if r.kind == Full {
            r.mesh = Some(watched(|w| kangal_analysis::mesh(&r.solid, &spec, w)).unwrap());
        }
    }
    let (mut parts, welds) = parts(&all, None);
    if !held {
        parts = all.iter().map(|r| r.part(Vec::new(), Vec::new())).collect();
    }
    watched(|w| compute_thin_blow(&parts, &welds, asked, w, &mut |_| true))
}

/// A wave goes on from a solid into a wall, and the other way: a block against the
/// end feels `sqrt(E rho) v` on the section until it is back from the far end.
#[test]
fn a_wave_goes_through_the_joint_of_a_solid_and_a_wall() {
    let speed = 1000.0;
    // To the far end and back it needs 77 microseconds, to the joint and back 39.
    let asked = blow(Striker::Block { mass: 1.0 }, -DVec3::X, speed, 7e-5);
    let force = (PLAIN.young * DENSITY * 1e-12).sqrt() * speed * WIDE * THICK;
    // The push slows the block of 1 kg down, and falls with its speed.
    let at = |time: f64| force * (-force / speed * 1e3 * time).exp();
    for kinds in [[Full, Thinly], [Thinly, Full], [Bar, Bar]] {
        let r = struck(kinds, true, &asked).unwrap();
        assert_eq!(r.early, None);
        let mean = |from: f64, to: f64| {
            let own = r.history.iter().filter(|h| h.time > from && h.time < to);
            let own: Vec<f64> = own.map(|h| h.force).collect();
            own.iter().sum::<f64>() / own.len() as f64
        };
        near("the push at first", mean(1.2e-5, 3.5e-5), at(2.35e-5), 0.1);
        near(
            "the push after the joint",
            mean(4.5e-5, 7e-5),
            at(5.75e-5),
            0.1,
        );
        assert!(r.off < 0.03, "{}", r.off);
        assert_eq!(r.bodies.len(), 2);
        let last = r.states.last().unwrap();
        assert_eq!(r.bodies[1].nodes.end, last.field.nodes.len());
        assert_eq!(r.thickness.len(), last.field.nodes.len());
        let Some(solid) = kinds.iter().position(|k| *k == Full) else {
            continue;
        };
        assert!(r.thickness[r.bodies[solid].nodes.clone()]
            .iter()
            .all(|h| *h == 0.0));
    }
}

/// A bar at the end of a wall or of a solid flies along and nothing is lost.
#[test]
fn a_bar_flies_with_what_it_is_joined_to() {
    let speed = 2000.0;
    let asked = blow(Striker::Wall, -DVec3::Z, speed, 5e-5);
    let mass = DENSITY * 1e-12 * 2.0 * LONG * WIDE * THICK;
    for kinds in [[Full, Bar], [Bar, Thinly]] {
        let r = struck(kinds, false, &asked).unwrap();
        assert_eq!(r.early, None);
        let given = 0.5 * mass * speed * speed;
        near("what they bring", r.history[0].motion, given, 0.01);
        assert!(r.off < 0.03, "{}", r.off);
        let last = r.states.last().unwrap();
        assert_eq!(r.bodies[1].nodes.end, last.field.nodes.len());
        // What is joined stays together.
        let at = |body: usize| {
            let own = r.bodies[body].nodes.clone();
            let near = own.filter(|n| (last.field.nodes[*n].x - LONG).abs() < 1e-6);
            let all: Vec<DVec3> = near.map(|n| last.field.displacement[n]).collect();
            all.iter().sum::<DVec3>() / all.len() as f64
        };
        let gone = speed * last.time;
        assert!(at(0).distance(at(1)) < 0.1 * gone, "{kinds:?}");
    }
}

/// They fly as one piece, and the wall sends back what they bring. Held they
/// cannot fly.
#[test]
fn a_solid_and_a_wall_fly_together() {
    let speed = 2000.0;
    let asked = blow(Striker::Wall, -DVec3::Z, speed, 1e-4);
    let r = struck([Full, Thinly], false, &asked).unwrap();
    let mass = DENSITY * 1e-12 * 2.0 * LONG * WIDE * THICK;
    let given = 0.5 * mass * speed * speed;
    near("what they bring", r.history[0].motion, given, 1e-3);
    let push: f64 = (r.history.windows(2))
        .map(|w| (w[1].time - w[0].time) * w[1].force)
        .sum();
    near("the push of the wall", push, 2.0 * mass * speed, 0.2);
    assert!(struck([Full, Thinly], true, &asked).is_err());
}
