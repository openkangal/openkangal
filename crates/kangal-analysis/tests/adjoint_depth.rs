// SPDX-License-Identifier: AGPL-3.0-or-later
//! The force of a support, the stress of a region, the load factor of
//! buckling and joined bodies against parts drawn, meshed and solved with other
//! sizes (docs/design/adjoint.md, "Proof"); faces that move until a part is
//! better (docs/design/improve-shape.md).

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::adjoint::{
    follow, follow_joined, reshape, Aim, Followed, Moved, Reshape as Asked,
};
use kangal_analysis::structure::{
    compute_buckling_on, compute_structure_on, mesh_structure, Body, BodyFace, BucklingCase,
    FaceJoint, Floating, Joint, JointKind, StartGap, Structure,
};
use kangal_analysis::*;
use kangal_field::Sensitivity;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

fn on(hold: Hold, faces: Vec<usize>) -> Restraint {
    Restraint {
        hold,
        faces,
        narrow: Vec::new(),
    }
}

fn load(action: Action, face: usize) -> Load {
    Load {
        action,
        faces: vec![face],
    }
}

/// For 1 mm outward of `faces` of `body`.
fn outward(s: &Sensitivity, body: u32, faces: &[usize]) -> f64 {
    let is = |i: usize| {
        let p = &s.pieces[i];
        p.body == body && faces.contains(&(p.face as usize))
    };
    s.change(|i| f64::from(u8::from(is(i))))
}

/// A column 60 long, 8 wide and as high as said, pressed at its end.
fn column(solid: &Solid) -> StaticCase<'_> {
    let root = plane_face(solid, [0.0; 3], [-1.0, 0.0, 0.0]);
    StaticCase {
        solid,
        material: STEEL,
        mesh: MeshSpec::of_size(2.5),
        restraints: vec![on(Hold::Clamp, vec![root])],
        loads: vec![load(Action::Force(DVec3::X * -1000.0), right_of(solid))],
    }
}

#[test]
fn a_column_buckles_later_when_it_is_higher() {
    let factor = |height: f64| {
        let solid = block(60.0, 8.0, height);
        let case = column(&solid);
        let body = Body {
            name: "column".into(),
            solid: &solid,
            material: STEEL,
            by_place: None,
            density: None,
            expansion: None,
            mesh: case.mesh.clone(),
        };
        let structure = Structure {
            bodies: vec![body],
            restraints: vec![structure::Restraint {
                hold: Hold::Clamp,
                faces: vec![face(0, case.restraints[0].faces[0])],
                narrow: Vec::new(),
            }],
            floating: Floating::Refused,
            ..Structure::default()
        };
        let growing = vec![structure::Load::Faces {
            action: case.loads[0].action,
            faces: vec![face(0, case.loads[0].faces[0])],
        }];
        let asked = BucklingCase {
            growing,
            positive: 1,
            ..BucklingCase::default()
        };
        let found = watched(|w| {
            let meshed = mesh_structure(&structure, w)?;
            compute_buckling_on(&structure, &[&meshed[0]], &asked, w)
        });
        found.unwrap().first().unwrap()
    };
    let solid = block(60.0, 8.0, 4.0);
    let case = column(&solid);
    let s = watched(|w| {
        let meshed = mesh(&solid, &case.mesh, w)?;
        follow(&meshed, &case, None, Followed::LoadFactor(1), w)
    })
    .unwrap();
    // Euler, one end free.
    let euler = std::f64::consts::PI.powi(2) * STEEL.young * 8.0 * 64.0 / 12.0 / 120f64.powi(2);
    assert!(
        (s.value / (euler / 1000.0) - 1.0).abs() < 0.03,
        "{}",
        s.value
    );
    let top = plane_face(&solid, [0.0, 0.0, 4.0], [0.0, 0.0, 1.0]);
    let told = outward(&s, 0, &[top]);
    assert!((told * 4.0 / s.value / 3.0 - 1.0).abs() < 0.05, "{told}");
    for h in [0.4, 0.2, 0.1] {
        let seen = (factor(4.0 + h) - factor(4.0 - h)) / (2.0 * h);
        assert!((told / seen - 1.0).abs() < 0.04, "{told} for {seen} at {h}");
    }
}

/// A bar held at its left end and along its length at the right one, pulled
/// along by its own weight.
fn hanging(solid: &Solid) -> StaticCase<'_> {
    let left = plane_face(solid, [0.0; 3], [-1.0, 0.0, 0.0]);
    let sides = [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];
    let sides = sides.map(|n| plane_face(solid, [0.0; 3], n));
    StaticCase {
        solid,
        material: STEEL,
        mesh: MeshSpec::of_size(3.0),
        restraints: vec![
            on(Hold::Clamp, vec![left]),
            on(Hold::Slide, sides.into()),
            on(
                Hold::Directions {
                    axes: Axes::Part,
                    values: [Some(0.0), None, None],
                },
                vec![right_of(solid)],
            ),
        ],
        loads: vec![Load {
            action: Action::Gravity {
                pull: DVec3::X * 1e7,
                density: 7850.0,
            },
            faces: Vec::new(),
        }],
    }
}

