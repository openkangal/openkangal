// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the adjoint says of a bar against closed forms and against bars that
//! were drawn, meshed and solved with another height, and what it refuses
//! (docs/design/adjoint.md, "Proof").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::adjoint::{follow, Followed};
use kangal_analysis::*;
use kangal_field::Sensitivity;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};
/// Length, width, height.
const BAR: [f64; 3] = [60.0, 8.0, 6.0];

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

fn bar(height: f64) -> Solid {
    block(BAR[0], BAR[1], height)
}

fn on(hold: Hold, face: usize) -> Restraint {
    Restraint {
        hold,
        faces: vec![face],
        narrow: Vec::new(),
    }
}

/// `height` of the bar is on the solid; the force is on its end.
fn case(solid: &Solid, force: DVec3, clamped: bool) -> StaticCase<'_> {
    let near = |n: [f64; 3]| plane_face(solid, [0.0; 3], n);
    let root = near([-1.0, 0.0, 0.0]);
    let restraints = match clamped {
        true => vec![on(Hold::Clamp, root)],
        false => [root, near([0.0, -1.0, 0.0]), near([0.0, 0.0, -1.0])]
            .map(|f| on(Hold::Slide, f))
            .into(),
    };
    StaticCase {
        solid,
        material: STEEL,
        mesh: MeshSpec::of_size(3.0),
        restraints,
        loads: vec![Load {
            action: Action::Force(force),
            faces: vec![end(solid)],
        }],
    }
}

fn end(solid: &Solid) -> usize {
    plane_face(solid, [BAR[0], 0.0, 0.0], [1.0, 0.0, 0.0])
}

fn followed(case: &StaticCase, what: Followed) -> Result<Sensitivity, AnalysisError> {
    watched(|w| {
        let meshed = mesh(case.solid, &case.mesh, w)?;
        follow(&meshed, case, None, what, w)
    })
}

fn top_stress(case: &StaticCase) -> f64 {
    watched(|w| compute(case, w)).unwrap().max_von_mises.value
}

/// For 1 mm more height.
fn with_height(s: &Sensitivity, solid: &Solid, height: f64) -> f64 {
    let top = plane_face(solid, [0.0, 0.0, height], [0.0, 0.0, 1.0]) as u32;
    s.change(|i| f64::from(u8::from(s.pieces[i].face == top)))
}

#[test]
fn a_bent_bar_follows_its_height() {
    let force = DVec3::new(0.0, 0.0, -100.0);
    let solid = bar(BAR[2]);
    let own = case(&solid, force, true);
    let result = watched(|w| compute(&own, w)).unwrap();
    let down = followed(&own, Followed::Displacement(None)).unwrap();
    assert!((down.value / result.max_displacement.value - 1.0).abs() < 1e-9);
    let work = followed(&own, Followed::Compliance).unwrap();
    assert!((work.value / (2.0 * result.energy) - 1.0).abs() < 1e-9);
    // Bars drawn a little higher and lower.
    for h in [0.6, 0.3, 0.15] {
        let [more, less] = [h, -h].map(|h| {
            let solid = bar(BAR[2] + h);
            let r = watched(|w| compute(&case(&solid, force, true), w)).unwrap();
            [r.max_displacement.value, 2.0 * r.energy]
        });
        for (k, s) in [&down, &work].into_iter().enumerate() {
            let seen = (more[k] - less[k]) / (2.0 * h);
            let told = with_height(s, &solid, BAR[2]);
            assert!((told / seen - 1.0).abs() < 0.05, "{told} for {seen} at {h}");
        }
    }
    // The third power of the height, by beam theory.
    let told = with_height(&down, &solid, BAR[2]) / down.value;
    assert!((told * BAR[2] / -3.0 - 1.0).abs() < 0.05, "{told}");
    assert_eq!(down.held.len(), 1);
}

