// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cutters on skins, against distances measured on their own.

use super::chain;
use super::check::worst;
use super::contour::Tips;
use super::cutter::Cutter;
use super::finish::{by_height, by_lines, over};
use super::holder::Holder;
use super::rough::{self, Layers};
use super::skin::{Over, Skin};
use super::stock::Stock;
use crate::mill::{Feeds, Heights};
use crate::moves::Move;
use glam::{DVec2, DVec3};

const HEIGHTS: Heights = Heights {
    travel: 40.0,
    start: 21.0,
};
const FEEDS: Feeds = Feeds {
    cut: 500.0,
    down: 100.0,
};

/// A rough skin of 288 triangles over 40 by 40.
fn hills() -> Vec<[DVec3; 3]> {
    let at = |i: i32, j: i32| {
        let (x, y) = (f64::from(i) / 0.3 - 20.0, f64::from(j) / 0.3 - 20.0);
        let rough = f64::from((i * 7 + j * 13) % 11) / 11.0 - 0.5;
        let z = 4.0 * (x / 5.0).sin() * (y / 6.0).cos() + 0.1 * x + rough;
        DVec3::new(x, y, z)
    };
    let mut out = Vec::new();
    for i in 0..12 {
        for j in 0..12 {
            let c = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            out.push([c[0], c[1], c[2]]);
            out.push([c[0], c[2], c[3]]);
        }
    }
    out
}

/// The top and the sides of a box that stands on z 0.
fn block(lo: DVec3, hi: DVec3) -> Vec<[DVec3; 3]> {
    let c = |i: usize| {
        let pick = |k: usize| if i >> k & 1 == 0 { lo[k] } else { hi[k] };
        DVec3::new(pick(0), pick(1), pick(2))
    };
    let faces = [
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [3, 2, 6, 7],
        [2, 0, 4, 6],
        [1, 3, 7, 5],
    ];
    let two = |f: [usize; 4]| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]];
    faces.into_iter().flat_map(two).map(|t| t.map(c)).collect()
}

fn to_triangle(p: DVec3, t: &[DVec3; 3]) -> f64 {
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
    let mut inside = true;
    let mut least = f64::INFINITY;
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        inside &= (b - a).cross(p - a).dot(n) >= 0.0;
        let s = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        least = least.min(p.distance(a + (b - a) * s));
    }
    match inside {
        true => (p - t[0]).dot(n).abs(),
        false => least,
    }
}

fn places() -> impl Iterator<Item = DVec2> {
    (0..300).map(|k| {
        let part = |by: f64| (f64::from(k) * by).fract() * 30.0 - 15.0;
        DVec2::new(part(0.618_034), part(0.414_214))
    })
}

#[test]
fn a_ball_that_rests_touches_and_does_not_go_in() {
    let t = hills();
    let skin = Skin::new(t.clone());
    for p in places() {
        let rest = skin.rest(p, &Cutter::ball(5.0)).unwrap();
        let middle = p.extend(rest.tip + 5.0);
        let near = t.iter().map(|t| to_triangle(middle, t));
        let near = near.fold(f64::INFINITY, f64::min);
        assert!((near - 5.0).abs() < 1e-9, "{near} at {p}");
    }
}

/// A rounded cutter is a ball that goes round on a disc: over all of its rim and
/// its flat no place asks for more, and one asks for as much.
#[test]
fn a_rounded_cutter_is_the_highest_of_its_balls() {
    let skin = Skin::new(hills());
    let whole = Cutter::new(10.0, 2.0);
    for p in places().take(60) {
        let tip = skin.rest(p, &whole).unwrap().tip;
        let mut most = f64::NEG_INFINITY;
        for ring in 0..=6 {
            for turn in 0..180 {
                let a = f64::from(turn) * 2f64.to_radians();
                let q = p + DVec2::from_angle(a) * (0.5 * f64::from(ring));
                most = most.max(skin.rest(q, &Cutter::ball(2.0)).unwrap().tip);
            }
        }
        assert!(tip >= most - 1e-9 && tip - most < 0.06, "{tip} {most}");
    }
}

fn on(skin: &Skin, cutter: Cutter, left: f64) -> Over<'_> {
    Over {
        skin,
        cutter,
        left,
        away: None,
        lowest: -8.0,
    }
}

fn after(moves: &[Move], cutter: &Cutter) -> Stock {
    let side = DVec2::splat(20.0);
    let mut stock = Stock::new(-side, side, 19.0, 0.25);
    assert!(stock.run(moves, cutter).is_empty(), "a rapid move in metal");
    stock
}

