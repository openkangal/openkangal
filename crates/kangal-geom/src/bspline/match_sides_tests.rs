// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sides solved together, against a surface that was cut in pieces.

use super::*;

/// Numbers between -1 and 1 that look like chance and are always the same.
fn noise(seed: u64) -> impl FnMut() -> f64 {
    let mut x = seed;
    move || {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (x >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// Three by three cubic patches over a grid of 10, with heights up to 6.
fn nine() -> BsplineSurface {
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    let mut z = noise(3);
    let points = (0..36)
        .map(|k| DVec3::new(10.0 * (k / 6) as f64, 10.0 * (k % 6) as f64, 6.0 * z()))
        .collect();
    BsplineSurface::new([3, 3], [knots.clone(), knots], [6, 6], points, None).unwrap()
}

fn disturbed(s: &BsplineSurface, by: f64) -> BsplineSurface {
    let mut z = noise(11);
    let points = (s.points().iter())
        .map(|p| *p + DVec3::new(z(), z(), z()) * by)
        .collect();
    let knots = [s.knots(0).to_vec(), s.knots(1).to_vec()];
    BsplineSurface::new(s.degree(), knots, s.count(), points, None).unwrap()
}

/// The rim of the middle patch at `side`; `twist` turns the slope along it.
fn around(all: &BsplineSurface, side: Side, twist: f64) -> impl Fn(f64) -> Option<[DVec3; 3]> + '_ {
    move |t| {
        let (dir, end) = place_of(side);
        let mut uv = DVec2::splat(1.0 + t);
        uv[dir] = if end { 2.0 } else { 1.0 };
        let d = all.ders2(uv);
        let sign = if end { -1.0 } else { 1.0 };
        let across = d[1 + dir] * sign + DVec3::Z * (twist * t);
        Some([d[0], across, d[[3, 5][dir]]])
    }
}

const SIDES: [Side; 4] = [Side::UMin, Side::UMax, Side::VMin, Side::VMax];

fn matched(order: usize, twist: f64) -> (BsplineSurface, MatchedSides) {
    let all = nine();
    let middle = all.sub_patch([1.0, 2.0], [1.0, 2.0]).unwrap();
    let rims = SIDES.map(|s| around(&all, s, if s == Side::UMin { twist } else { 0.0 }));
    let goals: Vec<SideGoal> = (SIDES.iter().zip(&rims))
        .map(|(&side, rim)| SideGoal {
            side,
            order,
            tension: 1.0,
            rim,
            breaks: Vec::new(),
            degree: 3,
        })
        .collect();
    let start = disturbed(&middle, 2.0);
    let made = match_sides(&start, &goals, Give::default()).unwrap();
    (middle, made)
}

/// The middle one of seven cubic functions over four even spans.
fn middle_share(t: f64) -> f64 {
    let s = 4.0 * t.min(1.0 - t);
    match s < 1.0 {
        true => s.powi(3) / 6.0,
        false => (1.0 + 3.0 * (s - 1.0) * (1.0 + (s - 1.0) * (2.0 - s))) / 6.0,
    }
}

/// Up to the tangent plane the sides say where all of its 4 by 4 points are. The bend of four
/// sides needs six rows, halved spans have seven: the point in the middle is free and goes with
/// the evenest change, which leaves it 0.049118 off (worked out apart).
#[test]
fn a_patch_cut_out_comes_back_from_its_four_sides() {
    for order in [1, 2] {
        let (middle, made) = matched(order, 0.0);
        for k in 0..=100 {
            let uv = DVec2::new((k / 11) as f64, (k % 11) as f64) / 10.0 + DVec2::ONE;
            let off = made.surface.eval(uv).distance(middle.eval(uv));
            let free = match order {
                1 => 0.0,
                _ => 0.049_118 * middle_share(uv.x - 1.0) * middle_share(uv.y - 1.0),
            };
            assert!((off - free).abs() < 1e-5, "{off} at {uv}, order {order}");
        }
        for c in &made.left {
            assert!(c.gap.value < 1e-6 && c.angle.value < 1e-5, "{c:?}");
        }
    }
}

/// One side's slope turned along it: its neighbour at the corner asks for
/// another tangent plane, which no surface can do. It is told.
#[test]
fn sides_that_disagree_at_a_corner_are_told() {
    let (_, made) = matched(1, 0.5);
    let worst = (made.left.iter())
        .map(|c| c.angle.value)
        .fold(0.0, f64::max);
    assert!(worst > 1e-3, "{worst}");
    // The places are met all the same.
    assert!(made.left.iter().all(|c| c.gap.value < 1e-3));
}

/// Only the rows asked for move.
#[test]
fn the_change_goes_as_deep_as_it_may() {
    let all = nine();
    let rim = |t: f64| {
        let d = all.ders2(DVec2::new(0.0, 3.0 * t));
        Some([d[0] + DVec3::Z * 2.0, d[1], d[3]])
    };
    let goal = SideGoal {
        side: Side::UMin,
        order: 0,
        tension: 1.0,
        rim: &rim,
        breaks: vec![1.0 / 3.0, 2.0 / 3.0],
        degree: 3,
    };
    let give = Give {
        depth: Some(2),
        keep_opposite: false,
    };
    let made = match_sides(&all, &[goal], give).unwrap().surface;
    assert_eq!(made.count(), [6, 6]);
    for k in 0..36 {
        let moved = made.points()[k].distance(all.points()[k]);
        match k / 6 {
            0 => assert!((moved - 2.0).abs() < 1e-5, "{moved}"),
            1 => assert!(moved > 0.1 && moved < 2.0, "{moved}"),
            _ => assert_eq!(moved, 0.0),
        }
    }
}
