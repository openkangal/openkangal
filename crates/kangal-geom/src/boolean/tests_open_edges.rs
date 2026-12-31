// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies with an edge that lies beside its faces, cut and united: a round
//! bar whose upper rim stands a little out from its wall.

use super::chart::{FaceChart, Where};
use super::split::{plane_cutter, split, Keep};
use super::{intersect, subtract, unite, BooleanError, BooleanResult};
use crate::brep::Solid;
use crate::check::check_solid;
use crate::curve::Curve;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use glam::DVec3;

const OFF: f64 = 3e-4;

/// A bar of radius 5 from 0 to 12 whose upper rim is wider by [`OFF`].
fn bar() -> Solid {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let mut s = make_cylinder(&frame, 5.0, 12.0).unwrap();
    let upper = |c: &Curve| matches!(c, Curve::Circle(c) if c.center.z > 6.0);
    let rim = s.edges.iter().position(|e| upper(&e.curve)).unwrap();
    let Curve::Circle(c) = &mut s.edges[rim].curve else {
        unreachable!()
    };
    c.radius += OFF;
    s.edges[rim].gap = 1.1 * OFF;
    assert_eq!(check_solid(&s), Ok(()));
    s
}

/// A box from `at`, turned about z.
fn block(at: [f64; 3], size: [f64; 3], turn: f64) -> Solid {
    let x = DVec3::new(turn.cos(), turn.sin(), 0.0);
    let frame = Frame::new(DVec3::from_array(at), DVec3::Z, x).unwrap();
    make_box(&frame, size[0], size[1], size[2]).unwrap()
}

/// The volume of a result, which is a solid with no gap much wider than the
/// one it began with.
fn volume(r: &BooleanResult) -> f64 {
    let Some(s) = r.solid() else { return 0.0 };
    assert_eq!(check_solid(s), Ok(()));
    assert!(s.accuracy() < 5.0 * OFF, "{}", s.accuracy());
    solid_properties(s).unwrap().volume
}

#[test]
fn a_bar_with_an_open_rim_is_cut_and_united() {
    let a = bar();
    let own = solid_properties(&a).unwrap().volume;
    let tools = [
        // Off one side, through the rim and the floor.
        ("side", block([2.0, -9.0, -3.0], [20.0, 18.0, 20.0], 0.0)),
        (
            "side, turned",
            block([4.0, -9.0, -3.0], [20.0, 25.0, 20.0], 0.7),
        ),
        // A slot across the top.
        ("slot", block([-9.0, -1.5, 9.0], [18.0, 3.0, 9.0], 0.3)),
        // Inside the top, clear of the rim.
        ("pocket", block([-1.0, -1.0, 8.0], [2.0, 2.0, 9.0], 0.0)),
        // A web that stands out of the wall below the rim.
        ("web", block([3.0, -1.0, 2.0], [9.0, 2.0, 5.0], 0.0)),
    ];
    for (name, b) in &tools {
        let named = |r: Result<BooleanResult, BooleanError>| {
            volume(&r.unwrap_or_else(|e| panic!("{name}: {e}")))
        };
        let tool = solid_properties(b).unwrap().volume;
        let (less, common) = (named(subtract(&a, b)), named(intersect(&a, b)));
        let both = named(unite(&a, b));
        assert!(common > 1.0, "{name}: {common}");
        assert!((less + common - own).abs() < 0.1, "{name}: {less} {common}");
        assert!(
            (both - own - tool + common).abs() < 0.1,
            "{name}: {both} {common}"
        );
    }
}

#[test]
fn both_halves_of_a_bar_with_an_open_rim_are_the_bar() {
    let a = bar();
    let own = solid_properties(&a).unwrap().volume;
    for (origin, normal) in [
        (DVec3::X, DVec3::X),
        (DVec3::Y * 2.0, DVec3::new(0.2, 1.0, 0.3)),
        // Slanted, off one side of the top.
        (DVec3::new(3.0, 0.0, 12.0), DVec3::new(1.0, 0.1, 1.0)),
    ] {
        let cutter = plane_cutter(origin, normal.normalize(), &a).unwrap();
        let halves = [Keep::Front, Keep::Back].map(|keep| {
            let half = split(&a, &cutter, keep).unwrap_or_else(|e| panic!("{normal}: {e}"));
            assert_eq!(check_solid(&half.body), Ok(()));
            solid_properties(&half.body).unwrap().volume
        });
        assert!(halves[0] > 1.0 && halves[1] > 1.0, "{halves:?}");
        assert!((halves[0] + halves[1] - own).abs() < 0.1, "{halves:?}");
    }
}

/// An edge of the tool inside the gap is on neither face for certain.
#[test]
fn a_tool_edge_within_the_gap_is_refused_by_name() {
    let a = bar();
    let r = 5.0 + 0.5 * OFF;
    let b = block(
        [r * 1f64.cos(), r * 1f64.sin(), -1.0],
        [3.0, 3.0, 20.0],
        1.6,
    );
    let refused = subtract(&a, &b).unwrap_err();
    assert!(
        matches!(refused, BooleanError::Imprint { what, .. } if what.contains("gap")),
        "{refused}"
    );
}