/// How much of the weight goes to the right end.
#[test]
fn the_force_of_a_support_follows_the_length() {
    let what = Followed::Reaction {
        at: Some(DVec3::new(60.0, 1.0, 1.0)),
        way: DVec3::X,
    };
    let of = |long: f64| {
        let solid = block(long, 8.0, 6.0);
        let own = hanging(&solid);
        let s = watched(|w| {
            let meshed = mesh(&solid, &own.mesh, w)?;
            follow(&meshed, &own, None, what, w)
        });
        (s.unwrap(), solid)
    };
    let (s, solid) = of(60.0);
    // Half of the weight, on the part against it.
    let weight = 7850.0 * 1e-9 * 60.0 * 48.0 * 1e4;
    assert!(
        (s.value / (-0.5 * weight) - 1.0).abs() < 0.02,
        "{} {weight}",
        s.value
    );
    // Its height.
    let top = plane_face(&solid, [0.0, 0.0, 6.0], [0.0, 0.0, 1.0]);
    let told = outward(&s, 0, &[top]);
    assert!((told * 6.0 / s.value - 1.0).abs() < 0.02, "{told}");
    for h in [0.6, 0.3, 0.15] {
        let at = |h: f64| {
            let solid = block(60.0, 8.0, 6.0 + h);
            let own = hanging(&solid);
            let r = watched(|w| compute(&own, w)).unwrap();
            // The sides that slide hold the edges of the end too, but not along
            // the bar.
            assert!(r.reactions[1].force.x.abs() < 1e-6 * weight);
            let force = r.reactions[2].force.x;
            let half = -0.5 * weight * (6.0 + h) / 6.0;
            assert!((force / half - 1.0).abs() < 0.02, "{force} for {half}");
            force
        };
        let seen = (at(h) - at(-h)) / (2.0 * h);
        assert!((told / seen - 1.0).abs() < 0.03, "{told} for {seen}");
    }
}

fn right_of(solid: &Solid) -> usize {
    plane_face(solid, [60.0, 0.0, 0.0], [1.0, 0.0, 0.0])
}

fn face(body: usize, face: usize) -> BodyFace {
    BodyFace { body, face }
}

/// A short block of steel held at one end with a bar of aluminium joined to
/// its other end, bent down.
fn joined<'a>(
    solids: &'a [Solid; 2],
    behaviour: FaceJoint,
    force: DVec3,
) -> (Structure<'a>, Vec<structure::Load>) {
    let body = |name: &str, solid: &'a Solid, young: f64| Body {
        name: name.into(),
        solid,
        material: Material { young, ..STEEL },
        by_place: None,
        density: None,
        expansion: None,
        mesh: MeshSpec::of_size(3.0),
    };
    let at = |k: usize, x: f64, n: f64| plane_face(&solids[k], [x, 0.0, 0.0], [n, 0.0, 0.0]);
    let structure = Structure {
        bodies: vec![
            body("root", &solids[0], 210_000.0),
            body("bar", &solids[1], 70_000.0),
        ],
        joints: vec![Joint {
            name: "Joined.1".into(),
            kind: JointKind::Faces {
                first: vec![face(0, at(0, 20.0, 1.0))],
                second: vec![face(1, at(1, 20.0, -1.0))],
                behaviour,
                start: StartGap::Closed,
                reach: None,
            },
        }],
        restraints: vec![structure::Restraint {
            hold: Hold::Clamp,
            faces: vec![face(0, at(0, 0.0, -1.0))],
            narrow: Vec::new(),
        }],
        ..Structure::default()
    };
    let loads = vec![structure::Load::Faces {
        action: Action::Force(force),
        faces: vec![face(1, at(1, 70.0, 1.0))],
    }];
    (structure, loads)
}

fn two(height: f64) -> [Solid; 2] {
    let frame = Frame::new(DVec3::X * 20.0, DVec3::Z, DVec3::X).unwrap();
    let bar = kangal_geom::primitive::make_box(&frame, 50.0, 8.0, height).unwrap();
    [block(20.0, 8.0, 6.0), bar]
}

