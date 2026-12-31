// SPDX-License-Identifier: AGPL-3.0-or-later
use super::read::{read, shape_of, ReadError};
use super::TableCurve;
use glam::DVec3;

const XYZ: [usize; 3] = [1, 2, 3];

fn points(text: &str) -> Vec<DVec3> {
    read(text, XYZ, None, 1.0).unwrap().points
}

#[test]
fn the_same_points_in_every_way_of_writing_them() {
    let same = [DVec3::new(0.0, 1.5, 0.0), DVec3::new(-2.25, 3.0, 0.0)];
    for text in [
        "0,1.5\n-2.25,3",
        "x;y\n0;1,5\n-2,25;3\n",
        "x\ty\r\n0\t1.5\r\n-2.25\t3\r\n",
        "Measured outline, side A\n   0.0   1.5\n -2.25   3.0E0\n",
        "0 1,5\n-2,25 3",
        "\u{feff}\"0\",\"1,5\"\n\"-2,25\",\"3\"",
        "# a note\n0, 1.5\n\n// another\n-2.25, 3",
    ] {
        assert_eq!(points(text), same, "{text}");
    }
}

#[test]
fn columns_units_and_heads_are_chosen() {
    let text = "Hull section 4\nstation;half breadth;height\nP1;0;1\nP2;2;3\n";
    let t = read(text, [0, 2, 3], None, 1000.0).unwrap();
    assert_eq!(
        t.points,
        [DVec3::new(0.0, 0.0, 1e3), DVec3::new(0.0, 2e3, 3e3)]
    );
    assert_eq!((t.heads, t.lines), (2, vec![3, 4]));
    let shape = shape_of(text).unwrap();
    assert_eq!((shape.rows, shape.columns), (2, 3));
    assert_eq!(shape.suggested, [2, 3, 0]);
    // A line of counts looks like a point: left out by number.
    let counted = "2 2\n0 0\n1 1";
    assert_eq!(points(counted).len(), 3);
    assert_eq!(read(counted, XYZ, Some(1), 1.0).unwrap().points.len(), 2);
}

#[test]
fn what_cannot_be_read_is_named_with_its_line() {
    let refused = |text: &str, columns| read(text, columns, None, 1.0).err();
    let cell = ReadError::Cell {
        line: 4,
        text: "n/a".into(),
    };
    assert_eq!(refused("x;y\n0;1\n\n2;n/a\n3;4", XYZ), Some(cell));
    let short = ReadError::Short { line: 2, column: 3 };
    assert_eq!(refused("0,0,1\n1,1\n2,2,2", XYZ), Some(short));
    assert_eq!(refused("", XYZ), Some(ReadError::Empty));
    assert_eq!(refused("0,1", [0; 3]), Some(ReadError::NoColumn));
    let many = "1,2\n".repeat(super::MAX_POINTS + 1);
    assert_eq!(refused(&many, XYZ), Some(ReadError::TooMany));
}

#[test]
fn another_table_sets_its_columns_where_the_old_ones_do_not_fit() {
    let mut curve = TableCurve::default();
    curve.corners = vec![2, 9];
    curve.take_text("name;x;y\na;1;2\nb;3;4\nc;5;7", None);
    assert_eq!(curve.columns, [2, 3, 0]);
    assert_eq!(curve.corners, [2]);
    curve.columns = [3, 2, 0];
    curve.take_text("name;x;y\na;1;2\nb;3;5", None);
    assert_eq!(curve.columns, [3, 2, 0], "the chosen ones fit");
}
