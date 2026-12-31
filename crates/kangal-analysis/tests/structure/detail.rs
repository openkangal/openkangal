// SPDX-License-Identifier: AGPL-3.0-or-later
//! A detail driven by a coarse study of the whole (docs/design/details.md).
//! The plate with a hole of radius a = 5 under 100 MPa has 300 MPa at the
//! side of the hole (Kirsch). A ring of it cut at 5 a out of a plate without
//! the hole gives 269.5 by the stress function, its cut 18 % off in stress.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::detail::{Coarse, CutCheck, Detail, Lacking};
use kangal_analysis::structure::*;
use kangal_analysis::{Action, AnalysisError, Hold, Meshed};
use kangal_geom::brep::Solid;
use std::sync::Arc;

/// Half the side of the plate and its thickness.
const HALF: f64 = 50.0;
const THICK: f64 = 2.0;
const PULL: f64 = 100.0;

/// The plate under an even pull along x: even stress in any mesh.
fn whole(plate: &Solid) -> (Structure<'_>, Meshed, StructureResult) {
    let mut s = Structure {
        bodies: vec![body("Plate", plate, STEEL, 12.0)],
        ..Structure::default()
    };
    let slides = vec![
        flat(&s, 0, [-HALF, 0.0, 1.0], [-1.0, 0.0, 0.0]),
        flat(&s, 0, [0.0, -HALF, 1.0], [0.0, -1.0, 0.0]),
        flat(&s, 0, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
    ];
    s.restraints = vec![hold(Hold::Slide, slides)];
    let load = Load::Faces {
        action: Action::Pressure(-PULL),
        faces: vec![flat(&s, 0, [HALF, 0.0, 1.0], [1.0, 0.0, 0.0])],
    };
    let meshed = watched(|w| mesh_structure(&s, w)).unwrap().remove(0);
    let r = watched(|w| compute_structure_on(&s, &[&meshed], &[load], w)).unwrap();
    (s, meshed, r)
}

struct Found {
    peak: f64,
    check: CutCheck,
    lacking: Option<Lacking>,
}

/// The body of `s` whose `cut` moves as the plate does.
fn detail(plate: &Solid, s: &Structure, cut: Vec<BodyFace>) -> Result<Found, AnalysisError> {
    let (_, coarse_mesh, r) = whole(plate);
    let coarse = Coarse {
        solid: plate,
        meshed: &coarse_mesh,
        displacement: &r.field.displacement,
        stress: &r.field.stress,
    };
    let mut s = s.clone();
    let faces: Vec<usize> = cut.iter().map(|f| f.face).collect();
    s.restraints = vec![hold(Hold::Carried, cut)];
    let meshed = watched(|w| mesh_structure(&s, w)).unwrap().remove(0);
    let own = Detail {
        solid: s.bodies[0].solid,
        meshed: &meshed,
        cut: &faces,
    };
    let load = Load::Carried {
        moves: Arc::new(vec![coarse.moves(own)?]),
    };
    let r = watched(|w| compute_structure_on(&s, &[&meshed], &[load], w))?;
    Ok(Found {
        peak: r.field.max_von_mises.value,
        check: coarse.check(own, &r.field, &r.field.reactions)?,
        lacking: coarse.lacking(own)?,
    })
}

/// A ring around the hole, cut at `times` its radius.
fn around_the_hole(times: f64) -> Found {
    let plate = cuboid([-HALF, -HALF, 0.0], [HALF, HALF, THICK]);
    let piece = ring(5.0, 5.0 * times, 0.0, THICK);
    let mut own = body("Ring", &piece, STEEL, 2.5);
    let hole = round_faces(&piece, 5.0);
    own.mesh.local_sizes.extend(hole.iter().map(|f| (*f, 0.7)));
    let s = Structure {
        bodies: vec![own],
        ..Structure::default()
    };
    let cut = round(&s, 0, 5.0 * times);
    detail(&plate, &s, cut).unwrap()
}

fn round_faces(solid: &Solid, radius: f64) -> Vec<usize> {
    crate::common::cylinder_faces(solid, radius)
}

#[test]
fn a_plate_without_the_hole_gives_too_little_and_it_is_said() {
    let at_five = around_the_hole(5.0);
    near("the stress at the hole", at_five.peak, 269.5, 0.025);
    // The ring as a whole is in balance: the forces tell nothing.
    assert!(at_five.check.force.unwrap() < 0.02, "{:?}", at_five.check);
    let apart = at_five.check.stress.unwrap();
    assert!((apart - 0.18).abs() < 0.03, "{apart}");
    let lacking = at_five.lacking.expect("the hole is not in the plate");
    near("the radius of the hole", lacking.size, 5.0, 0.01);
    near("from the hole to the cut", lacking.away, 25.0, 0.01);
}

/// The nearer the cut the worse: 232.6 MPa at three radii.
#[test]
fn a_nearer_cut_is_farther_off() {
    let at_three = around_the_hole(3.0);
    near("the stress at the hole", at_three.peak, 232.6, 0.025);
    let apart = at_three.check.stress.unwrap();
    assert!((apart - 0.42).abs() < 0.06, "{apart}");
}

/// A piece with nothing new in it is the plate again.
#[test]
fn a_piece_of_the_plate_alone_is_the_plate() {
    let plate = cuboid([-HALF, -HALF, 0.0], [HALF, HALF, THICK]);
    let piece = cuboid([-10.0, -15.0, 0.0], [20.0, 15.0, THICK]);
    let s = Structure {
        bodies: vec![body("Piece", &piece, STEEL, 4.0)],
        ..Structure::default()
    };
    let cut = vec![
        flat(&s, 0, [-10.0, 0.0, 1.0], [-1.0, 0.0, 0.0]),
        flat(&s, 0, [20.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        flat(&s, 0, [0.0, -15.0, 1.0], [0.0, -1.0, 0.0]),
        flat(&s, 0, [0.0, 15.0, 1.0], [0.0, 1.0, 0.0]),
    ];
    let found = detail(&plate, &s, cut).unwrap();
    near("the stress", found.peak, PULL, 1e-6);
    let c = found.check;
    for (what, off) in [
        ("force", c.force),
        ("moment", c.moment),
        ("stress", c.stress),
    ] {
        assert!(off.unwrap() < 1e-6, "{what}: {off:?}");
    }
    assert_eq!(found.lacking, None);
}

/// A cut beyond the whole is refused with the place.
#[test]
fn a_cut_outside_the_whole_is_refused() {
    let plate = cuboid([-HALF, -HALF, 0.0], [HALF, HALF, THICK]);
    let piece = cuboid([30.0, -15.0, 0.0], [80.0, 15.0, THICK]);
    let s = Structure {
        bodies: vec![body("Piece", &piece, STEEL, 6.0)],
        ..Structure::default()
    };
    let cut = vec![flat(&s, 0, [80.0, 0.0, 1.0], [1.0, 0.0, 0.0])];
    match detail(&plate, &s, cut) {
        Err(AnalysisError::Condition(why)) => assert!(why.contains("outside the body"), "{why}"),
        other => panic!("{:?}", other.err()),
    }
}

/// Without the motions such a face holds nothing, and it is said.
#[test]
fn a_carried_face_needs_its_motions() {
    let plate = cuboid([-HALF, -HALF, 0.0], [HALF, HALF, THICK]);
    let mut s = Structure {
        bodies: vec![body("Plate", &plate, STEEL, 12.0)],
        ..Structure::default()
    };
    s.restraints = vec![hold(
        Hold::Carried,
        vec![flat(&s, 0, [-HALF, 0.0, 1.0], [-1.0, 0.0, 0.0])],
    )];
    let pull = Load::Gravity {
        pull: DVec3::X * 9_806.65,
    };
    assert!(run(&s, &[pull]).is_err());
}
