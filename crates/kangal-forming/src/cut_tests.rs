// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cuts along a line: areas by hand, and strains that stay.

use super::Cut;
use crate::shapes::{near, plain, quarter};
use crate::sheet::Sheet;
use crate::Blank;
use glam::DVec3;
use std::f64::consts::PI;

fn right_of(x: f64) -> Cut {
    Cut {
        line: vec![[x, -99.0], [99.0, -99.0], [99.0, 99.0], [x, 99.0]],
        inside_stays: true,
    }
}

fn area(sheet: &Sheet) -> f64 {
    sheet.cells.iter().map(|c| c.patch.area).sum()
}

/// The triangle (0,0) (4,0) (0,3) of area 6, cut at x = 1.2: 0.7² of it lies beyond.
#[test]
fn a_triangle_is_cut_in_three() {
    let blank = Blank {
        points: vec![[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]],
        triangles: vec![[0, 1, 2]],
        thickness: 0.1,
        mirrors: Vec::new(),
    };
    let metal = plain(100.0);
    let new = || Sheet::new(&blank, &metal, 5, Some(1)).unwrap();
    let mut far = new();
    far.cells[0].memory[2].plastic = 0.123;
    let made = far.cut(&right_of(1.2), 1.0, 3).unwrap();
    near(area(&far), 6.0 * 0.49, 1e-9);
    assert_eq!((far.cells.len(), far.gone.len(), made.len()), (1, 2, 5));
    assert_eq!(far.cells[0].memory[2].plastic, 0.123);
    assert!(far.gone.iter().all(|g| g.1 == 3));
    // The other side, as what is left of a hole.
    let mut close = new();
    let hole = Cut {
        inside_stays: false,
        ..right_of(1.2)
    };
    close.cut(&hole, 1.0, 0).unwrap();
    near(area(&close), 6.0 * 0.51, 1e-9);
    assert_eq!(close.cells.len(), 2);
    // Nothing is left of it.
    assert!(new().cut(&right_of(50.0), 1.0, 0).is_err());
}

/// A stretched and domed quarter with a round line through it: the area is that of
/// the circle, no strain changes, and nothing begins to move where nothing pushed.
#[test]
fn a_round_line_leaves_a_disc_with_its_strains() {
    let metal = plain(100.0);
    let blank = quarter(20.0, 8, 1.0);
    let mut sheet = Sheet::new(&blank, &metal, 5, Some(1)).unwrap();
    let round: Vec<[f64; 2]> = (0..180)
        .map(|k| (2.0 * PI * f64::from(k) / 180.0).sin_cos())
        .map(|(s, c)| [13.0 * c, 13.0 * s])
        .collect();
    let disc = Cut {
        line: round,
        inside_stays: true,
    };
    let mut flat = Sheet::new(&blank, &metal, 5, Some(1)).unwrap();
    flat.cut(&disc, 1.0, 0).unwrap();
    near(area(&flat), 0.25 * PI * 169.0, 0.01);
    let mut forces = vec![DVec3::ZERO; flat.at.len()];
    flat.resist(&mut forces).unwrap();
    assert!(forces.iter().all(|f| f.length() < 1e-6));

    // Alike everywhere, so that every piece can be held against the whole.
    for p in &mut sheet.at {
        *p = DVec3::new(1.1 * p.x, 1.05 * p.y, 0.0);
    }
    let mut forces = vec![DVec3::ZERO; sheet.at.len()];
    (0..3).for_each(|_| sheet.resist(&mut forces).unwrap());
    let strain = sheet.look(&sheet.cells[0]).unwrap().layers[2].strain;
    let made = sheet.cut(&disc, 1.0, 0).unwrap();
    assert_eq!(made.len(), sheet.at.len());
    for c in &sheet.cells {
        let own = sheet.look(c).unwrap().layers[2].strain;
        assert!(own.iter().zip(strain).all(|(a, b)| (a - b).abs() < 1e-9));
    }
    // Every node is where its two old ones say.
    let rim = sheet.used();
    let most = (sheet.at.iter().zip(rim).filter(|p| p.1))
        .map(|(p, _)| p.x.hypot(p.y))
        .fold(0.0, f64::max);
    near(most, 13.0, 1e-3);
}

/// A line that falls onto a standing wall is refused.
#[test]
fn a_line_along_a_wall_is_refused() {
    let metal = plain(100.0);
    let blank = quarter(20.0, 8, 1.0);
    let mut sheet = Sheet::new(&blank, &metal, 5, Some(1)).unwrap();
    for p in &mut sheet.at {
        let r = p.x.hypot(p.y);
        let more = (r - 10.0).max(0.0);
        let part = (10.0 + 0.02 * more) / r.max(1e-9);
        if more > 0.0 {
            *p = DVec3::new(part * p.x, part * p.y, -more);
        }
    }
    let square = Cut {
        line: vec![[-10.1, -10.1], [7.12, -10.1], [7.12, 7.12], [-10.1, 7.12]],
        inside_stays: true,
    };
    assert!(sheet.cut(&square, 1.0, 0).is_err());
}
