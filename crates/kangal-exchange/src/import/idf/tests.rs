// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use std::f64::consts::PI;

const BOARD: &str = r#".HEADER
BOARD_FILE 3.0 "a program" 2026/12/26.10:00:00 1
"first board" THOU
.END_HEADER
# made by hand
.BOARD_OUTLINE MCAD
62.0
0 0.0 0.0 0.0
0 4000.0 0.0 0.0
0 4000.0 2000.0 90.0
0 0.0 2000.0 0.0
0 0.0 0.0 0.0
1 1000.0 1000.0 0.0
1 1100.0 1000.0 360.0
.END_BOARD_OUTLINE
.ROUTE_KEEPOUT ECAD
ALL
0 0.0 0.0 0.0
.END_ROUTE_KEEPOUT
.DRILLED_HOLES
125.0 200.0 200.0 NPTH BOARD MTG MCAD
20.0 500.0 200.0 PTH BOARD VIA ECAD
.END_DRILLED_HOLES
.PLACEMENT
so8 "amp 1" U1
2000.0 1000.0 0.0 90.0 TOP PLACED
so8 "amp 1" U2
3000.0 1000.0 0.0 90.0 BOTTOM FIXED
so8 "amp 1" U3
0.0 0.0 0.0 0.0 TOP UNPLACED
.END_PLACEMENT
"#;

const LIBRARY: &str = r#".HEADER
LIBRARY_FILE 3.0 "a program" 2026/12/26.10:00:00 1
.END_HEADER
.ELECTRICAL
so8 "amp 1" MM 1.75
0 0.0 0.0 0.0
0 5.0 0.0 0.0
0 5.0 4.0 0.0
0 0.0 4.0 0.0
0 0.0 0.0 0.0
PROP POWER_OPR 850
PROP POWER_MAX 1200
PROP THETA_JB 38.5
PROP THETA_JC unknown
.END_ELECTRICAL
"#;

/// A board with its library.
pub(in crate::import) fn both() -> String {
    format!("{BOARD}{LIBRARY}")
}

fn board() -> BoardFile {
    read(BOARD).unwrap().board.unwrap()
}

fn close(a: DVec2, b: DVec2) {
    assert!(a.distance(b) < 1e-9, "{a} {b}");
}

#[test]
fn a_board_with_an_arc_a_round_cutout_and_holes() {
    assert!(is_one(BOARD) && !is_one("Name;X;Y"));
    let b = board();
    assert_eq!(b.name, "first board");
    assert!((b.thickness - 1.5748).abs() < 1e-9);
    // Four sides, the cutout, the mounting hole; the via is only counted.
    assert_eq!((b.outline.len(), b.wiring), (6, 1));
    // A quarter from the lower to the upper corner bulges to the right: its
    // centre is on the board.
    let Curve2::Arc { center, start, end } = b.outline[1] else {
        panic!("{:?}", b.outline[1]);
    };
    close(center, DVec2::new(76.2, 25.4));
    close(start, DVec2::new(101.6, 0.0));
    close(end, DVec2::new(101.6, 50.8));
    let round = |n: usize| match b.outline[n] {
        Curve2::Circle { center, radius } => (center, radius),
        _ => panic!("{:?}", b.outline[n]),
    };
    close(round(4).0, DVec2::splat(25.4));
    assert!((round(4).1 - 2.54).abs() < 1e-9);
    assert!((round(5).1 - 1.5875).abs() < 1e-9);
}

#[test]
fn parts_get_their_places_and_their_values() {
    let b = board();
    let library = read(LIBRARY).unwrap().library;
    assert_eq!(b.placed.len(), 2);
    let shape = &library[&b.placed[0].kind];
    assert_eq!((shape.height, shape.power), (1.75, Some(0.85)));
    assert_eq!((shape.to_board, shape.to_case), (Some(38.5), None));
    // Its origin is a corner. By 90 degrees the middle (2.5, 2) goes to
    // (-2, 2.5).
    close(b.placed[0].middle(shape), DVec2::new(48.8, 27.9));
    // Turned over, (-2.5, 2), then clockwise seen from the top: (2, 2.5).
    close(b.placed[1].middle(shape), DVec2::new(78.2, 27.9));
}

#[test]
fn both_files_make_a_product_of_solids() {
    let files = read(&both()).unwrap();
    let (m, note) = model(&files, "file").unwrap();
    assert_eq!(note.unwrap().detail, "holes of pins and vias: 1");
    // The board and one kind of part, placed twice.
    assert_eq!((m.parts.len(), m.instances.len()), (2, 3));
    let volume = |n: usize| {
        let own = kangal_kernel::measure::solid_properties(&m.parts[n].solid);
        own.unwrap().volume
    };
    assert!((volume(1) - 5.0 * 4.0 * 1.75).abs() < 1e-6);
    // The rectangle and the segment of a quarter of a circle, less the holes.
    let r2 = 2.0 * 25.4 * 25.4;
    let segment = 0.5 * r2 * (0.5 * PI - 1.0);
    let holes = PI * (2.54f64.powi(2) + 1.5875f64.powi(2));
    let exact = 1.5748 * (101.6 * 50.8 + segment - holes);
    assert!(
        (volume(0) / exact - 1.0).abs() < 1e-3,
        "{} {exact}",
        volume(0)
    );
    // One stands on the top, one hangs under the bottom.
    let corner = glam::DVec3::new(5.0, 4.0, 1.75);
    let top = m.instances[1].placement.point(corner);
    assert!(top.distance(glam::DVec3::new(46.8, 30.4, 1.5748 + 1.75)) < 1e-9);
    let below = m.instances[2].placement.point(corner);
    assert!(below.distance(glam::DVec3::new(80.2, 30.4, -1.75)) < 1e-9);
}

#[test]
fn a_board_without_its_library_comes_alone_and_says_so() {
    let (m, note) = model(&read(BOARD).unwrap(), "file").unwrap();
    assert_eq!((m.parts.len(), m.instances.len()), (1, 0));
    assert!(note.unwrap().detail.starts_with("parts: 2"));
    let alone = model(&read(LIBRARY).unwrap(), "file").unwrap_err();
    assert_eq!(alone.key, "err_idf_no_board");
    assert_eq!(library_beside("a/b.emn").as_deref(), Some("a/b.emp"));
}

#[test]
fn a_file_that_is_not_as_said_is_refused_with_its_line() {
    let broken = BOARD.replace("0 4000.0 0.0 0.0", "0 4000.0 here 0.0");
    let said = read(&broken).unwrap_err();
    assert_eq!((said.key, said.detail.as_str()), ("err_idf_line", "9"));
    let old = read(&BOARD.replace("BOARD_FILE 3.0", "BOARD_FILE 2.0"));
    assert_eq!(old.unwrap_err().key, "err_idf_version");
    assert!(read(".HEADER\n").is_err());
    assert!(read("").is_err());
}
