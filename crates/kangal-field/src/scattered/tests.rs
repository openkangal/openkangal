// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loose points against values worked out by hand and straight fields.

use super::*;

/// The unit square with 0 at its corners and 1 in its middle.
const SQUARE: [[f64; 4]; 5] = [
    [0.0, 0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [1.0, 1.0, 0.0, 0.0],
    [0.5, 0.5, 0.0, 1.0],
];

/// Points that lie anyhow on 100 by 60 mm, with those of its corners.
fn loose(value: impl Fn(f64, f64) -> f64) -> Vec<[f64; 4]> {
    let part = |i: usize, by: f64| (i as f64 * by).fract();
    let inside = (1..200).map(|i| {
        [
            100.0 * part(i, 0.754_877_666),
            60.0 * part(i, 0.569_840_291),
        ]
    });
    let corners = [[0.0, 0.0], [100.0, 0.0], [0.0, 60.0], [100.0, 60.0]];
    let all = inside.chain(corners);
    all.map(|[x, y]| [x, y, 5.0, value(x, y)]).collect()
}

fn asked() -> impl Iterator<Item = [f64; 2]> {
    (0..20).flat_map(|i| (0..12).map(move |j| [2.0 + 5.0 * f64::from(i), 2.0 + 5.0 * f64::from(j)]))
}

#[test]
fn a_point_between_five() {
    let p = [0.5, 0.25, 0.0];
    let smooth = Scattered::new(&SQUARE, How::Smooth, Some(2.0)).unwrap();
    assert!((smooth.at(p).unwrap() - 0.779_172_060_5).abs() < 1e-9);
    // By distance with a reach of 1.
    let far = SQUARE.iter().map(|r| {
        let d = norm(sub(p, [r[0], r[1], r[2]]));
        (d, r[3])
    });
    assert!((mean(far, 1.0).unwrap() - 0.876_465_211_9).abs() < 1e-9);
    // Halfway to the middle, straight.
    let linear = Scattered::new(&SQUARE, How::Linear, None).unwrap();
    assert!((linear.at(p).unwrap() - 0.5).abs() < 1e-12);
    assert_eq!(linear.at([1.2, 0.5, 0.0]), None);
    // At a point of the table its own value.
    let by_distance = Scattered::new(&SQUARE, How::Distance, None).unwrap();
    assert_eq!(by_distance.at([0.5, 0.5, 0.0]), Some(1.0));
}

#[test]
fn an_even_table_stays_even_and_a_slope_a_slope() {
    let even = loose(|_, _| 7.25);
    for how in [How::Nearest, How::Distance, How::Linear, How::Smooth] {
        let own = Scattered::new(&even, how, None).unwrap();
        for [x, y] in asked() {
            let v = own.at([x, y, 5.0]).unwrap();
            assert!((v - 7.25).abs() < 1e-10, "{how:?} {v}");
        }
    }
    let slope = |x: f64, y: f64| 1.0 + 0.02 * x - 0.01 * y;
    let rows = loose(slope);
    let off = |how| {
        let own = Scattered::new(&rows, how, None).unwrap();
        let each = asked().map(|[x, y]| (own.at([x, y, 5.0]).unwrap() - slope(x, y)).abs());
        each.fold(0.0, f64::max)
    };
    assert!(off(How::Linear) < 1e-12);
    assert!(off(How::Smooth) < 1e-10);
    assert!(off(How::Nearest) > 1e-3 && off(How::Distance) > 1e-3);
}

/// Many points on one circle at a time.
#[test]
fn triangles_cover_a_grid() {
    let rows: Vec<[f64; 4]> = (0..11)
        .flat_map(|i| (0..7).map(move |j| [f64::from(i), 0.0, f64::from(j), f64::from(i + 2 * j)]))
        .collect();
    let own = Scattered::new(&rows, How::Linear, None).unwrap();
    for i in 0..40 {
        for j in 0..24 {
            let (x, z) = (0.25 * f64::from(i), 0.25 * f64::from(j));
            let v = own.at([x, 0.0, z]);
            assert!(v.is_some_and(|v| (v - x - 2.0 * z).abs() < 1e-9), "{x} {z}");
        }
    }
}

#[test]
fn rows_that_mean_nothing_are_named() {
    let of = |rows: &[[f64; 4]], how| Scattered::new(rows, how, None).err();
    assert_eq!(of(&[], How::Nearest), Some(ScatterFault::Empty));
    let mut rows = SQUARE.to_vec();
    rows.push([1.0, 1.0, 0.0, 2.0]);
    assert_eq!(of(&rows, How::Distance), Some(ScatterFault::Twice(3, 5)));
    rows[5][3] = f64::NAN;
    assert_eq!(of(&rows, How::Distance), Some(ScatterFault::NotFinite(5)));
    let line = |i: i32| [f64::from(i), 0.0, 0.0, f64::from(i)];
    let line: Vec<[f64; 4]> = (0..5).map(line).collect();
    assert_eq!(of(&line, How::Linear), Some(ScatterFault::NotFlat));
    // The smooth one goes along the line.
    let own = Scattered::new(&line, How::Smooth, None).unwrap();
    assert!((own.at([2.5, 0.0, 0.0]).unwrap() - 2.5).abs() < 1e-10);
    // One point is the same everywhere.
    for how in [How::Nearest, How::Distance, How::Smooth] {
        let own = Scattered::new(&[[1.0, 2.0, 3.0, 4.0]], how, None).unwrap();
        assert!(
            (own.at([9.0, 9.0, 9.0]).unwrap() - 4.0).abs() < 1e-12,
            "{how:?}"
        );
    }
}

#[test]
fn own_directions_of_a_matrix() {
    let own = own_directions([[2.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 0.0, 5.0]]);
    let values = own.map(|o| o.0);
    assert!((values[0] - 5.0).abs() < 1e-14);
    assert!((values[1] - 3.0).abs() < 1e-14 && (values[2] - 1.0).abs() < 1e-14);
    let d = own[1].1;
    assert!((d[0] - d[1]).abs() < 1e-14 && d[2].abs() < 1e-14);
}