#[test]
fn what_stays_after_layers_is_less_than_one_of_them() {
    let skin = Skin::new(hills());
    let cutter = Cutter::new(10.0, 0.0);
    let over = on(&skin, cutter, 0.5);
    let side = DVec2::splat(20.0);
    let tips = Tips::new(over, -side - 5.0, side + 5.0, 0.5);
    for (apart, angle, ramp) in [(8.0, 0.0, Some(0.1)), (6.0, 0.6, None)] {
        let layers = Layers {
            top: 19.0,
            lo: -side,
            hi: side,
            apart,
            angle,
            ramp,
            climb: true,
            sag: 0.02,
        };
        let zs = rough::heights(19.0, -8.0, 4.0, &[]);
        let all = rough::moves(&tips, &over, &zs, &layers, HEIGHTS, FEEDS);
        assert_eq!(worst(&all, &skin, &cutter, 0.03), None);
        let stock = after(&all, &cutter);
        // The lowest this cutter could make it, place by place.
        let mut ideal = Stock::new(-side, side, 19.0, 0.25);
        for i in 0..=200 {
            for j in 0..=200 {
                let p = -side - 5.0 + DVec2::new(f64::from(i), f64::from(j)) * 0.25;
                ideal.cut(p.extend(over.tip(p)), &cutter);
            }
        }
        for (k, (is, best)) in stock.heights.iter().zip(&ideal.heights).enumerate() {
            let p = stock.place(k % stock.size[0], k / stock.size[0]);
            assert!(is - best < 4.0 + 0.3, "{} over at {p}", is - best);
            let part = skin.rest(p, &Cutter::ball(1e-6)).unwrap().tip;
            assert!(is - part > 0.5 - 0.03, "{} left at {p}", is - part);
        }
    }
}

#[test]
fn floors_get_a_layer_of_their_own() {
    let t = block(DVec3::ZERO, DVec3::new(30.0, 20.0, 9.0));
    let skin = Skin::new(t);
    assert_eq!(skin.flats(80.0), [9.0]);
    let zs = rough::heights(19.0, 0.5, 4.0, &[9.5]);
    assert_eq!(zs, [15.0, 11.0, 9.5, 7.0, 3.0, 0.5]);
}

/// Lines and heights over the hills: nowhere in the part, and on it at every
/// line within the distance asked for.
#[test]
fn a_ball_goes_over_the_skin_and_not_into_it() {
    let skin = Skin::new(hills());
    let cutter = Cutter::ball(3.0);
    let over = on(&skin, cutter, 0.0);
    let side = DVec2::splat(20.0);
    let lines = by_lines(&over, -side, side, 0.3, 2.0, 0.005);
    assert!(lines.len() > 20);
    let link = |_: DVec3, _: DVec3| None;
    let all = chain::moves(vec![lines.clone()], &link, HEIGHTS, FEEDS, true);
    assert_eq!(worst(&all, &skin, &cutter, 0.02), None);
    for p in lines.iter().flat_map(|c| &c.points) {
        assert!((over.tip(DVec2::new(p.x, p.y)) - p.z).abs() < 1e-9);
    }
    // Lower by a little it is in it, and the look at it says so.
    let low = |m: &Move| match m {
        Move::Line { to, feed } => Move::Line {
            to: *to - DVec3::Z * 0.1,
            feed: *feed,
        },
        m => m.clone(),
    };
    let sunk: Vec<Move> = all.iter().map(low).collect();
    let found = worst(&sunk, &skin, &cutter, 0.02).unwrap();
    assert!(found.deep > 0.05, "{found:?}");

    let tips = Tips::new(over, -side, side, 0.5);
    let ways = by_height(&tips, -5.0, 1.0, 0.005);
    assert!(ways.iter().flatten().count() > 5);
    let all = chain::moves(ways, &link, HEIGHTS, FEEDS, false);
    assert_eq!(worst(&all, &skin, &cutter, 0.02), None);
}

/// Round a block 30 by 20 at half its height: a rectangle with rounds of the
/// radius of the ball, whichever way the grid lies.
#[test]
fn the_border_round_a_block_is_as_long_as_by_hand() {
    let skin = Skin::new(block(DVec3::ZERO, DVec3::new(30.0, 20.0, 12.0)));
    let over = Over {
        lowest: 0.0,
        ..on(&skin, Cutter::new(8.0, 0.0), 0.0)
    };
    let (lo, hi) = (DVec2::splat(-10.0), DVec2::new(41.3, 30.7));
    let ways = Tips::new(over, lo, hi, 0.7).borders(6.0, 0.001);
    assert_eq!(ways.len(), 1);
    assert!(ways[0].closed);
    let p = &ways[0].points;
    let long: f64 = p.windows(2).map(|p| p[0].distance(p[1])).sum();
    let by_hand = 100.0 + 8.0 * std::f64::consts::PI;
    assert!((long - by_hand).abs() < 0.02, "{long} {by_hand}");
    // What is free lies on the left: with the clock round the block.
    let area: f64 = p.windows(2).map(|p| 0.5 * p[0].perp_dot(p[1])).sum();
    assert!(area < 0.0);
}

#[test]
fn a_wide_holder_beside_a_wall_is_found() {
    let skin = Skin::new(block(DVec3::ZERO, DVec3::new(30.0, 20.0, 50.0)));
    let cutter = Cutter::ball(3.0);
    let over = Over {
        lowest: 0.0,
        ..on(&skin, cutter, 0.0)
    };
    let way = over_wall(&over);
    let holder = |from: f64| Holder { radius: 20.0, from };
    assert_eq!(holder(51.0).worst(&way, &skin, 0.02), None);
    let short = holder(40.0).worst(&way, &skin, 0.02).unwrap();
    assert!((short.deep - 9.98).abs() < 1e-6, "{short:?}");
}

/// Along the block, 3 beside it, on the ground.
fn over_wall(on: &Over) -> Vec<Move> {
    let points = over(on, DVec2::new(0.0, -3.001), DVec2::new(30.0, -3.001), 0.01);
    let line = |to: DVec3| Move::Line { to, feed: 100.0 };
    points.into_iter().map(line).collect()
}
