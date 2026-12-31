// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{WallMap, WallPiece, WallState, WallTriangle};

/// A square of 100 mm on top of a part, in 20 x 20 pieces, and a second face
/// just below its rim that is much hotter; the same face of another body.
fn state() -> WallState {
    let mut s = WallState::default();
    let n = 20;
    let mut put = |body, face, centre: [f64; 3], area, values: [f64; 6]| {
        s.pieces.push(WallPiece {
            body,
            face,
            centre,
            area,
        });
        s.pressure.push(values[0]);
        s.shear.push([values[1], 0.0, 0.0]);
        s.film.push(values[2]);
        s.around.push(values[3]);
        s.temperature.push(values[4]);
        s.flux.push(values[5]);
    };
    for i in 0..n * n {
        let c = [(i % n) as f64 * 5.0 + 2.5, (i / n) as f64 * 5.0 + 2.5, 0.0];
        let pressure = 0.1 * (1.0 + c[0] / 100.0);
        put(
            0,
            3,
            c,
            [0.0, 0.0, 25.0],
            [pressure, 0.01, 0.05, 293.0, 333.0, -2.0],
        );
    }
    let rim = [2.5, 0.0, -0.1];
    put(
        0,
        4,
        rim,
        [0.0, -1.0, 0.0],
        [9.0, 0.0, 1.0, 500.0, 400.0, 100.0],
    );
    put(
        1,
        3,
        rim,
        [0.0, -1.0, 0.0],
        [7.0, 0.0, 1.0, 600.0, 600.0, 0.0],
    );
    s
}

#[test]
fn a_face_reads_its_own_values_only() {
    let s = state();
    assert!(s.is_sound());
    let map = WallMap::new(&s);
    let p = map.at(0, 3, [2.5, 0.0, 0.0]).unwrap();
    assert!((p.film - 0.05).abs() < 1e-12 && (p.around - 293.0).abs() < 1e-9);
    assert!((p.flux - p.film * (p.around - p.temperature)).abs() < 1e-9);
    assert_eq!(map.at(0, 4, [2.5, 0.0, 0.0]).unwrap().around, 500.0);
    assert_eq!(map.at(1, 3, [2.5, 0.0, 0.0]).unwrap().pressure, 7.0);
    assert!(map.at(0, 5, [0.0; 3]).is_none());
    // On a centre the value of the piece itself.
    let q = map.at(0, 3, [52.5, 52.5, 0.0]).unwrap();
    assert!((q.pressure - 0.1525).abs() < 1e-9);
}

#[test]
fn the_load_adds_up() {
    let mut s = state();
    let map = WallMap::new(&s);
    let mut skin = Vec::new();
    for i in 0..64 {
        let (x, y) = ((i % 8) as f64 * 12.5, (i / 8) as f64 * 12.5);
        let p = |a: f64, b: f64| [x + a * 12.5, y + b * 12.5, 0.0];
        for corners in [
            [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0)],
            [p(0.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
        ] {
            skin.push(WallTriangle {
                body: 0,
                face: 3,
                corners,
            });
        }
    }
    let load = map.load(&skin);
    // Friction 0.01 MPa and a mean pressure of 0.15 MPa on 10,000 mm².
    for (got, want) in load.handed.iter().zip([100.0, 0.0, -1500.0]) {
        assert!((got - want).abs() < 2.0, "{:?}", load.handed);
    }
    s.film.pop();
    assert!(!s.is_sound());
}
