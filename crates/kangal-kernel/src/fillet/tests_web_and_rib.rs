// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sloping rib against a web: the rib's edges rounded first, then the
//! upright edges between rib and web at a larger radius. Those run on
//! smoothly along the ends of the rounds, so one chain goes up the rib, over
//! it and down the other side (docs/design/fillet-general.md §8). And two
//! plates that cross on a third: the foot all round them.

use super::tests::*;
use super::*;
use crate::profile::Curve2;
use crate::transform::Transform;
use std::f64::consts::{FRAC_PI_2, PI};

const FOOT: f64 = 60.0;
const HEAD: f64 = 8.0;
const TALL: f64 = 70.0;

/// A plate, a web of `web` to each side of x = 0 on it and a rib of `rib` to
/// each side of y = 0 through the web.
fn bracket(web: f64, rib: f64) -> Solid {
    let plate = bx([-70.0, -48.0, -8.0], [140.0, 96.0, 8.0]);
    let web = bx([-web, -40.0, 0.0], [2.0 * web, 80.0, 90.0]);
    // Drawn in x and z, pushed along -y.
    let run = [(-FOOT, 0.0), (FOOT, 0.0), (HEAD, TALL), (-HEAD, TALL)];
    let sides: Vec<Curve2> = (0..4).map(|k| seg(run[k], run[(k + 1) % 4])).collect();
    let quarter = Transform::rotation(DVec3::ZERO, DVec3::X, FRAC_PI_2).unwrap();
    let up = Transform::translation(DVec3::Y * rib);
    let rib = pad(&sides, 2.0 * rib)
        .transformed(&quarter)
        .transformed(&up);
    solid_of(unite(&solid_of(unite(&plate, &web)), &rib))
}

/// The edges whose middle passes `at`.
fn edges_at(s: &Solid, at: impl Fn(DVec3, DVec3) -> bool) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let edge = &s.edges[e];
            let t = 0.5 * (edge.t0 + edge.t1);
            at(edge.eval(t), edge.curve.d1(t).normalize())
        })
        .collect()
}

/// The upright edges between rib and web are rounded at 4 whatever the web's
/// thickness: the ball runs on round the rib's edges and down the slope.
#[test]
fn a_rib_with_rounded_edges_is_rounded_into_its_web() {
    let mut last = f64::INFINITY;
    for web in [9.0, 9.5, 10.0, 10.1, 11.0] {
        let rib = 5.0;
        let s = bracket(web, rib);
        let slopes = edges_at(&s, |p, d| {
            (p.y.abs() - rib).abs() < 1e-6 && d.x.abs() > 0.1 && d.z.abs() > 0.1
        });
        assert_eq!(slopes.len(), 4);
        let rounded = fillet(&s, &slopes, 2.4).unwrap().solid;
        let upright = edges_at(&rounded, |p, d| {
            let on = |x: f64, at: f64| (x.abs() - at).abs() < 1e-6;
            on(p.y, rib) && on(p.x, web) && d.z.abs() > 0.999
        });
        assert_eq!(upright.len(), 4);
        for picked in [&upright[..1], &upright] {
            let made = fillet(&rounded, picked, 4.0).unwrap_or_else(|e| panic!("{web}: {e:?}"));
            assert_eq!(check_solid(&made.solid), Ok(()));
            let added = integrated(&made.solid) - integrated(&rounded);
            if picked.len() == 4 {
                // The farther out the web's face, the shorter its edges.
                assert!(added > 0.0 && added < last, "{web}: {added} after {last}");
                last = added;
            }
        }
    }
}

/// The area a round of `r` leaves in or takes from a right corner, and its
/// first moment about one of the corner's sides.
fn round_section(r: f64) -> (f64, f64) {
    ((1.0 - PI / 4.0) * r * r, (5.0 / 6.0 - PI / 4.0) * r.powi(3))
}

/// The foot of two plates that cross on a third, all edges at once, with the
/// upright edges as they are or rounded before. By Pappus the round adds its
/// section along the outline, and its moment once for the whole turn; at a
/// sharp inner corner the two rounds share a mitre.
#[test]
fn the_foot_of_crossing_plates_is_rounded_all_round() {
    let plate = bx([-70.0, -60.0, -8.0], [140.0, 120.0, 8.0]);
    let a = bx([-40.0, -5.0, 0.0], [80.0, 10.0, 30.0]);
    // One plate lower than the other must not matter.
    let b = bx([-5.0, -40.0, 0.0], [10.0, 80.0, 20.0]);
    let cross = solid_of(unite(&solid_of(unite(&plate, &a)), &b));
    let upright = |s: &Solid, inner: bool| {
        edges_at(s, |p, d| {
            d.z.abs() > 0.99
                && p.z > 1.0
                && p.x.abs() < 45.0
                && (p.x.abs().max(p.y.abs()) < 6.0) == inner
        })
    };
    for (outer, inner, r) in [(0.0, 0.0, 3.0), (3.0, 4.0, 2.0), (5.0, 4.0, 3.0)] {
        let mut s = cross.clone();
        if inner > 0.0 {
            s = fillet(&s, &upright(&s, false), outer).unwrap().solid;
            s = fillet(&s, &upright(&s, true), inner).unwrap().solid;
        }
        let foot = edges_at(&s, |p, d| {
            p.z.abs() < 1e-6 && d.z.abs() < 1e-3 && p.x.abs().max(p.y.abs()) < 45.0
        });
        let made = fillet(&s, &foot, r).unwrap_or_else(|e| panic!("{outer} {inner} {r}: {e:?}"));
        assert_eq!(check_solid(&made.solid), Ok(()));
        let (area, moment) = round_section(r);
        let outline = 320.0 - (8.0 * outer + 4.0 * inner) * (2.0 - FRAC_PI_2);
        let mitres = if inner > 0.0 {
            0.0
        } else {
            4.0 * (2.0 - FRAC_PI_2)
        };
        let want = area * outline + moment * (2.0 * PI - mitres);
        let added = integrated(&made.solid) - integrated(&s);
        assert!(
            (added - want).abs() < 1e-4,
            "{outer} {inner} {r}: {added} not {want}"
        );
    }
}

