// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts laid on sheets: rectangles fill them, nothing lies on another, the
//! same parts lie the same way.

use crate::nest::{apart, least, nest, Ask, Nest, Shape, Turns};
use glam::DVec2;
use kangal_kernel::profile::{circle_points, Loop, LoopKind, Region};

pub(super) fn ask(length: f64, width: f64) -> Ask {
    Ask {
        sheet: DVec2::new(length, width),
        gap: 0.0,
        border: 0.0,
        turns: Turns::Quarter,
        openings: false,
        tries: 0,
    }
}

pub(super) fn polygon(points: &[(f64, f64)]) -> Shape {
    let n = points.len();
    let points = points.iter().map(|p| DVec2::new(p.0, p.1)).collect();
    Shape::of(&Region {
        outer: Loop::polygon(points, (0..n).collect()),
        holes: Vec::new(),
    })
}

pub(super) fn rectangle(a: f64, b: f64) -> Shape {
    polygon(&[(0.0, 0.0), (a, 0.0), (a, b), (0.0, b)])
}

fn circle(radius: f64) -> Loop {
    let center = DVec2::ZERO;
    Loop {
        points: circle_points(center, radius),
        kind: LoopKind::Circle { center, radius },
        src: vec![0],
        segs: Vec::new(),
    }
}

/// Nothing nearer than asked, by the outlines themselves.
pub(super) fn sound(ask: &Ask, shapes: &[Shape], made: &Nest) {
    let [gap, border] = least(ask, shapes, &made.laid);
    assert!(gap.is_none_or(|g| g > ask.gap - 1e-5), "{gap:?}");
    assert!(border.is_some_and(|b| b > ask.border - 1e-5), "{border:?}");
}

#[test]
fn equal_rectangles_fill_the_sheet() {
    let shapes = [rectangle(100.0, 50.0)];
    let ask1 = ask(1000.0, 500.0);
    let made = nest(&ask1, &shapes, &[100]);
    assert_eq!((made.sheets, made.left.len()), (1, 0));
    assert!((made.share - 1.0).abs() < 1e-9);
    sound(
        &Ask {
            gap: -1.0,
            ..ask1.clone()
        },
        &shapes,
        &made,
    );
    // With a gap and a border: 9 x 9 of 100 x 45 at 10 and 5, by hand.
    let gapped = Ask {
        gap: 10.0,
        border: 5.0,
        turns: Turns::None,
        ..ask(
            9.0 * 100.0 + 8.0 * 10.0 + 10.0,
            9.0 * 45.0 + 8.0 * 10.0 + 10.0,
        )
    };
    let shapes = [rectangle(100.0, 45.0)];
    let made = nest(&gapped, &shapes, &[82]);
    assert_eq!(made.sheets, 2, "81 on the first, one on the next");
    assert_eq!(made.laid.iter().filter(|l| l.sheet == 0).count(), 81);
    sound(&gapped, &shapes, &made);
}

#[test]
fn angles_lie_in_each_other_and_nothing_overlaps() {
    let el = [
        (0.0, 0.0),
        (120.0, 0.0),
        (120.0, 30.0),
        (30.0, 30.0),
        (30.0, 90.0),
        (0.0, 90.0),
    ];
    let shapes = [
        polygon(&el),
        polygon(&[(0.0, 0.0), (70.0, 0.0), (35.0, 60.0)]),
        Shape::of(&Region {
            outer: circle(22.0),
            holes: Vec::new(),
        }),
    ];
    let mut job = Ask {
        gap: 4.0,
        border: 8.0,
        tries: 10,
        ..ask(700.0, 400.0)
    };
    let made = nest(&job, &shapes, &[8, 8, 8]);
    assert!(made.left.is_empty());
    assert_eq!(made.laid.len(), 24);
    sound(&job, &shapes, &made);
    // More than the boxes around them could: they do lie in each other.
    assert!(made.share_boxes > made.share_cut);
    assert_eq!(nest(&job, &shapes, &[8, 8, 8]), made, "always the same");
    job.tries = 0;
    let first = nest(&job, &shapes, &[8, 8, 8]);
    assert!(made.share_cut >= first.share_cut - 1e-9, "tries only help");
}

