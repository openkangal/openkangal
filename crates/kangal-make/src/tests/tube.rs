// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bent tubes: the table and the points both ways, a drawn tube read back,
//! the checks of the shop and the cost.

use super::{of, rod, Made};
use crate::cost;
use crate::shop::{Limit, Shop};
use crate::tube::{check, read, walls, NoTube, Table};
use crate::{Rule, Weight};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec};
use std::f64::consts::{FRAC_PI_2, PI};

fn points() -> Vec<DVec3> {
    [
        [0.0, 0.0, 0.0],
        [100.0, 0.0, 0.0],
        [100.0, 80.0, 0.0],
        [100.0, 80.0, 90.0],
        [30.0, 120.0, 150.0],
    ]
    .map(DVec3::from)
    .to_vec()
}

#[test]
fn a_table_gives_its_points_back_and_the_other_way_round() {
    let given = points();
    let table = Table::through(&given, &[25.0, 25.0, 30.0]).expect("room for the bends");
    assert_eq!(table.rows.len(), 3);
    assert!((table.rows[0].push - 75.0).abs() < 1e-9);
    assert!((table.rows[0].angle - FRAC_PI_2).abs() < 1e-12);
    // From the plane xy up: a quarter turn, by the right hand about +y.
    assert!((table.rows[1].turn.abs() - FRAC_PI_2).abs() < 1e-12);
    let back = table.points(DVec3::ZERO, DVec3::X, DVec3::Z);
    assert_eq!(back.len(), given.len());
    for (a, b) in back.iter().zip(&given) {
        assert!(a.expect("a corner").distance(*b) < 1e-9, "{a:?} {b}");
    }
    // Laid anywhere else, the table stays.
    let q = glam::DQuat::from_euler(glam::EulerRot::XYZ, 0.3, -1.1, 2.0);
    let moved: Vec<DVec3> = given.iter().map(|p| q * *p + DVec3::splat(7.0)).collect();
    let again = Table::through(&moved, &[25.0, 25.0, 30.0]).unwrap();
    for (a, b) in table.rows.iter().zip(&again.rows) {
        assert!((a.turn - b.turn).abs() < 1e-9 && (a.push - b.push).abs() < 1e-9);
    }
    assert!(
        Table::through(&given, &[90.0, 90.0, 30.0]).is_none(),
        "no room"
    );
}

/// 60 along x, a quarter turn of 40 to y, 50 along y; 20 outside, 16 inside.
fn elbow() -> Solid {
    let circles = [10.0, 8.0].map(|radius| Curve2::Circle {
        center: DVec2::ZERO,
        radius,
    });
    // The section stands across x.
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let ends = [[60.0, 0.0], [100.0, 40.0]].map(|[x, y]| DVec3::new(x, y, 0.0));
    let path = CenterCurve {
        segs: vec![
            PathSeg::Line {
                a: DVec3::ZERO,
                b: ends[0],
            },
            PathSeg::Arc {
                center: DVec3::new(60.0, 40.0, 0.0),
                axis: DVec3::Z,
                start: ends[0],
                angle: FRAC_PI_2,
            },
            PathSeg::Line {
                a: ends[1],
                b: DVec3::new(100.0, 90.0, 0.0),
            },
        ],
        closed: false,
    };
    let section = regions(&find_loops(&circles, 1e-9));
    let made = sweep(&plane, &section, &path, &SweepSpec::new(Control::KeepAngle));
    made.expect("a bent tube").solid
}

#[test]
fn a_drawn_tube_is_read_with_its_wall_and_its_bend() {
    let made = Made::new(elbow());
    let tube = read(&made.part()).expect("a tube");
    assert!((tube.diameter - 20.0).abs() < 1e-9);
    assert!((tube.wall.expect("hollow") - 2.0).abs() < 1e-9);
    assert_eq!(tube.others, 0);
    let long = 110.0 + 20.0 * PI;
    assert!((tube.length() - long).abs() < 1e-6, "{}", tube.length());
    let volume = made.part().mesh.volume().abs();
    assert!((volume / (tube.section() * long) - 1.0).abs() < 5e-3);
    let table = tube.table();
    assert_eq!(table.rows.len(), 1);
    let row = table.rows[0];
    assert!((row.radius - 40.0).abs() < 1e-9 && (row.angle - FRAC_PI_2).abs() < 1e-9);
    // Which end comes first is not said; from the other it is the other way.
    let ends = [row.push, table.rest];
    assert!((ends[0] + ends[1] - 110.0).abs() < 1e-6);
    assert!((ends[0] - 60.0).abs().min((ends[0] - 50.0).abs()) < 1e-6);
    let back = tube.back().table();
    assert!((back.rows[0].push - ends[1]).abs() < 1e-6);
    assert!((back.rest - ends[0]).abs() < 1e-6);
}

