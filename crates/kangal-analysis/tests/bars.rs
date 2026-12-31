// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars drawn as solids against the formulas for beams
//! (docs/design/frame-case.md).

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::thin::bars::*;
use kangal_analysis::thin::{frame, Weld};
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use std::f64::consts::{FRAC_PI_2, PI};

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};
const DENSITY: f64 = 7850.0;
const LONG: f64 = 400.0;
const WIDE: f64 = 10.0;
const HIGH: f64 = 20.0;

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

fn shape(s: &Solid) -> BarShape {
    bar_of(s, || false).unwrap()
}

fn part<'a>(solid: &'a Solid, shape: &'a BarShape, clamped: &[usize]) -> BarPart<'a> {
    let faces = clamped.iter().flat_map(|e| shape.end_faces[*e].clone());
    BarPart {
        name: "bar",
        solid,
        shape,
        material: STEEL,
        density: DENSITY,
        restraints: vec![Restraint {
            hold: Hold::Clamp,
            faces: faces.collect(),
            narrow: Vec::new(),
        }],
        loads: Vec::new(),
        hinges: Vec::new(),
        waves: Vec::new(),
    }
}

/// The sag at the end of a bar held at the other, with its shear.
fn sag(force: f64, inertia: f64) -> f64 {
    let shear = STEEL.young / 2.6 * WIDE * HIGH * 5.0 / 6.0;
    force * LONG.powi(3) / (3.0 * STEEL.young * inertia) + force * LONG / shear
}

const STRONG: f64 = WIDE * HIGH * HIGH * HIGH / 12.0;
const WEAK: f64 = HIGH * WIDE * WIDE * WIDE / 12.0;

#[test]
fn a_block_is_a_bar_along_its_longest_side() {
    let s = block(LONG, WIDE, HIGH);
    let b = shape(&s);
    near("the length", b.length(), LONG, 1e-9);
    near("the area", b.section.area, WIDE * HIGH, 1e-9);
    let [p, q] = b.section.second;
    near("the strong side", p.max(q), STRONG, 1e-6);
    near("the weak side", p.min(q), WEAK, 1e-6);
    assert!(b.ends.iter().all(|e| (e.y - 5.0).hypot(e.z - 10.0) < 1e-6));
    // The bracket has holes and a corner.
    assert!(bar_of(&bracket(), || false).is_err());
}

#[test]
fn it_bends_under_a_force_at_its_end_and_on_its_side() {
    let s = block(LONG, WIDE, HIGH);
    let b = shape(&s);
    let far = usize::from(b.ends[1].x > b.ends[0].x);
    let mut p = part(&s, &b, &[1 - far]);
    p.loads = vec![Load {
        action: Action::Force(DVec3::Z * -100.0),
        faces: b.end_faces[far].clone(),
    }];
    let r = watched(|w| compute_bars(&[p.clone()], &[], FlatEnds::Clamped, w)).unwrap();
    let at_end = sag(100.0, STRONG);
    near("the sag", r.field.max_displacement.value, at_end, 0.002);
    let stress = 100.0 * LONG * HIGH / 2.0 / STRONG;
    near(
        "the stress",
        r.bars[0].worst().unwrap().von_mises,
        stress,
        0.01,
    );
    let held = r.field.reactions[0];
    assert!((held.force - DVec3::Z * 100.0).length() < 1e-4, "{held:?}");
    near("the moment", held.moment.length(), 100.0 * LONG, 1e-6);

    // An even pressure on the top, as forces on its points.
    let top = plane_face(&s, [200.0, 5.0, HIGH], [0.0, 0.0, 1.0]);
    p.loads = vec![Load {
        action: Action::Pressure(0.01),
        faces: vec![top],
    }];
    let r = watched(|w| compute_bars(&[p], &[], FlatEnds::Clamped, w)).unwrap();
    let even = 0.01 * WIDE * LONG.powi(4) / (8.0 * STEEL.young * STRONG);
    near("the even sag", r.field.max_displacement.value, even, 0.01);
    near("the load", -r.field.applied.z, 0.01 * WIDE * LONG, 1e-9);
}

#[test]
fn it_swings_and_buckles() {
    let s = block(LONG, WIDE, HIGH);
    let b = shape(&s);
    let mut p = part(&s, &b, &[0]);
    let modes = watched(|w| compute_bars_modes(&[p.clone()], &[], FlatEnds::Clamped, 1, w));
    let modes = modes.unwrap().field;
    let along = DENSITY * 1e-12 * WIDE * HIGH;
    let first = 3.516 / (2.0 * PI * LONG * LONG) * (STEEL.young * WEAK / along).sqrt();
    near("the frequency", modes.modes[0].frequency, first, 0.005);
    near(
        "the mass",
        modes.mass,
        DENSITY * 1e-9 * LONG * WIDE * HIGH,
        1e-6,
    );
    let critical = PI * PI * STEEL.young * WEAK / (4.0 * LONG * LONG);
    p.loads = vec![Load {
        action: Action::NormalForce(critical),
        faces: b.end_faces[1].clone(),
    }];
    let r = watched(|w| compute_bars_buckling(&[p], &[], FlatEnds::Clamped, 1, w)).unwrap();
    near("the factor", r.factors[0].factor, 1.0, 0.005);
    // Every node and triangle of the skin belongs to the bar.
    assert_eq!(r.bodies[0].nodes, 0..r.nodes.len());
    assert_eq!(r.bodies[0].skin, 0..r.skin.len());
}

