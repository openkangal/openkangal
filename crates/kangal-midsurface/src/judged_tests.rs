// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shells put together by hand, judged.

use super::*;
use crate::Cell;

/// Squares of `size` in rows from `x`, one deep, bent by `turn` degrees from one to
/// the next about y.
fn strip(points: &mut Vec<DVec3>, x: f64, size: f64, count: usize, turn: f64) -> Vec<[u32; 4]> {
    let first = points.len() as u32;
    let (mut at, mut way) = (DVec3::X * x, 0.0f64);
    for n in 0..=count {
        points.extend([at, at + DVec3::Y * size]);
        if n < count {
            at += DVec3::new(way.cos(), 0.0, -way.sin()) * size;
            way += turn.to_radians();
        }
    }
    (0..count as u32)
        .map(|n| [0, 2, 3, 1].map(|k| first + 2 * n + k))
        .collect()
}

fn shell(points: Vec<DVec3>, squares: &[[u32; 4]], thick: f64) -> Midsurface {
    let count = 2 * squares.len();
    Midsurface {
        points,
        triangles: (squares.iter())
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
            .collect(),
        cells: (squares.iter().zip(0u32..))
            .map(|(s, n)| Cell {
                corners: *s,
                halves: [2 * n, 2 * n + 1],
            })
            .collect(),
        thickness: vec![thick; count],
        drawn: vec![thick; count],
        offsets: vec![0.0; count],
        tops: vec![0; count],
        bottoms: vec![None; count],
        ties: Vec::new(),
        left: Vec::new(),
        volume: 1.0,
    }
}

#[test]
fn squares_are_good() {
    let mut points = Vec::new();
    let own = strip(&mut points, 0.0, 5.0, 4, 0.0);
    let all = shell(points, &own, 2.0).judged();
    assert!(all.cells.iter().all(|c| c.grade() == Grade::Good));
    assert!(all.cells.iter().all(|c| (c.slender - 2.5).abs() < 1e-9));
    // Ten sides around a strip of four squares.
    assert_eq!((all.pieces, all.ends.len(), all.torn.len()), (1, 10, 0));
}

/// Each square turns by the mean of its two neighbours.
#[test]
fn a_coarse_bend_is_doubtful() {
    let mut points = Vec::new();
    let own = strip(&mut points, 0.0, 5.0, 5, 24.0);
    let all = shell(points, &own, 1.0).judged();
    let c = all.cells[2];
    assert!((c.bend - 24.0).abs() < 1e-6, "{}", c.bend);
    assert_eq!((c.worst().0, c.grade()), (Look::Bend, Grade::Doubtful));
}

#[test]
fn a_gap_is_seen() {
    let pieces = |gap: f64| {
        let mut points = Vec::new();
        let mut own = strip(&mut points, 0.0, 5.0, 2, 0.0);
        own.extend(strip(&mut points, 10.0 + gap, 5.0, 2, 0.0));
        let all = shell(points, &own, 1.0).judged();
        (all.pieces, all.torn.len())
    };
    assert_eq!(pieces(1.0), (2, 2));
    assert_eq!(pieces(4.0), (2, 0));
}

#[test]
fn what_is_worst_is_named() {
    let of = |angles, aspect, slender| CellJudged {
        corners: 4,
        shape: CellShape {
            angles,
            aspect,
            warp: 0.0,
        },
        bend: 0.0,
        slender,
    };
    assert_eq!(of([5.0, 120.0], 1.0, 3.0).worst().0, Look::SmallestAngle);
    assert_eq!(of([5.0, 120.0], 1.0, 3.0).grade(), Grade::Bad);
    assert_eq!(of([90.0, 90.0], 20.0, 3.0).worst().0, Look::Aspect);
    // Short cells are never bad.
    assert_eq!(of([90.0, 90.0], 1.0, 0.01).grade(), Grade::Doubtful);
}
