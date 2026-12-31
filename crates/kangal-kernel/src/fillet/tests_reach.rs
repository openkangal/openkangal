// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets whose tools have little room behind the edge: a thin web between
//! two edges, a slender pin, thin walls about a corner. The material added
//! is the one of the same edge with all the room there is.

use super::tests::{bx, circle, close, edge, exact, fillets, integrated, solid_of};
use super::tests_cone::corner_ring;
use super::*;
use crate::boolean::subtract;

/// The solid of revolution about the z axis of the closed outline `points`
/// (radius, height).
pub(crate) fn turned(points: &[(f64, f64)]) -> Solid {
    let region = Region {
        outer: Loop::polygon(
            points.iter().copied().map(DVec2::from).collect(),
            (0..points.len()).collect(),
        ),
        holes: Vec::new(),
    };
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let (s, _) = revolve(&plane, &[region], DVec2::ZERO, DVec2::Y, TAU).unwrap();
    assert_eq!(check_solid(&s), Ok(()));
    s
}

/// Where the web of [`wheel`] meets its rim.
pub(crate) const NECK: f64 = 49.81;

/// A turbine disc: a hub, a web that thins outwards to `web` at the radius
/// [`NECK`], and a rim; and its two edges there, below and above.
pub(crate) fn wheel(web: f64) -> (Solid, [EdgeId; 2]) {
    let below = [
        (17.0, -11.0),
        (NECK, -web / 2.0),
        (60.81, -10.013),
        (61.81, -10.013),
    ];
    let mut points = vec![(0.0, -11.0)];
    points.extend(below);
    points.extend(below.iter().rev().map(|&(r, z)| (r, -z)));
    points.push((0.0, 11.0));
    let s = turned(&points);
    let edges = [-web / 2.0, web / 2.0].map(|z| circle(&s, [0.0, 0.0, z], NECK));
    (s, edges)
}

#[test]
fn both_sides_of_a_thin_web_are_filleted_at_once() {
    for web in [8.5, 4.0, 1.0] {
        let (s, edges) = wheel(web);
        let v0 = integrated(&s);
        for r in [10.0, 12.0, 13.0, 14.0, 16.0] {
            let made = |edges: &[EdgeId]| {
                let f = fillet(&s, edges, r).unwrap_or_else(|e| panic!("web {web} R{r}: {e}"));
                assert_eq!(fillets(&f), edges.len(), "web {web} R{r}");
                exact(&s, &f)
            };
            let inwards = (17.0 - NECK, -11.0 + web / 2.0);
            let outwards = (60.81 - NECK, -10.013 + web / 2.0);
            let add = corner_ring(NECK, -web / 2.0, inwards, outwards, r);
            let [one, other] = edges.map(|e| made(&[e]));
            close(one, v0 + add, 1e-6);
            close(made(&edges), one + other - v0, 1e-8);
        }
    }
}

/// The same with tools of the full depth. They cross each other inside the web,
/// each lies tangent on the wheel, and all have their seams in one half-plane:
/// the boolean itself must take that, not only a shallower tool.
#[test]
#[ignore = "asks too much: with these radii the inner corner of the full depth tool comes out through the round on the other side (by 0.06 mm at web 8.5 R13, more at the others), so it is refused rightly and the shallower tool makes the fillet"]
fn deep_tools_that_cross_in_a_thin_web_are_united() {
    for (web, r) in [(8.5, 13.0), (8.5, 16.0), (4.0, 10.0), (4.0, 13.0)] {
        let (s, edges) = wheel(web);
        let made = |depth: f64| {
            let f = fillet_at_depth(&s, &edges, r, depth, false);
            let (f, _) = f.unwrap_or_else(|e| panic!("web {web} R{r} depth {depth}: {e}"));
            integrated(&f)
        };
        close(made(0.5), made(0.1), 1e-8);
    }
}

/// The ball fits at the foot of a pin however thin the pin is; the tool used
/// to pass the pin's axis.
#[test]
fn the_foot_of_a_slender_pin_takes_a_large_radius() {
    for pin in [4.0, 2.0] {
        let s = turned(&[
            (0.0, 0.0),
            (30.0, 0.0),
            (30.0, 5.0),
            (pin, 5.0),
            (pin, 40.0),
            (0.0, 40.0),
        ]);
        let foot = circle(&s, [0.0, 0.0, 5.0], pin);
        for r in [3.0, 5.0, 8.0] {
            let f = fillet(&s, &[foot], r).unwrap_or_else(|e| panic!("pin {pin} R{r}: {e}"));
            let add = corner_ring(pin, 5.0, (1.0, 0.0), (0.0, 1.0), r);
            close(exact(&s, &f), integrated(&s) + add, 1e-6);
        }
    }
}

/// A tray with walls and a floor of 1 mm, all the edges inside rounded by
/// 3 mm: as much is added as in one with thick walls.
#[test]
fn the_corners_of_a_thin_tray_are_filleted_inside() {
    let added = |wall: f64| {
        let (l, w, h) = (40.0, 30.0, 20.0);
        let s = solid_of(subtract(
            &bx(
                [-wall, -wall, -wall],
                [l + 2.0 * wall, w + 2.0 * wall, h + wall],
            ),
            &bx([0.0; 3], [l, w, h + 5.0]),
        ));
        let feet = [(0.0, 0.0), (l, 0.0), (l, w), (0.0, w)];
        let edges: Vec<EdgeId> = (0..4)
            .flat_map(|k| {
                let ((x, y), (u, v)) = (feet[k], feet[(k + 1) % 4]);
                [
                    edge(&s, [x, y, 0.0], [u, v, 0.0]),
                    edge(&s, [x, y, 0.0], [x, y, h]),
                ]
            })
            .collect();
        let f = fillet(&s, &edges, 3.0).unwrap_or_else(|e| panic!("wall {wall}: {e}"));
        assert_eq!(fillets(&f), 8);
        exact(&s, &f) - integrated(&s)
    };
    close(added(1.0), added(10.0), 1e-6);
}