/// The rim of a block whose upright edges are rounded, at radii below, at and
/// above theirs, and the floor of such a pocket.
#[test]
fn a_rim_over_rounded_corners_takes_any_radius() {
    let s = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let upright = |s: &Solid| edges_at(s, |_, d| d.z.abs() > 0.9);
    let level = |s: &Solid, z: f64| edges_at(s, |p, d| (p.z - z).abs() < 1e-9 && d.z.abs() < 0.1);
    let rounded = fillet(&s, &upright(&s), 5.0).unwrap().solid;
    let before = integrated(&rounded);
    let along = |length: f64, r: f64| {
        let (area, moment) = round_section(r);
        area * (length - 20.0 * (2.0 - FRAC_PI_2)) - 2.0 * PI * moment
    };
    let mut last = 0.0;
    for r in [3.0, 5.0, 5.5, 6.0] {
        let made =
            fillet(&rounded, &level(&rounded, 20.0), r).unwrap_or_else(|e| panic!("{r}: {e:?}"));
        assert_eq!(check_solid(&made.solid), Ok(()));
        let removed = before - integrated(&made.solid);
        if r <= 5.0 {
            let want = along(200.0, r);
            assert!((removed - want).abs() < 1e-4, "{r}: {removed} not {want}");
        }
        assert!(removed > last, "{r}: {removed} after {last}");
        last = removed;
        if r == 5.0 {
            let low = made.solid.faces.iter().position(|f| {
                f.plane()
                    .is_some_and(|p| p.origin.z.abs() < 1e-9 && p.normal().z.abs() > 0.9)
            });
            let spec = crate::shell::ShellSpec::new(2.0, 0.0).with_removed(vec![low.unwrap()]);
            let hollow = crate::shell::shell(&made.solid, &spec).unwrap().solid;
            assert_eq!(check_solid(&hollow), Ok(()));
        }
    }
    let hole = bx([10.0, 10.0, 8.0], [40.0, 20.0, 20.0]);
    let tool = fillet(&hole, &upright(&hole), 5.0).unwrap().solid;
    let block = solid_of(subtract(&s, &tool));
    for r in [3.0, 5.0] {
        let made = fillet(&block, &level(&block, 8.0), r).unwrap_or_else(|e| panic!("{r}: {e:?}"));
        assert_eq!(check_solid(&made.solid), Ok(()));
        let added = integrated(&made.solid) - integrated(&block);
        let want = along(120.0, r);
        assert!((added - want).abs() < 1e-4, "{r}: {added} not {want}");
    }
}

/// Rounds of exactly half the thickness meet along a line and use up the face
/// between them; larger ones do not fit.
#[test]
fn rounds_of_half_the_thickness_meet() {
    let s = bx([0.0; 3], [60.0, 40.0, 10.0]);
    let side = edges_at(&s, |p, d| d.x.abs() > 0.9 && p.y < 1.0);
    let both = edges_at(&s, |_, d| d.x.abs() > 0.9);
    for (picked, n) in [(&side, 2.0), (&both, 4.0)] {
        let made = fillet(&s, picked, 5.0).unwrap().solid;
        assert_eq!(check_solid(&made), Ok(()));
        let want = 24000.0 - n * corner_area(5.0) * 60.0;
        assert!((integrated(&made) - want).abs() < 1e-6);
    }
    assert!(fillet(&s, &side, 5.1).is_err());
    // The end of a rod becomes half a ball, both ends of a short one a ball.
    for h in [30.0, 20.0] {
        let rod = cyl([0.0; 3], 10.0, h);
        let rims = [
            circle(&rod, [0.0; 3], 10.0),
            circle(&rod, [0.0, 0.0, h], 10.0),
        ];
        let made = fillet(&rod, &rims, 10.0).unwrap().solid;
        assert_eq!(check_solid(&made), Ok(()));
        let want = PI * 100.0 * (h - 20.0) + 4.0 / 3.0 * PI * 1000.0;
        assert!((integrated(&made) - want).abs() < 1e-6, "{h}");
    }
}