/// An import may cap the gap, and the edge then ends exactly one gap from its
/// vertex: beyond the corner is outside there too.
#[test]
fn an_edge_that_ends_a_whole_gap_from_its_corner_keeps_the_corner() {
    let gap = 1e-4;
    let mut s = block([0.0; 3], [10.0, 10.0, 10.0], 0.0);
    // The upper edge along x at y = 0, moved out of the top by the gap.
    let front = |v: usize| s.vertices[v].y.abs() < 1e-9 && s.vertices[v].z > 5.0;
    let e = (s.edges.iter())
        .position(|e| front(e.start) && front(e.end))
        .unwrap();
    let Curve::Line(l) = &mut s.edges[e].curve else {
        unreachable!()
    };
    l.origin.y -= gap;
    let ends = [s.edges[e].start, s.edges[e].end];
    let off = |t: f64, v: usize| s.edges[e].eval(t).distance(s.vertices[v]);
    let off = off(s.edges[e].t0, ends[0]).max(off(s.edges[e].t1, ends[1]));
    s.edges[e].gap = off;
    assert_eq!(check_solid(&s), Ok(()));
    let top = s.faces.iter().find(|f| {
        let mut of = f.loops.iter().flatten();
        f.normal(glam::DVec2::ZERO).z > 0.5 && of.any(|ce| ce.edge == e)
    });
    let chart = FaceChart::new(&s.vertices, &s.edges, top.unwrap()).unwrap();
    let at = |x: f64, y: f64| chart.contains(DVec3::new(x * gap, y * gap, 10.0));
    assert_eq!(at(-1.0, -0.75), Where::Out);
    assert_eq!(at(1e5 + 1.0, -0.75), Where::Out);
    assert_eq!(at(2.0, 2.0), Where::In);
    assert_eq!(at(2.0, -0.5), Where::On);
}

/// Bodies whose faces meet get no gap from an operation.
#[test]
fn a_closed_body_stays_without_gaps() {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let a = make_cylinder(&frame, 5.0, 12.0).unwrap();
    let b = block([2.0, -9.0, -3.0], [20.0, 18.0, 20.0], 0.0);
    let r = subtract(&a, &b).unwrap();
    assert!(r.solid().unwrap().edges.iter().all(|e| e.gap == 0.0));
}

/// Half a round bar whose upper arc is moved by `off` past the flat side, and
/// says it lies `gap` off its faces.
fn half_bar(off: f64, gap: f64) -> Solid {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let round = make_cylinder(&frame, 5.0, 12.0).unwrap();
    let away = block([-20.0, -9.0, -3.0], [20.0, 18.0, 20.0], 0.0);
    let mut s = subtract(&round, &away).unwrap().solid().unwrap().clone();
    let arc = |c: &Curve| matches!(c, Curve::Circle(c) if c.center.z > 6.0);
    for e in s.edges.iter_mut().filter(|e| arc(&e.curve)) {
        let Curve::Circle(c) = &mut e.curve else {
            unreachable!()
        };
        c.center.x -= off;
        e.gap = gap;
    }
    s
}

/// An edge that ends beside its corner, a little beyond the next edge: within
/// its gap that is no crossing, and the body closes to a skin.
#[test]
fn an_edge_that_ends_beside_its_corner_does_not_cross_the_next_one() {
    let exact = solid_properties(&half_bar(0.0, 0.0)).unwrap().volume;
    for off in [3e-4, 1.5e-3, 8e-3] {
        let s = half_bar(off, 1.25 * off);
        assert_eq!(check_solid(&s), Ok(()), "{off}");
        let v = solid_properties(&s).unwrap().volume;
        assert!((v - exact).abs() < 100.0 * off, "{off}: {v} {exact}");
        let skin = crate::tess::tessellate(&s);
        let mut sides = std::collections::HashMap::new();
        for t in &skin.tris {
            let at = |k: usize| t.p[k % 3].to_array().map(f64::to_bits);
            for k in 0..3 {
                *sides.entry((at(k), at(k + 1))).or_insert(0) += 1;
            }
        }
        let closed = |((a, b), n): (&([u64; 3], [u64; 3]), &i32)| sides.get(&(*b, *a)) == Some(n);
        assert!(sides.iter().all(closed), "{off}");
        // It is cut like any other body.
        let less = subtract(&s, &block([2.0, -9.0, -3.0], [9.0, 18.0, 20.0], 0.0)).unwrap();
        assert_eq!(check_solid(less.solid().unwrap()), Ok(()));
    }
    // More than it says is still no solid.
    assert!(check_solid(&half_bar(8e-3, 3e-4)).is_err());
}
