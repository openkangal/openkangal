// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn near(got: f64, wanted: f64, by: f64) {
    assert!((got - wanted).abs() <= by, "{got} for {wanted}");
}

/// Three legs with two elbows, a flange at the start.
fn run() -> Run {
    Run {
        points: vec![
            DVec3::ZERO,
            DVec3::new(1000.0, 0.0, 0.0),
            DVec3::new(1000.0, 600.0, 0.0),
            DVec3::new(1000.0, 600.0, 800.0),
        ],
        ends: [End::Flanged, End::Plain],
        radius: 76.0,
        gap: 2.0,
        flange: 50.0,
        gasket: 3.0,
        ..Run::default()
    }
}

#[test]
fn cut_lengths_and_parts_by_hand() {
    let w = run().walk().unwrap();
    assert_eq!(w.pieces.len(), 3);
    for (piece, wanted) in w.pieces.iter().zip([872.0, 444.0, 722.0]) {
        near(piece.length, wanted, 1e-9);
    }
    near(w.middle, 2334.7610, 1e-4);
    let wanted = Counts {
        elbows: 2,
        flanges: 1,
        gaskets: 1,
        bolt_sets: 1,
        welds: 5,
    };
    assert_eq!(w.counts, wanted);
    assert_eq!(w.stretches, [run().points]);
}

#[test]
fn an_elbow_of_45_degrees() {
    let mut r = run();
    r.points = vec![
        DVec3::ZERO,
        DVec3::new(500.0, 0.0, 0.0),
        DVec3::new(800.0, 300.0, 0.0),
    ];
    r.ends = [End::Plain; 2];
    let w = r.walk().unwrap();
    near(w.corners[0].takes, 31.4802, 1e-4);
    near(w.pieces[0].length, 500.0 - 33.4802, 1e-4);
}

/// One tube through both corners is as long as the middle line.
#[test]
fn a_bent_tube_stays_one_piece() {
    let mut r = run();
    r.bent = true;
    r.ends = [End::Plain; 2];
    let w = r.walk().unwrap();
    assert_eq!((w.pieces.len(), w.pieces[0].bends), (1, 2));
    near(w.pieces[0].length, w.middle, 1e-9);
    assert_eq!(w.counts, Counts::default());
}

#[test]
fn a_valve_between_flanges_parts_a_leg() {
    let mut r = run();
    r.items = vec![Item {
        leg: 0,
        at: 400.0,
        length: 120.0,
        flanged: true,
    }];
    let w = r.walk().unwrap();
    // 50 to 400 - 53, and 520 + 53 to 1000 - 78.
    near(w.pieces[0].length, 297.0, 1e-9);
    near(w.pieces[1].length, 349.0, 1e-9);
    assert_eq!((w.counts.flanges, w.counts.gaskets), (3, 3));
    assert_eq!(w.stretches.len(), 2);
    assert_eq!(w.stretches[0][1], DVec3::new(397.0, 0.0, 0.0));
    let refused = |r: &Run| match r.walk() {
        Err(Fault::Item(0, by)) => by,
        other => panic!("{other:?}"),
    };
    r.items[0].at = 60.0;
    near(refused(&r), 43.0, 1e-9);
    r.items[0].at = 850.0;
    near(refused(&r), 101.0, 1e-9);
}

#[test]
fn an_elbow_that_does_not_fit_is_named() {
    let mut r = run();
    r.points[2].y = 150.0;
    r.points[3].y = 150.0;
    // 2 (76 + 2) are 156.
    let Err(Fault::Leg(1, by)) = r.walk() else {
        panic!("it fits");
    };
    near(by, 6.0, 1e-9);
    r.points[3] = DVec3::new(1000.0, 0.0, 0.0);
    assert_eq!(r.walk(), Err(Fault::Back(2)));
}

#[test]
fn a_long_leg_is_put_together_from_the_stock() {
    let mut r = Run {
        points: vec![DVec3::ZERO, 13_000.0 * DVec3::X],
        gap: 2.0,
        stock: 6000.0,
        shortest: 50.0,
        ..Run::default()
    };
    let w = r.walk().unwrap();
    assert_eq!(w.pieces[0].cut, [6000.0, 6000.0, 996.0]);
    assert_eq!(w.counts.welds, 2);
    // What is left over is no piece: the last two share.
    r.points[1].x = 12_012.0;
    let cut = r.walk().unwrap().pieces[0].cut.clone();
    assert_eq!(cut, [6000.0, 3004.0, 3004.0]);
}
