// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs whose elements are put right on the way against closed forms and
//! against the same runs without it.

use super::super::test_parts::*;
use super::super::{Beyond, Ending, Hardening, Law, Outcome, Study};
use super::{PutRight, Why};
use kangal_field::generate::Cell;
use kangal_field::Mesh;

const SIZE: [f64; 3] = [10.0, 10.0, 15.0];

/// A block whose inner nodes stand out of line; its skin is straight.
fn crooked(cell: Cell, cells: [usize; 3], parabolic: bool) -> Mesh {
    of_cells(
        SIZE,
        cells,
        parabolic,
        |_| cell,
        |[x, y, z]| {
            let [a, b, c] = SIZE;
            let inside = 64.0 * x * (a - x) * y * (b - y) * z * (c - z) / (a * b * c).powi(2);
            [x + 1.2 * inside, y - 0.8 * inside, z + 1.5 * inside]
        },
    )
}

/// `200 + 200 (1 - exp(-p))`, in short straight pieces.
fn flow(p: f64) -> f64 {
    200.0 + 200.0 * (1.0 - (-p).exp())
}

fn soft() -> Law {
    let points = (0..=400).map(|i| 0.01 * f64::from(i));
    let points = points.map(|p| [p, flow(p)]).collect();
    metal(Hardening::table(points, Beyond::Hold))
}

/// The block on three planes it slides on, its top moved by `by`; `sticks`: the
/// top keeps its width.
fn pressed(mesh: &Mesh, law: Law, (by, sticks): (f64, bool), how: Option<PutRight>) -> Outcome {
    let mut problem = empty();
    for (set, dof) in [("x0", 0), ("y0", 1), ("z0", 2)] {
        hold(&mut problem, mesh, set, dof, 0.0);
    }
    hold(&mut problem, mesh, "z1", 2, by);
    if sticks {
        hold(&mut problem, mesh, "z1", 0, 0.0);
        hold(&mut problem, mesh, "z1", 1, 0.0);
    }
    let model = one(mesh.clone(), problem);
    let study = Study {
        large: true,
        puts_right: how,
        ..Study::new(&model, vec![law])
    };
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    out
}

/// The force on the top at the end.
fn force(out: &Outcome) -> f64 {
    let last = &out.kept.last().unwrap().bodies[0];
    let top = out.meshes[0].node_sets["z1"].iter();
    top.map(|&n| last.reaction[3 * n as usize + 2]).sum()
}

fn often() -> PutRight {
    PutRight {
        gained: 0.1,
        steps: 1,
        ..PutRight::default()
    }
}

/// Pressed to 60 % without friction: every place is strained alike, so the
/// force is the curve times the area, however often elements are put right.
#[test]
fn a_block_pressed_without_friction_keeps_its_closed_force() {
    let by = -0.4 * SIZE[2];
    for (cell, parabolic) in [
        (Cell::Brick, false),
        (Cell::Tets, false),
        (Cell::Tets, true),
    ] {
        let mesh = crooked(cell, [3; 3], parabolic);
        let out = pressed(&mesh, soft(), (by, false), Some(often()));
        assert!(!out.righted.is_empty());
        let strain = -(0.6f64.ln());
        // The elastic part is a thousandth of it.
        let stress = flow(strain - flow(strain) / YOUNG);
        let area = SIZE[0] * SIZE[1] / 0.6;
        close(-force(&out), stress * area, 0.003, "the force");
        for r in &out.righted {
            assert!(r.nodes > 0 && r.worst[1] >= r.worst[0], "{r:?}");
            assert!(r.left < 0.01, "{r:?}");
            close(r.strain[1], r.strain[0], 1e-3, "the strain carried");
        }
        // Steps are counted over the whole stage.
        let parts: Vec<f64> = out.history.iter().map(|h| h.at.part).collect();
        assert!(parts.windows(2).all(|w| w[1] >= w[0]), "{parts:?}");
        assert_eq!(parts.last(), Some(&1.0));
    }
}

/// Rubber: all its strain is elastic and nothing of it is lost.
#[test]
fn rubber_put_right_answers_as_before() {
    let mesh = crooked(Cell::Brick, [3; 3], false);
    let how = PutRight {
        worst: 0.95,
        steps: 1,
        ..PutRight::default()
    };
    let of = |how| pressed(&mesh, Law::neo_hooke(1.0, 200.0), (SIZE[2], false), how);
    let (plain, right) = (of(None), of(Some(how)));
    assert!(matches!(right.righted[0].why, Why::Shape(w) if w < 0.95));
    close(force(&right), force(&plain), 2e-4, "the force");
}

/// With ends that hold, places are strained unlike. Forces of runs with and
/// without new meshes that were worked out apart from this program agree
/// within 2.5 % up to 40 %; here 5 % are allowed, and 1 % for what is carried.
#[test]
fn a_block_pressed_between_holding_ends_needs_the_same_force() {
    let mesh = crooked(Cell::Brick, [4, 4, 5], false);
    let by = (-0.3 * SIZE[2], true);
    let plain = pressed(&mesh, soft(), by, None);
    let right = pressed(&mesh, soft(), by, Some(often()));
    assert!(!right.righted.is_empty());
    close(force(&right), force(&plain), 0.05, "the force");
    for r in &right.righted {
        close(r.strain[1], r.strain[0], 0.01, "the strain carried");
    }
}

#[test]
fn what_cannot_be_carried_is_refused() {
    let mesh = crooked(Cell::Brick, [2; 3], false);
    let model = one(mesh, empty());
    let study = Study {
        puts_right: Some(PutRight::default()),
        ..Study::new(&model, vec![soft()])
    };
    let refused = |study: &Study| super::check(study, &PutRight::default()).is_err();
    assert!(refused(&study), "small displacements");
    let mut study = Study {
        large: true,
        ..study
    };
    assert!(!refused(&study));
    study.drag = Some(1e-4);
    assert!(refused(&study), "weak damping");
}