#[test]
fn an_even_stress_falls_with_the_area() {
    let solid = bar(BAR[2]);
    let own = case(&solid, DVec3::X * 4800.0, false);
    let s = followed(&own, Followed::Stress).unwrap();
    assert!((s.value - 100.0).abs() < 1e-3, "{}", s.value);
    let told = with_height(&s, &solid, BAR[2]);
    assert!((told + 100.0 / BAR[2]).abs() < 0.05, "{told}");
    // Bars drawn higher and lower: off by the square of the step.
    for h in [0.6, 0.3, 0.15] {
        let [more, less] = [h, -h].map(|h| {
            let solid = bar(BAR[2] + h);
            top_stress(&case(&solid, DVec3::X * 4800.0, false))
        });
        let seen = (more - less) / (2.0 * h);
        let room = 0.01 + (h / BAR[2]).powi(2);
        assert!(
            (told / seen - 1.0).abs() < 1.1 * room,
            "{told} for {seen} at {h}"
        );
    }
}

/// The largest stress of a bent bar goes with one over the square of its
/// height, and is at one end only.
#[test]
fn a_stress_in_bending_follows_the_height() {
    let force = DVec3::new(0.0, 0.0, -100.0);
    let solid = bar(BAR[2]);
    let s = followed(&case(&solid, force, true), Followed::Stress).unwrap();
    let told = with_height(&s, &solid, BAR[2]);
    assert!(
        (told * BAR[2] / s.value / -2.0 - 1.0).abs() < 0.05,
        "{told}"
    );
    // The largest one jumps with the mesh, so a wide step.
    let h = 0.6;
    let [more, less] = [h, -h].map(|h| top_stress(&case(&bar(BAR[2] + h), force, true)));
    let seen = (more - less) / (2.0 * h);
    assert!((told / seen - 1.0).abs() < 0.25, "{told} for {seen}");
}

#[test]
fn a_place_can_be_named() {
    let solid = bar(BAR[2]);
    let own = case(&solid, DVec3::X * 4800.0, false);
    let of = |at: f64| Followed::Displacement(Some(DVec3::new(at, 0.0, 0.0)));
    let s = followed(&own, of(BAR[0])).unwrap();
    // Held along the other ways there: F l / (E A).
    let long = 100.0 / STEEL.young * BAR[0];
    assert!((s.value / long - 1.0).abs() < 1e-3, "{}", s.value);
    // A longer bar goes farther, but the force on it stays.
    let end = end(&solid) as u32;
    let told = s.change(|i| f64::from(u8::from(s.pieces[i].face == end)));
    assert!((told / (long / BAR[0]) - 1.0).abs() < 0.01, "{told}");
    // What is held does not move, so nothing can be said of it.
    let still = followed(&own, of(0.0));
    assert!(matches!(still, Err(AnalysisError::Condition(_))));
}

#[test]
fn what_is_not_followed_is_refused_in_words() {
    let solid = bar(BAR[2]);
    let mut own = case(&solid, DVec3::X, true);
    own.loads[0].action = Action::Remote {
        force: DVec3::ZERO,
        moment: DVec3::X,
        at: None,
        follows: false,
    };
    let refused = |case: &StaticCase| match followed(case, Followed::Compliance) {
        Err(AnalysisError::Condition(why)) => why,
        other => panic!("{other:?}"),
    };
    assert!(refused(&own).contains("moment"));
    let mut own = case(&solid, DVec3::X, true);
    own.restraints[0].hold = Hold::Elastic {
        across: 10.0,
        along: 10.0,
    };
    assert!(refused(&own).contains("elastic"));
    // The other sides hold what a face that only presses lets go.
    let mut own = case(&solid, DVec3::X, false);
    own.restraints[0].hold = Hold::Resting {
        across: None,
        along: 0.0,
    };
    assert!(refused(&own).contains("only presses"));
}