#[test]
fn a_joined_bar_follows_its_own_height() {
    let force = DVec3::new(0.0, 0.0, -60.0);
    let solids = two(6.0);
    for behaviour in [FaceJoint::Bonded, FaceJoint::Rough] {
        // Pressed together, so that what may part does not.
        let force = match behaviour {
            FaceJoint::Bonded => force,
            _ => DVec3::new(-9000.0, 0.0, -20.0),
        };
        let of = |solids: &[Solid; 2], what| {
            let (s, loads) = joined(solids, behaviour, force);
            watched(|w| {
                let meshed = mesh_structure(&s, w)?;
                let on: Vec<&Meshed> = meshed.iter().collect();
                follow_joined(&s, &on, &loads, what, w)
            })
        };
        let value = |solids: &[Solid; 2]| {
            let (s, loads) = joined(solids, behaviour, force);
            let r = watched(|w| {
                let meshed = mesh_structure(&s, w)?;
                let on: Vec<&Meshed> = meshed.iter().collect();
                compute_structure_on(&s, &on, &loads, w)
            });
            let r = r.unwrap().field;
            [r.max_displacement.value, 2.0 * r.energy]
        };
        let now = value(&solids);
        let top = plane_face(&solids[1], [20.0, 0.0, 6.0], [0.0, 0.0, 1.0]);
        let low = plane_face(&solids[1], [20.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
        for (k, what) in [Followed::Displacement(None), Followed::Compliance]
            .into_iter()
            .enumerate()
        {
            let s = of(&solids, what).unwrap();
            assert!((s.value / now[k] - 1.0).abs() < 0.02, "{} {now:?}", s.value);
            assert_eq!(s.held.len(), 3);
            if behaviour != FaceJoint::Bonded {
                assert!(!s.remarks.is_empty());
                continue;
            }
            let told = outward(&s, 1, &[top]);
            if k == 0 {
                // By hand: the bar bends by `F l³ / 3 E I`, and shears a little.
                let bent = 60.0 * 50f64.powi(3) / (3.0 * 70_000.0 * 8.0 * 18.0);
                let shorn = 1.2 * 60.0 * 50.0 / (70_000.0 / 2.6 * 48.0);
                let hand = -(3.0 * bent + shorn) / 6.0;
                assert!((told / hand - 1.0).abs() < 0.06, "{told} by hand {hand}");
            }
            // The other side does the same.
            assert!((outward(&s, 1, &[low]) / told - 1.0).abs() < 0.15);
            for h in [0.6, 0.4, 0.2] {
                let [more, less] = [h, -h].map(|h| value(&two(6.0 + h))[k]);
                let seen = (more - less) / (2.0 * h);
                assert!((told / seen - 1.0).abs() < 0.06, "{told} for {seen} at {h}");
            }
        }
        // The largest stress, told as an estimate at least.
        let s = of(&solids, Followed::Stress).unwrap();
        assert!(s.value > 0.0 && s.is_sound());
    }
}

/// Faces that open under the load are refused, not guessed.
#[test]
fn a_joint_that_opens_is_refused() {
    let solids = two(6.0);
    let bent = DVec3::new(-200.0, 0.0, -200.0);
    let (s, loads) = joined(&solids, FaceJoint::Rough, bent);
    let told = watched(|w| {
        let meshed = mesh_structure(&s, w)?;
        let on: Vec<&Meshed> = meshed.iter().collect();
        follow_joined(&s, &on, &loads, Followed::Compliance, w)
    });
    assert!(told.is_err());
}

/// A quarter of a strip with a round hole, pulled at its end.
fn strip() -> Solid {
    let through = Frame::new(DVec3::new(0.0, 0.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let hole = kangal_geom::primitive::make_cylinder(&through, 4.0, 6.0).unwrap();
    subtract(&block(30.0, 14.0, 3.0), &hole)
}

fn pulled(solid: &Solid) -> StaticCase<'_> {
    let held = [
        plane_face(solid, [0.0, 5.0, 0.0], [-1.0, 0.0, 0.0]),
        plane_face(solid, [5.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        plane_face(solid, [5.0, 5.0, 0.0], [0.0, 0.0, -1.0]),
    ];
    let mut mesh = MeshSpec::of_size(3.0);
    let wall = cylinder_faces(solid, 4.0).into_iter();
    mesh.local_sizes = wall.map(|f| (f, 0.8)).collect();
    StaticCase {
        solid,
        material: STEEL,
        mesh,
        restraints: held.map(|f| on(Hold::Slide, vec![f])).into(),
        loads: vec![load(Action::Force(DVec3::X * 4200.0), right(solid))],
    }
}

fn right(solid: &Solid) -> usize {
    plane_face(solid, [30.0, 0.0, 0.0], [1.0, 0.0, 0.0])
}

fn improved(case: &StaticCase, asked: &Asked) -> Moved {
    watched(|w| {
        let meshed = mesh(case.solid, &case.mesh, w)?;
        reshape(&meshed, case, asked, w)
    })
    .unwrap()
}

/// What the finished mesh gives when it is computed by itself.
fn computed(moved: &Moved, case: &StaticCase) -> StaticResult {
    watched(|w| compute_on(&moved.meshed, case, w)).unwrap()
}

/// The even stress of 100 MPa rises to `1 + 2 b / a` times that at a hole as long
/// as `2 a` along the pull and as wide as `2 b` (Inglis 1913): the long axis has to
/// lie along it. An ellipse with the area of the round hole and 2 mm longer at
/// each end has 1.89 for 3; in the narrow strip that is 205 MPa for 334, by a plane
/// computation apart. Judged by the largest node the steps ended at 276 with
/// only the place across the pull flattened.
#[test]
fn a_hole_grows_long_and_its_stress_falls_at_the_same_mass() {
    let solid = strip();
    let case = pulled(&solid);
    let wall: Vec<u32> = cylinder_faces(&solid, 4.0)
        .iter()
        .map(|f| *f as u32)
        .collect();
    let asked = Asked {
        what: Followed::Stress,
        aim: Aim::Smaller { volume: 1.0 },
        faces: &wall,
        share: &|_| 1.0,
        reach: [2.0, 2.0],
        wall: 1.0,
        radius: 2.0,
        steps: 40,
    };
    let moved = improved(&case, &asked);
    let (first, last) = (moved.first(), moved.last());
    assert!(last.value < 0.72 * first.value);
    assert!(last.volume <= 1.0011 * first.volume);
    let again = computed(&moved, &case);
    assert!((again.max_von_mises.value / last.value - 1.0).abs() < 1e-6);
    // Longer along the pull, narrower across it.
    let near = |along: DVec3| {
        let all = moved.skin.iter().flat_map(|(at, way)| at.iter().zip(way));
        let on = all.filter(|(p, _)| p.truncate().normalize().dot(along.truncate()) > 0.99);
        let ways: Vec<f64> = on.map(|(_, w)| *w).collect();
        ways.iter().sum::<f64>() / ways.len() as f64
    };
    // Outward of the part is into the hole.
    assert!(near(DVec3::X) < -0.2 && near(DVec3::Y) > 0.4);
    // Every step that was kept is better than the one before it.
    let kept: Vec<f64> = (moved.rounds.iter().filter(|r| r.kept))
        .map(|r| r.smooth)
        .collect();
    assert!(kept.windows(2).all(|w| w[1] < w[0]));
    // Of these the one with the lowest stress is given.
    let kept = moved.rounds.iter().filter(|r| r.kept);
    assert!(kept.fold(f64::INFINITY, |m, r| m.min(r.value)) == last.value);
}

/// A bent bar that is as stiff as before and lighter; no place gets thinner
/// than is allowed, and its ends stay.
#[test]
fn a_bent_bar_gets_lighter_and_stays_as_stiff() {
    let solid = block(60.0, 8.0, 8.0);
    let root = plane_face(&solid, [0.0; 3], [-1.0, 0.0, 0.0]);
    let end = plane_face(&solid, [60.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let top = plane_face(&solid, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]) as u32;
    let case = StaticCase {
        solid: &solid,
        material: STEEL,
        mesh: MeshSpec::of_size(3.0),
        restraints: vec![on(Hold::Clamp, vec![root])],
        loads: vec![load(Action::Force(DVec3::Z * -200.0), end)],
    };
    let asked = |wall: f64| Asked {
        what: Followed::Compliance,
        aim: Aim::Lighter { most: None },
        faces: &[],
        share: &|_| 1.0,
        reach: [5.0, 3.0],
        wall,
        radius: 6.0,
        steps: 15,
    };
    let moved = improved(
        &case,
        &Asked {
            faces: &[top],
            ..asked(5.0)
        },
    );
    let (first, last) = (moved.first(), moved.last());
    assert!(last.volume < 0.95 * first.volume);
    assert!(last.value <= 1.0011 * first.value);
    let again = 2.0 * computed(&moved, &case).energy;
    assert!((again / last.value - 1.0).abs() < 1e-6);
    let ways = moved.skin.iter().flat_map(|(_, way)| way);
    let thinnest = ways.fold(8.0f64, |m, w| m.min(8.0 + w));
    assert!(thinnest >= 5.0 - 1e-6, "{thinnest}");
    // A face that is held cannot be one that moves.
    let bad = Asked {
        faces: &[root as u32],
        ..asked(5.0)
    };
    let refused = watched(|w| {
        let meshed = mesh(&solid, &case.mesh, w)?;
        reshape(&meshed, &case, &bad, w)
    });
    assert!(matches!(refused, Err(AnalysisError::Condition(_))));
}
