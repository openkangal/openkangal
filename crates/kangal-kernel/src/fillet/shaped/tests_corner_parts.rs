// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corner patches on whole parts: a ribbed bracket, a bearing housing on its
//! foot and a hand-held shell (docs/design/fillet-setback.md).

use super::super::tests::*;
use super::super::*;
use super::tests::shaped;
use crate::boolean::unite;
use crate::prism::prism;
use crate::profile::{find_loops, regions};
use std::f64::consts::PI;
use std::time::Instant;

/// Filleted edges with a radius each.
fn radii(own: Vec<(EdgeId, f64)>) -> (Vec<EdgeId>, FilletSpec) {
    let edges = own.iter().map(|x| x.0).collect();
    let spec = FilletSpec {
        own_size: own,
        ..FilletSpec::new(1.0)
    };
    (edges, spec)
}

/// The fillet of `edges`, its time printed (it depends on what else the
/// machine does).
fn made(name: &str, s: &Solid, edges: &[EdgeId], spec: &FilletSpec) -> Filleted {
    let start = Instant::now();
    let f = fillet_spec(s, edges, spec).unwrap_or_else(|e| panic!("{name}: {e}"));
    let took = start.elapsed();
    println!("{name}: {took:?}, {} faces", f.solid.faces.len());
    f
}

#[test]
fn the_roots_of_a_rib_meet_in_the_corner_of_a_bracket() {
    // A foot, a wall and a rib 6 thick between them.
    let s = solid_of(unite(
        &bx([0.0; 3], [60.0, 40.0, 10.0]),
        &bx([0.0, 30.0, 0.0], [60.0, 10.0, 50.0]),
    ));
    let s = solid_of(unite(&s, &bx([27.0, 0.0, 5.0], [6.0, 35.0, 25.0])));
    let mut own = Vec::new();
    for (x, end) in [(27.0, 0.0), (33.0, 60.0)] {
        own.extend([
            (edge(&s, [x, 30.0, 10.0], [end, 30.0, 10.0]), 5.0),
            (edge(&s, [x, 0.0, 10.0], [x, 30.0, 10.0]), 3.0),
            (edge(&s, [x, 30.0, 10.0], [x, 30.0, 30.0]), 2.0),
        ]);
    }
    let (edges, spec) = radii(own);
    let f = made("ribbed bracket", &s, &edges, &spec);
    assert_eq!((fillets(&f), corners(&f)), (6, 2));
    // What each root adds along its length; a corner changes that by less than
    // half the cube of its largest radius.
    let sum = 2.0 * (corner_area(5.0) * 27.0 + corner_area(3.0) * 30.0 + corner_area(2.0) * 20.0);
    let off = exact(&s, &f) - integrated(&s) - sum;
    assert!(off.abs() < 125.0, "{off} of {sum}");
}

#[test]
fn a_bearing_housing_on_its_foot() {
    // A foot of 90 x 40 x 10; on it a housing 24 deep whose sides run
    // into a half round of 25 about the bearing.
    let side = [
        seg((20.0, 5.0), (70.0, 5.0)),
        seg((70.0, 5.0), (70.0, 40.0)),
        arc((45.0, 40.0), (70.0, 40.0), (20.0, 40.0)),
        seg((20.0, 40.0), (20.0, 5.0)),
    ];
    let upright = Plane {
        origin: DVec3::new(0.0, 32.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
    };
    let body = prism(&upright, &regions(&find_loops(&side, 1e-6)), 0.0, 24.0).0;
    let s = solid_of(unite(&bx([0.0; 3], [90.0, 40.0, 10.0]), &body));
    let (y0, y1) = (8.0, 32.0);
    let mut own = Vec::new();
    for y in [y0, y1] {
        own.push((edge(&s, [20.0, y, 10.0], [70.0, y, 10.0]), 4.0));
        // The edge up one side, over the round and down the other.
        own.push((edge(&s, [20.0, y, 10.0], [20.0, y, 40.0]), 2.5));
    }
    for x in [20.0, 70.0] {
        own.push((edge(&s, [x, y0, 10.0], [x, y1, 10.0]), 4.0));
    }
    let (edges, spec) = radii(own);
    let f = made("bearing housing", &s, &edges, &spec);
    let v = exact(&s, &f) - integrated(&s);
    let roots = corner_area(4.0) * 2.0 * (50.0 + 24.0);
    // The rims: straight up both sides, and round about the bearing.
    let round = 25.0 - centroid(2.5);
    let rims = corner_area(2.5) * 2.0 * (60.0 + PI * round);
    assert!((v - roots + rims).abs() < 0.1 * roots, "{v} {roots} {rims}");
}

#[test]
fn a_hand_held_shell_with_soft_corners() {
    let d = [100.0, 70.0, 32.0];
    let s = bx([0.0; 3], d);
    let size = |e: EdgeId| {
        let e = &s.edges[e];
        let (a, b) = (e.eval(e.t0).z, e.eval(e.t1).z);
        if (a - b).abs() > 1.0 {
            12.0
        } else if a > 1.0 {
            6.0
        } else {
            3.0
        }
    };
    let own: Vec<(EdgeId, f64)> = (0..12).map(|e| (e, size(e))).collect();
    let edges: Vec<EdgeId> = (0..12).collect();
    // Round sections the balls close themselves, others take a patch of six.
    for (name, shape, curvature, faces) in [
        ("shell, round", SectionShape::Circular, false, 8),
        ("shell, curvature", SectionShape::Curvature(0.5), true, 48),
    ] {
        let spec = FilletSpec {
            own_size: own.clone(),
            corners: CornerSpec {
                curvature,
                ..CornerSpec::default()
            },
            ..shaped(1.0, shape)
        };
        let f = made(name, &s, &edges, &spec);
        assert_eq!((fillets(&f), corners(&f)), (12, faces));
        valid_within(&s, &f, true, if curvature { 1.8e-7 } else { 1e-9 });
        let v = integrated(&f.solid);
        let whole: f64 = d.iter().product();
        assert!(v < whole && v > 0.93 * whole, "{v}");
    }
}
