// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the text form of a mesh with its sets.

use kangal_field::exchange::{read_mesh_text, write_mesh_text, ExchangeError};
use kangal_field::{generate::box_tet4, ElementType, Mesh, MeshFault};

/// The example of docs/design/field-exchange.md.
const EXAMPLE: &str = "\
kangal-mesh 1
unit m            # mm, cm, m or in
nodes 5
10  0 0 0
20  0.1 0 0
30  0 0.1 0
40  0 0 0.1
50  0.1 0.1 0.1
elements tet4 2
1  10 20 30 40
2  20 50 30 40
node_set \"fixed # end\" 3
10 20
30
element_set \"steel\" 1
2
side_set \"loaded\" 1
1 4               # the face opposite corner 4: 10 20 30
end
";

#[test]
fn the_example_reads_as_described() {
    let m = read_mesh_text(EXAMPLE).unwrap();
    assert_eq!(m.nodes.len(), 5);
    assert!((m.nodes[1][0] - 100.0).abs() < 1e-12);
    assert_eq!(m.blocks[0].ty, ElementType::Tet4);
    assert_eq!(m.blocks[0].conn, [0, 1, 2, 3, 1, 4, 2, 3]);
    assert_eq!(m.node_sets["fixed # end"], [0, 1, 2]);
    assert_eq!(m.element_sets["steel"], [1]);
    assert_eq!(m.side_sets["loaded"], [(0, 3)]);
}

#[test]
fn round_trip_with_all_sets() {
    let mut linear = box_tet4(&[0.0, 0.1, 3.0], &[0.0, 1.0 / 3.0], &[0.0, 1.0, 2.0]);
    linear
        .element_sets
        .insert("a \"b\" \\ c".into(), vec![5, 0]);
    linear.element_sets.insert("empty".into(), vec![]);
    let skin = linear.boundary_faces(0);
    linear.side_sets.insert(
        "skin".into(),
        skin.iter().map(|&(e, f)| (e as u32, f as u8)).collect(),
    );
    let mut parabolic = linear.to_tet10();
    parabolic.map_nodes(|p| [p[0], p[1] + 0.02 * p[0] * p[0], p[2]]);
    for m in [linear, parabolic] {
        let back = read_mesh_text(&write_mesh_text(&m).unwrap()).unwrap();
        assert_eq!(back.nodes, m.nodes);
        assert_eq!(back.blocks[0].ty, m.blocks[0].ty);
        assert_eq!(back.blocks[0].conn, m.blocks[0].conn);
        assert_eq!(back.node_sets, m.node_sets);
        assert_eq!(back.element_sets, m.element_sets);
        assert_eq!(back.side_sets, m.side_sets);
    }
}

fn line_of(text: &str) -> usize {
    match read_mesh_text(text) {
        Err(ExchangeError::Line { line, .. }) => line,
        other => panic!("{other:?}"),
    }
}

#[test]
fn faults_name_their_line() {
    let changed = |from: &str, to: &str| {
        assert!(EXAMPLE.contains(from));
        EXAMPLE.replacen(from, to, 1)
    };
    assert_eq!(line_of(&changed("kangal-mesh 1", "kangal-mesh 2")), 1);
    assert_eq!(line_of(&changed("unit m ", "unit ft ")), 2);
    assert_eq!(line_of(&changed("0.1 0 0\n", "0.1 0\n")), 5);
    assert_eq!(line_of(&changed("30  0 0.1", "20  0 0.1")), 6);
    assert_eq!(line_of(&changed("tet4", "tet5")), 9);
    assert_eq!(line_of(&changed("20 50 30 40", "20 60 30 40")), 11);
    assert_eq!(line_of(&changed("10 20\n30\n", "10 20\n30 40\n")), 14);
    assert_eq!(line_of(&changed("1 4 ", "1 5 ")), 18);
    assert_eq!(line_of(&changed("end\n", "end\nmore\n")), 20);
    // Cut off: the last line there is.
    assert_eq!(line_of(&changed("end\n", "")), 18);
    assert_eq!(
        read_mesh_text(&changed("\"steel\"", "\"\"")).unwrap_err(),
        ExchangeError::BadName(String::new())
    );
}

#[test]
fn a_turned_element_is_refused() {
    let turned = EXAMPLE.replace("10 20 30 40", "20 10 30 40");
    assert_eq!(
        read_mesh_text(&turned).unwrap_err(),
        ExchangeError::Mesh(MeshFault::NotPositive { element: 0 })
    );
}

#[test]
fn middle_nodes_of_another_order_are_refused() {
    let mut m: Mesh = box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]).to_tet10();
    // The last two middle nodes of the third element, as some programs do.
    m.blocks[0].conn.swap(28, 29);
    let text = write_mesh_text(&m).unwrap();
    assert_eq!(
        read_mesh_text(&text).unwrap_err(),
        ExchangeError::Mesh(MeshFault::MiddleNodes { element: 2 })
    );
}