/// A quarter of a strip with a round hole, 4 thick: half as wide, pulled at
/// its end by 100 MPa where it is 10 wide.
fn strip(wide: f64, hole: f64) -> Solid {
    let through = Frame::new(DVec3::new(0.0, 0.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let hole = kangal_geom::primitive::make_cylinder(&through, hole, 6.0).unwrap();
    subtract(&block(40.0, wide, 4.0), &hole)
}

fn pulled(solid: &Solid, hole: f64) -> StaticCase<'_> {
    let near = |n: [f64; 3], p: [f64; 3]| plane_face(solid, p, n);
    let held = [
        near([-1.0, 0.0, 0.0], [0.0, hole + 1.0, 0.0]),
        near([0.0, -1.0, 0.0], [hole + 1.0, 0.0, 0.0]),
        near([0.0, 0.0, -1.0], [hole + 1.0, hole + 1.0, 0.0]),
    ];
    let mut mesh = MeshSpec::of_size(3.0);
    let wall = cylinder_faces(solid, hole).into_iter();
    mesh.local_sizes = wall.map(|f| (f, hole / 6.0)).collect();
    StaticCase {
        solid,
        material: STEEL,
        mesh,
        restraints: held.map(|f| on(Hold::Slide, f)).into(),
        loads: vec![Load {
            action: Action::Force(DVec3::X * 4000.0),
            faces: vec![plane_face(solid, [40.0, 0.0, 0.0], [1.0, 0.0, 0.0])],
        }],
    }
}

/// The largest stress of the strip by Heywood's formula for a hole in a strip
/// of finite width.
fn by_hand(wide: f64, hole: f64) -> f64 {
    let rest = 1.0 - hole / wide;
    let factor = 2.0 + 0.284 * rest - 0.6 * rest.powi(2) + 1.32 * rest.powi(3);
    factor * 1000.0 / (wide - hole)
}

/// The stress at a hole, against strips drawn wider and narrower and with a
/// larger and a smaller hole. The largest stress of a new mesh is off by about
/// 1 %, so the steps are wide.
#[test]
fn the_stress_at_a_hole_follows_hole_and_width() {
    const WIDE: f64 = 10.0;
    const HOLE: f64 = 4.0;
    let top = |wide: f64, hole: f64| top_stress(&pulled(&strip(wide, hole), hole));
    let solid = strip(WIDE, HOLE);
    let s = followed(&pulled(&solid, HOLE), Followed::Stress).unwrap();
    assert!((s.value / by_hand(WIDE, HOLE) - 1.0).abs() < 0.03);
    assert!(
        s.remarks[0].contains("the amount as close"),
        "{:?}",
        s.remarks
    );
    let of = |faces: &[usize]| {
        s.change(|i| f64::from(u8::from(faces.contains(&(s.pieces[i].face as usize)))))
    };
    let side = plane_face(&solid, [40.0, WIDE, 0.0], [0.0, 1.0, 0.0]);
    let by_width = of(&[side]);
    // A larger hole moves its wall into the part.
    let by_hole = -of(&cylinder_faces(&solid, HOLE));
    for h in [0.8, 0.6, 0.4] {
        let slope = |more: f64, less: f64| (more - less) / (2.0 * h);
        let seen = slope(top(WIDE, HOLE + h), top(WIDE, HOLE - h));
        assert!(
            (by_hole / seen - 1.0).abs() < 0.15,
            "{by_hole} for {seen} at {h}"
        );
        let seen = slope(top(WIDE + h, HOLE), top(WIDE - h, HOLE));
        assert!(
            (by_width / seen - 1.0).abs() < 0.15,
            "{by_width} for {seen} at {h}"
        );
    }
    let h = 1e-3;
    let exact = (by_hand(WIDE, HOLE + h) - by_hand(WIDE, HOLE - h)) / (2.0 * h);
    assert!((by_hole / exact - 1.0).abs() < 0.1, "{by_hole} for {exact}");
    let exact = (by_hand(WIDE + h, HOLE) - by_hand(WIDE - h, HOLE)) / (2.0 * h);
    assert!(
        (by_width / exact - 1.0).abs() < 0.05,
        "{by_width} for {exact}"
    );
}
