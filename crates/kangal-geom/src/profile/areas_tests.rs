// SPDX-License-Identifier: AGPL-3.0-or-later
//! Outlines that touch, run along each other or cross.

use super::super::{find_loops, Curve2, Loop, LoopKind};
use super::*;
use crate::check::check_solid;
use crate::geom::Plane;
use crate::prism::prism;
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn chain(p: &[DVec2]) -> Vec<Curve2> {
    (0..p.len())
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % p.len()],
        })
        .collect()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Curve2> {
    chain(&[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)])
}

fn circle(x: f64, y: f64, radius: f64) -> Vec<Curve2> {
    let center = v(x, y);
    vec![Curve2::Circle { center, radius }]
}

fn area(regions: &[Region]) -> f64 {
    let loops = |r: &Region| {
        let holes: f64 = r.holes.iter().map(|h| h.exact_area().abs()).sum();
        r.outer.exact_area() - holes
    };
    regions.iter().map(loops).sum()
}

/// The areas of `drawn`, with `want` mm2, `outer` pieces and `holes` holes; a
/// prism of them is a valid solid whose mesh has the volume.
fn check(name: &str, drawn: &[Vec<Curve2>], want: f64, outer: usize, holes: usize) -> Vec<Region> {
    let curves: Vec<Curve2> = drawn.concat();
    let found = regions(&find_loops(&curves, 1e-6));
    assert!(
        (area(&found) - want).abs() < 1e-6,
        "{name}: {}",
        area(&found)
    );
    let inner: usize = found.iter().map(|r| r.holes.len()).sum();
    assert_eq!((found.len(), inner), (outer, holes), "{name}");
    let (solid, _) = prism(&Plane::XY, &found, 0.0, 5.0);
    assert_eq!(check_solid(&solid), Ok(()), "{name}");
    let volume = crate::tess::tessellate_with(&solid, 256).volume();
    assert!(
        (volume / (5.0 * want) - 1.0).abs() < 5e-3,
        "{name}: {volume}"
    );
    found
}

/// The area common to circles of radius `r` and `s` at the distance `d`.
fn lens(r: f64, s: f64, d: f64) -> f64 {
    let part = |r: f64, s: f64| {
        let x = (d * d + r * r - s * s) / (2.0 * d);
        r * r * (x / r).acos() - x * (r * r - x * x).sqrt()
    };
    part(r, s) + part(s, r)
}

#[test]
fn outlines_that_cross_are_one_block() {
    let two = [rect(0.0, 0.0, 40.0, 30.0), rect(20.0, 10.0, 60.0, 40.0)];
    let found = check("two rectangles", &two, 2000.0, 1, 0);
    assert_eq!(found[0].outer.points.len(), 8);
    let circles = [circle(0.0, 0.0, 10.0), circle(12.0, 0.0, 8.0)];
    let want = PI * 164.0 - lens(10.0, 8.0, 12.0);
    let found = check("two circles", &circles, want, 1, 0);
    assert_eq!(found[0].outer.points.len(), 2);
    let over = [rect(0.0, 0.0, 40.0, 30.0), circle(40.0, 15.0, 5.0)];
    check("a circle over a side", &over, 1200.0 + 12.5 * PI, 1, 0);
    // Four bars laid over each other leave a hole between them.
    let bars = [
        rect(0.0, 0.0, 50.0, 10.0),
        rect(0.0, 40.0, 50.0, 50.0),
        rect(5.0, -5.0, 15.0, 55.0),
        rect(35.0, -5.0, 45.0, 55.0),
    ];
    check("four bars", &bars, 2.0 * 500.0 + 2.0 * 600.0 - 400.0, 1, 1);
}

#[test]
fn holes_that_touch_or_cross_are_cut_together() {
    let plate = rect(0.0, 0.0, 40.0, 40.0);
    let touching = [
        plate.clone(),
        circle(15.0, 20.0, 5.0),
        circle(25.0, 20.0, 5.0),
    ];
    check("holes that touch", &touching, 1600.0 - 50.0 * PI, 1, 2);
    let crossing = [
        plate.clone(),
        circle(16.0, 20.0, 5.0),
        circle(24.0, 20.0, 5.0),
    ];
    let want = 1600.0 - 50.0 * PI + lens(5.0, 5.0, 8.0);
    check("holes that cross", &crossing, want, 1, 1);
    // An island over the border between the two holes stays, and a hole in a
    // block that another block crosses too.
    let mut island = crossing.to_vec();
    island.push(circle(16.0, 20.0, 2.0));
    check("island", &island, want + 4.0 * PI, 2, 1);
    let blocks = [plate, rect(30.0, 10.0, 60.0, 30.0), circle(30.0, 20.0, 4.0)];
    check(
        "hole over a block",
        &blocks,
        1600.0 + 400.0 - 16.0 * PI,
        1,
        1,
    );
}

