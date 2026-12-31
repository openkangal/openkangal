// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables for the tube bender and layouts on sheets against answers worked out
//! apart from this code. A tube out of its plane shows the sign of a turn: the
//! mirrored tube has the same length, angles and price.

use super::nest::{ask, polygon, rectangle, sound};
use crate::nest::{nest, Ask, Shape, Turns};
use crate::shop::{Limit, Shop};
use crate::tube::{check, walls, Row, Table, Tube};
use crate::{Rule, Weight};
use glam::{DVec2, DVec3};
use kangal_kernel::profile::{circle_points, Loop, LoopKind, Region};
use std::f64::consts::PI;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

fn tube(table: &Table, diameter: f64, wall: f64) -> Tube {
    Tube {
        diameter,
        wall: Some(wall),
        pieces: table.pieces(DVec3::ZERO, DVec3::X, DVec3::Z),
        others: 0,
    }
}

fn holds(table: &Table, rows: &[[f64; 3]], rest: f64) {
    assert_eq!(table.rows.len(), rows.len());
    for (row, [push, turn, angle]) in table.rows.iter().zip(rows) {
        close(row.push, *push);
        close(row.turn.to_degrees(), *turn);
        close(row.angle.to_degrees(), *angle);
    }
    close(table.rest, rest);
}

const POINTS: [[f64; 3]; 5] = [
    [0.0, 0.0, 0.0],
    [260.0, 0.0, 0.0],
    [340.0, 180.0, 0.0],
    [340.0, 330.0, 140.0],
    [120.0, 330.0, 260.0],
];

#[test]
fn a_tube_out_of_its_plane_turns_by_the_right_hand() {
    let points = POINTS.map(DVec3::from);
    let table = Table::through(&points, &[70.0; 3]).unwrap();
    let rows = [
        [214.508884, 0.0, 66.037511],
        [120.258886, 66.483812, 48.083510],
        [124.090027, -35.180812, 70.929608],
    ];
    holds(&table, &rows, 200.733617);
    let made = tube(&table, 28.0, 1.5);
    close(made.length(), 885.673406);
    close(made.section(), 124.878308);
    let volume = made.section() * made.length();
    assert!((volume / 110601.3964 - 1.0).abs() < 1e-6, "{volume}");
    holds(&made.table(), &rows, 200.733617);
    // Begun at the other end every turn keeps its sign.
    let back = [
        [200.733617, 0.0, 70.929608],
        [124.090027, -35.180812, 48.083510],
        [120.258886, 66.483812, 66.037511],
    ];
    holds(&made.back().table(), &back, 214.508884);
    // Mirrored, every turn changes it.
    let other = points.map(|p| DVec3::new(p.x, p.y, -p.z));
    let other = Table::through(&other, &[70.0; 3]).unwrap();
    holds(
        &other,
        &[
            rows[0],
            [rows[1][0], -rows[1][1], rows[1][2]],
            [rows[2][0], -rows[2][1], rows[2][2]],
        ],
        200.733617,
    );
    let mut shop = Shop::default();
    shop.set(Limit::TubeSpring, 3.0).unwrap();
    close(check(&made, &shop).bends[0].set.to_degrees(), 68.018636);
}

#[test]
fn a_bend_right_back_has_no_corner() {
    let row = |push, turn: f64, angle: f64| Row {
        push,
        turn: turn.to_radians(),
        angle: angle.to_radians(),
        radius: 45.0,
    };
    let table = Table {
        rows: vec![row(150.0, 0.0, 180.0), row(35.0, 90.0, 60.0)],
        rest: 80.0,
    };
    let made = tube(&table, 20.0, 2.0);
    close(made.length(), 453.495559);
    let volume = made.section() * made.length();
    assert!((volume / 51289.1394 - 1.0).abs() < 1e-6, "{volume}");
    holds(
        &made.table(),
        &[[150.0, 0.0, 180.0], [35.0, 90.0, 60.0]],
        80.0,
    );
    let points = check(&made, &Shop::default()).points;
    let there: Vec<bool> = points.iter().map(|p| p.is_some()).collect();
    assert_eq!(there, [true, false, true, true]);
}

#[test]
fn two_bends_against_each_other_have_nothing_between_to_hold() {
    let turn = 50_f64.to_radians();
    let taken = 55.0 * (0.5 * turn).tan();
    let first = DVec3::X * (100.0 + taken);
    let second = first + DVec3::new(turn.cos(), turn.sin(), 0.0) * (2.0 * taken);
    let points = [DVec3::ZERO, first, second, second + first];
    assert!(points[2].distance(DVec3::new(158.617968, 39.293363, 0.0)) < 1e-6);
    assert!(points[3].distance(DVec3::new(284.264889, 39.293363, 0.0)) < 1e-6);
    let table = Table::through(&points, &[55.0; 2]).unwrap();
    close(table.rows[0].push, 100.0);
    close(table.rows[1].push, 0.0);
    // Half a turn, by either hand.
    close(table.rows[1].turn.abs(), PI);
    close(table.rest, 100.0);
    let made = tube(&table, 25.0, 2.0);
    close(made.length(), 295.993109);
    let volume = made.section() * made.length();
    assert!((volume / 42774.9297 - 1.0).abs() < 1e-6, "{volume}");
    let mut shop = Shop::default();
    shop.set(Limit::TubeClamp, 2.0).unwrap();
    let found = check(&made, &shop).findings;
    let short = found.iter().filter(|f| f.rule == Rule::ShortStraight);
    let short: Vec<_> = short.collect();
    assert_eq!(short.len(), 1);
    assert_eq!(short[0].weight, Weight::Cannot);
}