#[test]
fn what_is_no_tube_says_so() {
    let block = Made::new(super::block([0.0; 3], [30.0, 20.0, 10.0]));
    assert_eq!(read(&block.part()).err(), Some(NoTube::Other));
    let pin = Made::new(rod([0.0; 3], [80.0, 0.0, 0.0], 5.0));
    assert_eq!(
        read(&pin.part()).err(),
        Some(NoTube::Other),
        "a pin is turned"
    );
}

#[test]
fn dies_short_straights_and_thin_walls_are_found() {
    let made = Made::new(elbow());
    let tube = read(&made.part()).unwrap();
    let mut shop = Shop::default();
    let found = check(&tube, &shop).findings;
    assert!(
        of(&found, Rule::NoDie).is_empty(),
        "no die was given: not held"
    );
    assert!(of(&found, Rule::ShortStraight).is_empty());
    shop.set(Limit::TubeDie1, 50.0).unwrap();
    shop.set(Limit::TubeDie2, 45.0).unwrap();
    shop.set(Limit::TubeClamp, 2.75).unwrap();
    shop.set(Limit::TubeThin, 15.0).unwrap();
    shop.set(Limit::TubeSpring, 2.0).unwrap();
    let made = check(&tube, &shop);
    let die = of(&made.findings, Rule::NoDie);
    assert_eq!(die.len(), 1);
    assert_eq!([die[0].value, die[0].limit].map(f64::round), [40.0, 45.0]);
    // 55 is asked for: the straight of 50 is short, that of 60 is not.
    let short = of(&made.findings, Rule::ShortStraight);
    assert_eq!(short.len(), 1);
    assert!((short[0].value - 50.0).abs() < 1e-6 && short[0].weight == Weight::Costly);
    // 9 of 40 more length outside: the wall is 2 / 1.225.
    let [outside, inside] = walls(20.0, 2.0, 40.0);
    assert!((outside - 2.0 / 1.225).abs() < 1e-12 && (inside - 2.0 / 0.775).abs() < 1e-12);
    assert_eq!(of(&made.findings, Rule::ThinBend).len(), 1);
    assert!((made.bends[0].set - 1.02 * FRAC_PI_2).abs() < 1e-9);
    shop.set(Limit::TubeDie2, 40.0).unwrap();
    assert!(of(&check(&tube, &shop).findings, Rule::NoDie).is_empty());
}

#[test]
fn a_tube_costs_its_length_two_cuts_and_its_bends() {
    let made = Made::new(elbow());
    let tube = read(&made.part()).unwrap();
    let mut shop = Shop::default();
    for (limit, value) in [
        (Limit::TubePrice, 2.0),
        (Limit::TubeRate, 60.0),
        (Limit::TubeCut, 30.0),
        (Limit::TubeBend, 15.0),
        (Limit::TubeSetup, 20.0),
        (Limit::TubeWaste, 5.0),
        (Limit::Pieces, 10.0),
    ] {
        shop.set(limit, value).unwrap();
    }
    let priced = cost::tube(&shop, &tube, 7850.0).priced(&shop);
    let mass = PI * (100.0 - 64.0) * (115.0 + 20.0 * PI) * 7850e-9;
    // A minute costs 1: a minute of cuts, a quarter for the bend, 20 over 10.
    let due = 2.0 * mass + 1.0 + 0.25 + 2.0;
    let whole = priced.total().whole().expect("all prices are given");
    assert!((whole - due).abs() < 1e-6, "{whole} {due}");
}
