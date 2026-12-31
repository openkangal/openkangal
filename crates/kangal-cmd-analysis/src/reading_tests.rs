// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values along paths of a beam with a stress that is known everywhere.

use super::*;
use crate::analysis_fields::Fields;
use crate::picture::inside::Inside;
use crate::picture::Part;
use kangal_analysis::{Hold, Material, MeshSpec, Restraint, StaticCase, Watch};
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::make_box;
use std::sync::Arc;

/// A beam 60 x 10 x 20 whose stress along X is 30 in its middle and changes
/// by 5 per mm of height: 80 at the top and -20 at the bottom.
pub(crate) fn beam() -> Solved {
    let corner = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let solid = make_box(&corner, 60.0, 10.0, 20.0).unwrap();
    let mut stage = |_| true;
    let mut watch = Watch {
        stage: &mut stage,
        stopped: || false,
    };
    let mesh = MeshSpec::of_size(8.0);
    let meshed = kangal_analysis::mesh(&solid, &mesh, &mut watch).unwrap();
    let case = StaticCase {
        solid: &solid,
        material: Material {
            young: 210_000.0,
            poisson: 0.3,
        },
        mesh,
        restraints: vec![Restraint {
            faces: vec![0],
            hold: Hold::Clamp,
            narrow: Vec::new(),
        }],
        loads: Vec::new(),
    };
    let found = kangal_analysis::compute_on(&meshed, &case, &mut watch).unwrap();
    let mut fields = Fields::of_static(found, true);
    let nodes = fields.skin.nodes.clone();
    let along = |p: &DVec3| [30.0 + 5.0 * (p.z - 10.0), 0.0, 0.0, 0.0, 0.0, 0.0];
    fields.steps[0].stress = nodes.iter().map(along).collect();
    let whole = Part {
        body: None,
        name: String::new(),
        nodes: [0, fields.skin.nodes.len()],
        skin: [0, fields.skin.triangles.len()],
        solid: None,
        yields: 0.0,
        inside: Some(Inside::new(
            Arc::new(meshed),
            &crate::material::builtin("Steel").unwrap(),
            0.0,
        )),
    };
    Solved {
        fields: Arc::new(fields),
        parts: vec![whole],
        ..Solved::default()
    }
}

fn through(points: Vec<[f64; 3]>, split: bool) -> PathValues {
    PathValues {
        shown: Shown::Stress(0),
        step: 0,
        course: Course::Points(points),
        count: 5,
        split,
        system: None,
        cuts: None,
    }
}

#[test]
fn a_bent_wall_splits_into_membrane_and_bending() {
    let solved = beam();
    let up = vec![[30.0, 5.0, 0.0], [30.0, 5.0, 20.0]];
    let found = path(&solved, &through(up, true)).unwrap();
    for r in &found.readings {
        let expected = 30.0 + 5.0 * (r.along - 10.0);
        assert!((r.value.unwrap() - expected).abs() < 1e-9);
    }
    let split = found.split.as_ref().unwrap();
    assert!((split.membrane[0] - 30.0).abs() < 1e-9);
    assert!((split.bending[0] + 50.0).abs() < 1e-9);
    assert!(split.peak(0)[0].abs() < 1e-9 && split.peak(1)[0].abs() < 1e-9);
    let words = crate::test_words::words();
    let format = words.format;
    assert_eq!(found.chart(&words).series.len(), 3);
    assert_eq!(found.table(&words).rows.len(), 5);
    let ends = found.split_table(&words).unwrap();
    assert_eq!(
        ends.rows[4][1].shown(),
        format.result_number(Q::Pressure, -20.0)
    );
    assert_eq!(
        ends.rows[4][2].shown(),
        format.result_number(Q::Pressure, 80.0)
    );
}

#[test]
fn a_path_out_of_the_part_has_a_gap_and_no_split() {
    let solved = beam();
    let out = vec![[30.0, 5.0, 10.0], [30.0, 5.0, 50.0]];
    let found = path(&solved, &through(out.clone(), false)).unwrap();
    let has: Vec<bool> = found.readings.iter().map(|r| r.value.is_some()).collect();
    assert_eq!(has, [true, true, false, false, false]);
    assert_eq!(
        path(&solved, &through(out, true)).err(),
        Some("ana_split_leaves")
    );
    let bent = vec![[1.0, 5.0, 10.0], [30.0, 5.0, 10.0], [30.0, 5.0, 1.0]];
    assert_eq!(
        path(&solved, &through(bent, true)).err(),
        Some("ana_split_straight")
    );
    let away = vec![[0.0, 0.0, 90.0], [1.0, 0.0, 90.0]];
    assert_eq!(
        path(&solved, &through(away, false)).err(),
        Some("ana_path_outside")
    );
}

#[test]
fn the_pieces_of_an_edge_are_put_in_order() {
    let p = |x: f64| DVec3::new(x, 0.0, 0.0);
    let pieces = vec![[p(2.0), p(3.0)], [p(1.0), p(0.0)], [p(2.0), p(1.0)]];
    let line = chained(pieces).unwrap();
    assert_eq!(line.len(), 4);
    assert_eq!((line[0] - line[3]).length(), 3.0);
    assert!(chained(vec![[p(0.0), p(1.0)], [p(5.0), p(6.0)]]).is_none());
    let even = spread(&line, 7);
    assert!((even[1].along - 0.5).abs() < 1e-12 && even[6].along == 3.0);
}
