// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of welds as joints along a line. Design:
//! `docs/design/mesh-connections.md`, "Seams".

use super::test_parts::{block, close, SOFT};
use super::vec3::{add_scaled, cross, sub, V3};
use super::*;
use crate::Problem;

const LEG: f64 = 2.0;

/// A plate standing on another one, with a fillet on either side of its
/// foot; `force` acts on its upper end.
fn standing(force: V3, longest: f64) -> (Model, Vec<WeldParts>, Vec<SeamPiece>) {
    let mut model = Model::default();
    let plate = block([-10.0, 0.0, -3.0], [10.0, 30.0, 0.0], [8, 10, 2], true);
    let mut problem = Problem::new(SOFT);
    problem.restrain_set(&plate, "z0", [true; 3], 0.0).unwrap();
    model.body("Plate", plate, problem);
    let web = block([-1.5, 0.0, 0.0], [1.5, 30.0, 20.0], [2, 10, 7], true);
    let mut problem = Problem::new(SOFT);
    problem.force_on_side_set(&web, "z1", force).unwrap();
    model.body("Web", web, problem);
    let (mut parts, mut all) = (Vec::new(), Vec::new());
    for (x, side, face) in [(-1.5, -1.0, "x0"), (1.5, 1.0, "x1")] {
        let path = [[x, 0.0, 0.0], [x, 30.0, 0.0]];
        let out = |_| [0.0, 0.0, 1.0];
        let lift = |_| [side * 0.25 * LEG, 0.0, 0.25 * LEG];
        let pieces = seam_pieces(&path, longest, out, lift);
        let seam = Seam {
            name: format!("Weld {face}"),
            faces: [FaceRef::new(0, "z1"), FaceRef::new(1, face)],
            throat: LEG / 2f64.sqrt(),
            height: LEG / 2f64.sqrt(),
            width: 1.2 * LEG,
            material: SOFT,
            pieces: pieces.clone(),
        };
        parts.push(model.add_seam(&seam).unwrap());
        all.extend(pieces);
    }
    (model, parts, all)
}

/// Force and moment of the load pass through both seams together, however
/// they are cut.
#[test]
fn two_seams_carry_the_whole_load() {
    let force = [6.0, 20.0, 15.0];
    for longest in [3.0, 8.0] {
        let (model, parts, pieces) = standing(force, longest);
        let r = model.solve().unwrap();
        let count: usize = parts.iter().map(|p| p.joints.len()).sum();
        assert_eq!((count, r.joints.len()), (pieces.len(), pieces.len()));
        let (mut sum, mut about) = ([0.0; 3], [0.0; 3]);
        for ((joint, got), piece) in model.joints.iter().zip(&r.joints).zip(&pieces) {
            let (line, _) = piece_forces(joint, got, piece.length);
            let own = line.map(|f| f * piece.length);
            sum = add_scaled(sum, 1.0, own);
            about = add_scaled(about, 1.0, cross(piece.at, own));
            for (axis, m) in joint.axes.iter().zip(&got.force[3..]) {
                about = add_scaled(about, *m, *axis);
            }
        }
        close(sum, force, 1e-6);
        close(about, cross([0.0, 15.0, 20.0], force), 1e-5);
    }
}

/// Pulled straight up both seams carry the same, evenly but near the ends.
#[test]
fn a_straight_pull_spreads_along_the_seams() {
    let (model, _, pieces) = standing([0.0, 0.0, 30.0], 3.0);
    let r = model.solve().unwrap();
    let up = |i: usize| r.joints[i].force[2] / pieces[i].length;
    let half = pieces.len() / 2;
    for i in 0..half {
        assert!(
            (up(i) - up(half + i)).abs() < 0.02,
            "{} {}",
            up(i),
            up(half + i)
        );
    }
    let middle = up(half / 2);
    assert!((middle - 0.5).abs() < 0.05, "{middle}");
}

/// Two sheets with a spot weld: the shear and the pull of the load arrive.
#[test]
fn a_spot_weld_carries_shear_and_pull() {
    let mut model = Model::default();
    let lower = block([-10.0, -10.0, -1.0], [10.0, 10.0, 0.0], [8, 8, 1], true);
    let mut problem = Problem::new(SOFT);
    problem.restrain_set(&lower, "x0", [true; 3], 0.0).unwrap();
    model.body("Lower", lower, problem);
    let upper = block([-5.0, -10.0, 0.0], [15.0, 10.0, 1.0], [8, 8, 1], true);
    let load = [4.0, 0.0, 0.5];
    let mut problem = Problem::new(SOFT);
    problem.force_on_side_set(&upper, "x1", load).unwrap();
    model.body("Upper", upper, problem);
    let spot = SpotWeld {
        name: "Spot".into(),
        faces: [FaceRef::new(0, "z1"), FaceRef::new(1, "z0")],
        at: [5.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        diameter: 5.0,
        height: 1.0,
        material: SOFT,
    };
    let parts = model.add_spot(&spot).unwrap();
    assert_eq!((parts.joints, parts.links), (0..1, 0..2));
    let r = model.solve().unwrap();
    let (axes, got) = (model.joints[0].axes, r.joints[0].force);
    let force = (0..3).fold([0.0; 3], |s, k| add_scaled(s, got[k], axes[k]));
    close(force, load, 1e-7);
    let arm = sub([15.0, 0.0, 0.5], spot.at);
    let moment = (0..3).fold([0.0; 3], |s, k| add_scaled(s, got[3 + k], axes[k]));
    close(moment, cross(arm, load), 1e-6);
}

#[test]
fn a_seam_beside_the_faces_is_refused() {
    let (mut model, _, mut pieces) = standing([0.0; 3], 30.0);
    pieces.iter_mut().for_each(|p| p.at[2] = 40.0);
    let seam = Seam {
        name: "Away".into(),
        faces: [FaceRef::new(0, "z1"), FaceRef::new(1, "x0")],
        throat: 1.0,
        height: 1.0,
        width: 2.0,
        material: SOFT,
        pieces,
    };
    assert!(matches!(
        model.add_seam(&seam),
        Err(CouplingError::NotTouching(_))
    ));
}
