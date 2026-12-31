// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of values over two variables.

use crate::*;

fn near(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-9 * b.abs().max(1e-3),
        "{a} instead of {b}"
    );
}

fn data() -> GridData {
    GridData {
        x: vec![0.0, 0.1, 0.4],
        y: vec![300.0, 500.0],
        values: vec![vec![250.0, 200.0], vec![350.0, 240.0], vec![400.0, 270.0]],
        ..GridData::default()
    }
}

/// `(1-u)(1-v) f00 + u(1-v) f10 + (1-u)v f01 + uv f11`, worked out by hand.
#[test]
fn a_cell_is_linear_along_both() {
    let grid = Grid::try_from(data()).unwrap();
    let got = grid.at(0.025, 350.0).unwrap();
    // u = 0.25, v = 0.25.
    near(
        got.value,
        0.5625 * 250.0 + 0.1875 * 350.0 + 0.1875 * 200.0 + 0.0625 * 240.0,
    );
    near(got.by_x, (0.75 * 100.0 + 0.25 * 40.0) / 0.1);
    near(got.by_y, (0.75 * -50.0 + 0.25 * -110.0) / 200.0);
    for (x, row) in [0.0, 0.1, 0.4].into_iter().zip(&data().values) {
        near(grid.at(x, 300.0).unwrap().value, row[0]);
        near(grid.at(x, 500.0).unwrap().value, row[1]);
    }
}

#[test]
fn the_slopes_are_the_change_of_the_value() {
    for by_logarithm in [false, true] {
        let grid = Grid::try_from(GridData {
            by_logarithm,
            ..data()
        })
        .unwrap();
        let at = |x: f64, y: f64| grid.at(x, y).unwrap().value;
        for (x, y) in [(0.03, 320.0), (0.2, 480.0), (0.39, 400.0)] {
            let got = grid.at(x, y).unwrap();
            let by_x = (at(x + 1e-5, y) - at(x - 1e-5, y)) / 2e-5;
            let by_y = (at(x, y + 1e-2) - at(x, y - 1e-2)) / 2e-2;
            assert!(
                (got.by_x - by_x).abs() < 1e-5 * by_x.abs(),
                "{got:?} {by_x}"
            );
            assert!(
                (got.by_y - by_y).abs() < 1e-5 * by_y.abs(),
                "{got:?} {by_y}"
            );
        }
    }
}

/// Halfway between two speeds on the logarithm lies their geometric mean.
#[test]
fn a_speed_goes_by_its_logarithm() {
    let grid = Grid::try_from(GridData {
        x: vec![0.0],
        y: vec![1.0, 10_000.0],
        values: vec![vec![300.0, 380.0]],
        beside: Beside::Hold,
        by_logarithm: true,
    })
    .unwrap();
    near(grid.at(0.0, 100.0).unwrap().value, 340.0);
    // Held beside it, also where there is no logarithm.
    let still = grid.at(0.7, 0.0).unwrap();
    assert_eq!((still.value, still.by_x, still.by_y), (300.0, 0.0, 0.0));
    assert_eq!(grid.at(0.0, 1e6).unwrap().value, 380.0);
}

#[test]
fn what_is_no_grid_is_refused_also_from_a_file() {
    let grid = Grid::try_from(data()).unwrap();
    assert!(matches!(
        grid.at(0.5, 400.0),
        Err(DataError::OutsideGrid { .. })
    ));
    assert!(grid.at(f64::NAN, 400.0).is_err());
    let mut short = data();
    short.values[1].pop();
    assert_eq!(
        Grid::try_from(short),
        Err(DataError::GridShape { x: 3, y: 2 })
    );
    let mut falls = data();
    falls.y = vec![500.0, 300.0];
    assert_eq!(Grid::try_from(falls), Err(DataError::GridNotRising));
    let mut from_zero = data();
    (from_zero.y[0], from_zero.by_logarithm) = (0.0, true);
    assert_eq!(Grid::try_from(from_zero), Err(DataError::NotPositive(0.0)));
    let text = serde_json::to_string(&grid).unwrap();
    assert_eq!(serde_json::from_str::<Grid>(&text).unwrap(), grid);
    let bad = text.replace("[0.0,0.1,0.4]", "[0.4,0.1,0.0]");
    assert_ne!(bad, text);
    assert!(serde_json::from_str::<Grid>(&bad).is_err());
}