#[test]
fn outlines_that_share_a_side_or_a_point() {
    let side = [rect(0.0, 0.0, 20.0, 10.0), rect(20.0, 0.0, 35.0, 10.0)];
    let found = check("one block of two", &side, 350.0, 1, 0);
    assert_eq!(found[0].outer.points.len(), 6);
    let part = [rect(0.0, 0.0, 20.0, 10.0), rect(20.0, 3.0, 35.0, 7.0)];
    check("a part of a side", &part, 260.0, 1, 0);
    let corner = [rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 10.0, 20.0, 20.0)];
    check("a corner", &corner, 200.0, 2, 0);
    // A notch: a hole that lies along the border opens it.
    let notch = [rect(0.0, 0.0, 40.0, 30.0), rect(10.0, 20.0, 20.0, 30.0)];
    check("notch", &notch, 1100.0, 1, 0);
    let through = [rect(0.0, 0.0, 40.0, 30.0), rect(10.0, 0.0, 20.0, 30.0)];
    check("cut in two", &through, 900.0, 2, 0);
    let border = [rect(0.0, 0.0, 40.0, 30.0), circle(35.0, 15.0, 5.0)];
    check("a hole up to the border", &border, 1200.0 - 25.0 * PI, 1, 1);
    let twice = [rect(0.0, 0.0, 40.0, 30.0), rect(0.0, 0.0, 40.0, 30.0)];
    check("drawn twice", &twice, 1200.0, 1, 0);
}

#[test]
fn splines_cross_too() {
    let bump = Curve2::Spline {
        points: vec![v(0.0, 0.0), v(10.0, 12.0), v(20.0, 0.0)],
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let base = Curve2::Line {
        a: v(20.0, 0.0),
        b: v(0.0, 0.0),
    };
    let one = vec![bump, base];
    let whole = find_loops(&one, 1e-6)[0].exact_area();
    let bar = rect(-5.0, 2.0, 25.0, 6.0);
    let found = regions(&find_loops(&[one.clone(), bar.clone()].concat(), 1e-6));
    // Bump and bar, less what they have in common: added up from outside.
    let steps = 200_000;
    let curve = one[0].exact_curve().unwrap();
    let (mut at, mut common) = (curve.eval(0.0), 0.0);
    let [lo, hi] = curve.domain();
    let cut = |y: f64| y.clamp(2.0, 6.0) - 2.0;
    for k in 0..=steps {
        let p = curve.eval(lo + (hi - lo) * k as f64 / steps as f64);
        if k > 0 {
            common += (p.x - at.x) * 0.5 * (cut(p.y) + cut(at.y));
        }
        at = p;
    }
    let want = whole + 120.0 - common;
    assert!(
        (area(&found) - want).abs() < 1e-4,
        "{} {want}",
        area(&found)
    );
    check("bump and bar", &[one, bar], area(&found), 1, 0);
}

#[test]
fn outlines_clear_of_each_other_stay_as_they_are() {
    let drawn = [
        rect(0.0, 0.0, 40.0, 40.0),
        circle(20.0, 20.0, 15.0),
        circle(20.0, 20.0, 5.0),
        circle(60.0, 20.0, 5.0),
    ];
    let loops: Vec<Loop> = find_loops(&drawn.concat(), 1e-6);
    let mut deep = depths(&loops);
    deep.sort_unstable();
    assert_eq!(deep, [0, 0, 1, 2]);
    let found = check("nested", &drawn, 1600.0 - 175.0 * PI, 3, 1);
    let round = |l: &Loop| matches!(l.kind, LoopKind::Circle { .. });
    assert_eq!(found.iter().filter(|r| round(&r.outer)).count(), 2);
}