#[test]
fn a_part_lies_in_an_opening_only_when_allowed() {
    let ring = Shape::of(&Region {
        outer: Loop::polygon(
            [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]
                .map(|p| DVec2::new(p.0, p.1))
                .to_vec(),
            (0..4).collect(),
        ),
        holes: vec![Loop::polygon(
            [(10.0, 10.0), (10.0, 90.0), (90.0, 90.0), (90.0, 10.0)]
                .map(|p| DVec2::new(p.0, p.1))
                .to_vec(),
            (0..4).collect(),
        )],
    });
    let shapes = [ring, rectangle(60.0, 60.0)];
    let mut job = Ask {
        gap: 5.0,
        ..ask(100.0, 100.0)
    };
    assert_eq!(nest(&job, &shapes, &[1, 1]).sheets, 2);
    job.openings = true;
    let made = nest(&job, &shapes, &[1, 1]);
    assert_eq!(made.sheets, 1);
    sound(&job, &shapes, &made);
}

#[test]
fn what_is_too_large_is_left_and_named() {
    let shapes = [rectangle(300.0, 20.0), rectangle(50.0, 50.0)];
    let made = nest(&ask(200.0, 200.0), &shapes, &[2, 3]);
    assert_eq!(made.left, vec![0, 0]);
    assert_eq!(made.laid.len(), 3);
}

#[test]
fn the_distance_of_two_shapes_is_measured() {
    let a = rectangle(10.0, 10.0);
    let moved = |x: f64| polygon(&[(x, 0.0), (x + 10.0, 0.0), (x + 10.0, 10.0), (x, 10.0)]);
    assert!((apart(&a, &moved(13.0)) - 3.0).abs() < 1e-12);
    assert_eq!(apart(&a, &moved(5.0)), 0.0);
    assert_eq!(apart(&a, &a.clone()), 0.0, "one on the other");
}

/// Five pieces of 200, 60 or 40 wide, on a roll of 60: none beside another. Their
/// sides have points on them that are off by rounding, as flattened plies have.
#[test]
fn points_along_the_sides_do_not_let_parts_lie_on_each_other() {
    let shaken = |wide: f64, seed: usize| {
        let off = |k: usize| 1e-14 * (((k * 7 + seed * 5) % 11) as f64 - 5.0);
        let mut points = Vec::new();
        for k in 0..10 {
            let t = k as f64 / 10.0;
            let sides = [
                (200.0 * t, 0.0),
                (200.0, wide * t),
                (200.0 * (1.0 - t), wide),
                (0.0, wide * (1.0 - t)),
            ];
            for (n, p) in sides.into_iter().enumerate() {
                points.push((n, k, DVec2::new(p.0 + off(4 * k + n), p.1 + off(9 * k + n))));
            }
        }
        points.sort_by_key(|p| (p.0, p.1));
        Shape {
            outer: points.into_iter().map(|p| p.2).collect(),
            holes: Vec::new(),
            sag: 0.0,
            hole_sag: 0.0,
            area: 200.0 * wide,
        }
    };
    let wide = [60.0, 40.0, 60.0, 60.0, 40.0];
    let shapes: Vec<Shape> = (wide.iter().enumerate())
        .map(|(n, w)| shaken(*w, n))
        .collect();
    let job = Ask {
        gap: 5.0,
        turns: Turns::Half,
        tries: 20,
        ..ask(1100.0, 60.01)
    };
    let made = nest(&job, &shapes, &[1; 5]);
    assert_eq!((made.sheets, made.left.len()), (1, 0));
    sound(&job, &shapes, &made);
    let ends = made.laid.iter();
    let ends = ends.map(|l| shapes[l.part].turned(l.turn).extent()[1].x + l.at.x);
    let long = ends.fold(0.0, f64::max);
    assert!((long - 1020.0).abs() < 1e-3, "{long}");
}