#[test]
fn the_wall_gets_thin_outside_and_thick_inside() {
    let [outside, inside] = walls(32.0, 3.0, 48.0);
    close(outside, 2.304);
    assert!((inside - 4.298507).abs() < 1e-6);
    close(100.0 * (1.0 - outside / 3.0), 23.2);
}

#[test]
fn plates_with_a_gap_fill_rows_and_the_last_sheet_is_cut_off() {
    let job = Ask {
        gap: 6.0,
        border: 12.0,
        turns: Turns::None,
        ..ask(1250.0, 625.0)
    };
    let shapes = [rectangle(140.0, 85.0)];
    let made = nest(&job, &shapes, &[75]);
    assert_eq!((made.sheets, made.left.len()), (2, 0));
    let on = |sheet: usize| made.laid.iter().filter(move |l| l.sheet == sheet);
    assert_eq!([on(0).count(), on(1).count()], [48, 27]);
    let end = on(1).map(|l| l.at.x + 140.0).fold(0.0, f64::max);
    close(end + 12.0, 748.0);
    close(made.share, 0.571200);
    close(made.share_cut, 0.714715);
    sound(&job, &shapes, &made);
}

#[test]
fn an_exact_fit_is_not_lost_by_rounding() {
    let job = Ask {
        gap: 1.1,
        border: 2.3,
        turns: Turns::None,
        ..ask(313.1, 163.1)
    };
    let shapes = [rectangle(33.3, 21.7)];
    let made = nest(&job, &shapes, &[63]);
    assert_eq!((made.sheets, made.left.len()), (1, 0));
    close(made.share, 0.891472);
    sound(&job, &shapes, &made);
    assert_eq!(nest(&job, &shapes, &[64]).sheets, 2);
}

/// Two by two of 100 x 50 with a gap of 10 need 210 x 110: a round hole in
/// each takes nothing of the room between them. Upright, where the first one ends
/// nearest to the start, only three would go on the sheet.
#[test]
fn a_hole_costs_a_plate_no_room() {
    let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0)];
    let (center, radius) = (DVec2::new(50.0, 25.0), 10.0);
    let shapes = [Shape::of(&Region {
        outer: Loop::polygon(corners.map(DVec2::from).to_vec(), vec![0, 1, 2, 3]),
        holes: vec![Loop {
            points: circle_points(center, radius),
            kind: LoopKind::Circle { center, radius },
            src: vec![0],
            segs: Vec::new(),
        }],
    })];
    for openings in [false, true] {
        let job = Ask {
            gap: 10.0,
            openings,
            ..ask(210.0, 110.0)
        };
        let made = nest(&job, &shapes, &[4]);
        assert_eq!((made.sheets, made.left.len()), (1, 0));
        sound(&job, &shapes, &made);
    }
}

#[test]
fn two_triangles_lie_on_what_their_boxes_could_not() {
    let shapes = [polygon(&[(0.0, 0.0), (110.0, 0.0), (0.0, 70.0)])];
    // 110 + 4 x hypotenuse / 70 = 117.450517 is needed.
    for (length, sheets, share) in [(118.0, 1, 0.932203), (117.4, 2, 0.468484)] {
        let job = Ask {
            gap: 4.0,
            turns: Turns::Half,
            ..ask(length, 70.0)
        };
        let made = nest(&job, &shapes, &[2]);
        assert_eq!((made.sheets, made.left.len()), (sheets, 0));
        close(made.share, share);
        sound(&job, &shapes, &made);
    }
}

#[test]
fn a_plate_goes_exactly_into_the_opening_of_a_ring() {
    let square = |side: f64, turned: bool| {
        let h = 0.5 * side;
        let mut points = [(-h, -h), (h, -h), (h, h), (-h, h)].map(|p| DVec2::new(p.0, p.1));
        if turned {
            points.reverse();
        }
        Loop::polygon(points.to_vec(), (0..4).collect())
    };
    let ring = Shape::of(&Region {
        outer: square(180.0, false),
        holes: vec![square(110.0, true)],
    });
    let shapes = [ring, rectangle(100.0, 100.0)];
    let mut job = Ask {
        gap: 5.0,
        border: 8.0,
        ..ask(196.0, 196.0)
    };
    let made = nest(&job, &shapes, &[1, 1]);
    assert_eq!(made.sheets, 2);
    close(made.share, 0.394367);
    job.openings = true;
    let made = nest(&job, &shapes, &[1, 1]);
    assert_eq!((made.sheets, made.left.len()), (1, 0));
    close(made.share, 0.788734);
    sound(&job, &shapes, &made);
    let plate = made.laid.iter().find(|l| l.part == 1).unwrap();
    let middle = plate.at + DVec2::from_angle(plate.turn).rotate(DVec2::splat(50.0));
    assert!(middle.distance(DVec2::splat(98.0)) < 1e-5, "{middle}");
}