/// Two bars one after the other bend as one that is as long as both.
#[test]
fn two_bars_joined_at_their_ends_are_one() {
    let first = block(0.5 * LONG, WIDE, HIGH);
    let second = first.transformed(&Transform::translation(DVec3::X * 0.5 * LONG));
    let (a, b) = (shape(&first), shape(&second));
    let end = |b: &BarShape, x: f64| (0..2).find(|e| (b.ends[*e].x - x).abs() < 1e-6).unwrap();
    let held = part(&first, &a, &[end(&a, 0.0)]);
    let mut free = part(&second, &b, &[]);
    free.loads = vec![Load {
        action: Action::Force(DVec3::Z * -100.0),
        faces: b.end_faces[end(&b, LONG)].clone(),
    }];
    let weld = Weld {
        name: "weld".into(),
        bodies: [0, 1],
        faces: [
            a.end_faces[end(&a, 0.5 * LONG)].clone(),
            b.end_faces[end(&b, 0.5 * LONG)].clone(),
        ],
        gap: 0.0,
    };
    let parts = [held, free];
    let welds = [weld];
    let r = watched(|w| compute_bars(&parts, &welds, FlatEnds::Clamped, w)).unwrap();
    near(
        "the sag of both",
        r.field.max_displacement.value,
        sag(100.0, STRONG),
        0.002,
    );
    assert_eq!(r.bodies[1].nodes.end, r.field.nodes.len());
    // Without the joint the second one falls.
    assert!(watched(|w| compute_bars(&parts, &[], FlatEnds::Clamped, w)).is_err());
}

/// A post that stands on the middle of a beam held at both ends.
#[test]
fn a_post_on_a_beam() {
    let beam = block(LONG, WIDE, HIGH);
    let turn = Transform::rotation(DVec3::ZERO, DVec3::Y, -FRAC_PI_2).unwrap();
    let post = block(100.0, WIDE, HIGH).transformed(&turn);
    let (lo, hi) = {
        let s = shape(&post);
        (s.ends[0].min(s.ends[1]), s.ends[0].max(s.ends[1]))
    };
    let foot = DVec3::new(0.5 * (lo.x + hi.x), lo.y, lo.z);
    let to = DVec3::new(0.5 * LONG, 5.0, HIGH);
    let post = post.transformed(&Transform::translation(to - foot));
    let (a, b) = (shape(&beam), shape(&post));
    let low = usize::from(b.ends[1].z < b.ends[0].z);
    let mut standing = part(&post, &b, &[]);
    standing.loads = vec![Load {
        action: Action::NormalForce(1000.0),
        faces: b.end_faces[1 - low].clone(),
    }];
    let weld = Weld {
        name: "foot".into(),
        bodies: [0, 1],
        faces: [
            vec![plane_face(&beam, [10.0, 5.0, HIGH], [0.0, 0.0, 1.0])],
            b.end_faces[low].clone(),
        ],
        gap: 0.0,
    };
    let parts = [part(&beam, &a, &[0, 1]), standing];
    let r = watched(|w| compute_bars(&parts, &[weld], FlatEnds::Clamped, w)).unwrap();
    // `F L / 8` at the ends and in the middle of the beam.
    let stress = 1000.0 * LONG / 8.0 * HIGH / 2.0 / STRONG;
    let worst = r.bars[0].worst().unwrap();
    near("the stress of the beam", worst.von_mises, stress, 0.02);
    near(
        "the push in the post",
        -r.bars[1].places[0].tension,
        1000.0,
        1e-6,
    );
}

/// Force across the end, `P L² / (E I)` = 4: published ways of a thin rod.
#[test]
fn a_bar_bends_far() {
    let s = block(LONG, WIDE, HIGH);
    let b = shape(&s);
    let far = usize::from(b.ends[1].x > b.ends[0].x);
    let mut p = part(&s, &b, &[1 - far]);
    let force = 4.0 * STEEL.young * WEAK / (LONG * LONG);
    p.loads = vec![Load {
        action: Action::Force(DVec3::Y * force),
        faces: b.end_faces[far].clone(),
    }];
    let r = watched(|w| compute_bars_far(&[p], &[], FlatEnds::Clamped, &[None], 0.2, w));
    let r = r.unwrap();
    assert_eq!((r.way.early.clone(), r.way.peak), (None, None));
    near("the loads", r.way.reached(), 1.0, 1e-9);
    let way = LONG * 0.6707f64.hypot(0.3288);
    near("the way", r.way.steps.last().unwrap().moved, way, 0.01);
    let held = &r.last.field.reactions[0];
    near("the reaction", -held.force.y, force, 1e-5);
    // Its arm is what is left of the length.
    let moment = force * LONG * (1.0 - 0.3288);
    near("the moment", held.moment.length(), moment, 0.01);
    assert_eq!(r.kept.last().unwrap().part, 1.0);
}

