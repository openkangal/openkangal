// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{chains, straight};
use crate::area::{Area, Loop, Side};
use crate::cloth::Cloth;
use crate::error::LayupError;
use crate::net::Drape;
use crate::rosette::Rosette;
use crate::test_skins::*;
use glam::DVec3;
use kangal_kernel::curve::{Curve, Line};

const CLOSE: f64 = 0.01;

fn across(x: f64, y: [f64; 2]) -> Side {
    Side {
        points: vec![v(x, y[0], 0.0), v(x, y[1], 0.0)],
    }
}

/// Twice the area in the plane z = 0, holes taken off.
fn size(area: &Area) -> f64 {
    let ring = |l: &Loop| {
        let p: Vec<DVec3> = l.points().collect();
        let next = p.iter().cycle().skip(1);
        0.5 * p.iter().zip(next).map(|(a, b)| a.cross(*b).z).sum::<f64>()
    };
    area.loops.iter().map(ring).sum()
}

#[test]
fn a_cut_from_edge_to_edge_makes_two_pieces() {
    let s = skin(&plate(100.0, 60.0));
    let whole = rectangle(&s, [0.0, 100.0], [0.0, 60.0]);
    let pieces = whole
        .divided(&s, &across(30.0, [-5.0, 65.0]), CLOSE)
        .unwrap();
    let mut sizes: Vec<f64> = pieces.iter().map(size).collect();
    sizes.sort_by(f64::total_cmp);
    assert_eq!(sizes.len(), 2);
    close(sizes[0], 1800.0, 1.0);
    close(sizes[1], 4200.0, 1.0);
    // Beside the ply it cuts nothing, and it may not end within it.
    let beside = whole.divided(&s, &across(130.0, [0.0, 60.0]), CLOSE);
    assert_eq!(beside.unwrap(), [whole.clone()]);
    let short = whole.divided(&s, &across(30.0, [-5.0, 40.0]), CLOSE);
    assert!(matches!(short, Err(LayupError::CutEnds { at }) if (at.y - 40.0).abs() < 1.0));
}

#[test]
fn holes_stay_with_their_piece_or_are_cut() {
    let s = skin(&plate(100.0, 60.0));
    let ring = |x: [f64; 2], y: [f64; 2]| {
        let corners = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[i, j]| v(x[i], y[j], 0.0));
        Loop::through(&s, &corners, 5.0).unwrap()
    };
    let outer = ring([0.0, 100.0], [0.0, 60.0]);
    let area = Area::new(&s, vec![outer, ring([60.0, 80.0], [20.0, 40.0])]).unwrap();
    let beside = area.divided(&s, &across(30.0, [0.0, 60.0]), CLOSE).unwrap();
    let mut loops: Vec<usize> = beside.iter().map(|a| a.loops.len()).collect();
    loops.sort_unstable();
    assert_eq!(loops, [1, 2]);
    let through = area.divided(&s, &across(70.0, [0.0, 60.0]), CLOSE).unwrap();
    assert_eq!(through.len(), 2);
    for piece in &through {
        assert_eq!(piece.loops.len(), 1);
    }
    close(through.iter().map(size).sum(), 5600.0, 1.0);
}

#[test]
fn curves_that_meet_are_one_cut() {
    let s = skin(&plate(100.0, 60.0));
    let line = |a: DVec3, b: DVec3| (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]);
    let middle = v(40.0, 30.0, 0.0);
    let two = [
        line(v(60.0, 60.0, 0.0), middle),
        line(v(40.0, 0.0, 0.0), middle),
    ];
    let found = chains(&s, &two, CLOSE).unwrap();
    assert_eq!(found.len(), 1);
    close(found[0].length(), 30.0 + 1300f64.sqrt(), 1e-6);
}

/// A cap up to 80 degrees from the pole shears its cloth far. In four pieces,
/// each laid from its own middle, it does so much less.
#[test]
fn pieces_of_a_cap_shear_less() {
    let r = 50.0;
    let s = skin(&sphere(r));
    let rim = |around: f64| {
        let (down, around) = (80f64.to_radians(), around.to_radians());
        r * v(
            down.cos(),
            down.sin() * around.cos(),
            down.sin() * around.sin(),
        )
    };
    let corners: Vec<DVec3> = (0..72).map(|n| rim(5.0 * f64::from(n))).collect();
    let cap = Area::new(&s, vec![Loop::through(&s, &corners, 1.0).unwrap()]).unwrap();
    let (pole, y) = (v(r, 0.0, 0.0), Rosette::Direction(DVec3::Y));
    let from = |at: DVec3| {
        let spot = s.at(at, None);
        Ok(Drape {
            seed: spot.point,
            along: y.direction(&spot, 0.0)?,
            mesh: 2.5,
        })
    };
    let one = Cloth::lay(&s, vec![cap.clone()], |_| from(pole)).unwrap();

    let mut pieces = vec![cap.clone()];
    for angle in [0.0, 90.0] {
        let cut = straight(&s, &cap, &y, pole, angle, CLOSE).unwrap();
        let each = pieces.iter().map(|p| p.divided(&s, &cut, CLOSE).unwrap());
        pieces = each.flatten().collect();
    }
    assert_eq!(pieces.len(), 4);
    let middle = |piece: &Area| from(piece.loops[0].points().sum::<DVec3>());
    let four = Cloth::lay(&s, pieces, middle).unwrap();
    assert!(four.places().unwrap().is_empty());
    let most = |c: &Cloth| c.largest_shear().unwrap().0;
    assert!(most(&one) > 40.0 && most(&four) < 30.0);
    // Each place is asked of its own piece.
    let spot = s.at(rim(40.0), None);
    let own = four.at(&spot);
    assert!(own.area.contains(spot.point, spot.normal));
}