/// 1 % longer than its way it hangs through by 0.0614 of it, whatever its size.
#[test]
fn a_rope_hangs_between_its_ends() {
    let s = block(LONG, WIDE, HIGH);
    let b = shape(&s);
    let mut p = part(&s, &b, &[0, 1]);
    p.loads = vec![Load {
        action: Action::Gravity {
            pull: DVec3::Z * -9810.0,
            density: DENSITY,
        },
        faces: Vec::new(),
    }];
    let run = |p: &BarPart, longer: f64| {
        watched(|w| {
            compute_bars_far(
                std::slice::from_ref(p),
                &[],
                FlatEnds::Clamped,
                &[Some(longer)],
                0.2,
                w,
            )
        })
    };
    let r = run(&p, 0.01).unwrap();
    let rope = r.ropes[0];
    let weight = DENSITY * 1e-12 * 9810.0 * WIDE * HIGH * 1.01 * LONG;
    near("the sag", rope.sag, 0.061451 * LONG, 1e-3);
    // The pull across is 157.42819 / 77.778585 of the weight.
    let across = 2.024056 * weight;
    let end = across.hypot(0.5 * weight);
    near("the pull", rope.pulls[0], end, 1e-3);
    near("the other pull", rope.pulls[1], end, 1e-3);
    near("the weight", r.last.field.reaction.z, weight, 1e-6);

    // Drawn too short it is tight.
    let r = run(&p, -0.001).unwrap();
    let pull = STEEL.young * WIDE * HIGH * (1.0 / 0.999 - 1.0);
    near("the pull of a tight one", r.ropes[0].pulls[0], pull, 1e-4);

    p.loads[0].action = Action::Force(DVec3::Z);
    p.loads[0].faces = vec![plane_face(&s, [200.0, 5.0, HIGH], [0.0, 0.0, 1.0])];
    assert!(run(&p, 0.0).is_err());
}

/// A pile of 1 m in 20 m of water, 5 m of it above, as `kangal_float::pile` has it in closed
/// form: 25229.069 N by the drag at the crest, 18393.008 N by the other a quarter later,
/// 28581.380 N at most, 0.373117 rad after the crest.
#[test]
fn waves_push_a_pile() {
    let s = block(25_000.0, 1000.0, 1000.0);
    let rod = frame::Profile::Rod { diameter: 1000.0 };
    let b = shape(&s).given(rod.section().unwrap(), 0.0, [0.0; 2]);
    let low = usize::from(b.ends[1].x < b.ends[0].x);
    let waves = |crest: Crest| SeaWaves {
        name: "Waves".into(),
        up: DVec3::X,
        along: DVec3::Y,
        level: 20_000.0,
        train: Train {
            deep: 20.0,
            height: 5.0,
            period: 10.0,
            g: 9.80665,
        },
        law: Law {
            density: 1025.0,
            drag: 1.05,
            inertia: 1.2,
        },
        crest,
    };
    let pushed = |crest: Crest| {
        let mut p = part(&s, &b, &[low]);
        let now = waves(crest).settle(std::slice::from_ref(&p)).unwrap();
        p.waves = vec![now.clone()];
        let r = watched(|w| compute_bars(&[p], &[], FlatEnds::Clamped, w)).unwrap();
        let held = r.field.reactions[0];
        near("what holds it", -held.force.y, now.push.y, 1e-6);
        (now, held)
    };
    // The middle of the pile is 500 mm along the wave.
    near(
        "at the crest",
        pushed(Crest::At(500.0)).0.push.y,
        25_229.069,
        1e-4,
    );
    let (now, _) = pushed(Crest::Push);
    near("the largest push", now.push.y, 28_581.380, 1e-4);
    let long = 121_209.844;
    let after = (500.0 - now.crest).rem_euclid(long) / long * 2.0 * PI;
    near("after the crest", after, 0.373117, 1e-3);
    let (now, held) = pushed(Crest::Tip);
    near("the largest moment", now.tips, 327_318.28e3, 1e-4);
    near(
        "the moment that holds it",
        held.moment.length(),
        now.tips,
        2e-3,
    );

    let mut high = waves(Crest::Push);
    high.train.height = 16.0;
    let p = part(&s, &b, &[low]);
    assert!(high.settle(std::slice::from_ref(&p)).is_err());
    // Square bars are known from trials only.
    let b = shape(&s);
    let p = part(&s, &b, &[low]);
    let refused = waves(Crest::Push).settle(&[p]).unwrap_err().to_string();
    assert!(refused.contains("not round"), "{refused}");
}
