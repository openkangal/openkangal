// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners where filleted edges meet, closed with a patch
//! (docs/design/fillet-setback.md).

use super::super::tests::*;
use super::super::*;
use super::tests::{shaped, taken};
use std::f64::consts::PI;
use std::time::Instant;

fn set_back(r: f64, length: f64) -> FilletSpec {
    FilletSpec {
        corners: CornerSpec {
            setback: Some(length),
            ..CornerSpec::default()
        },
        ..FilletSpec::new(r)
    }
}

/// The three edges of the block's corner at its origin.
fn three(s: &Solid, d: [f64; 3]) -> [EdgeId; 3] {
    [
        edge(s, [0.0; 3], [d[0], 0.0, 0.0]),
        edge(s, [0.0; 3], [0.0, d[1], 0.0]),
        edge(s, [0.0; 3], [0.0, 0.0, d[2]]),
    ]
}

#[test]
fn a_corner_set_back_by_the_radius_is_nearly_the_sphere() {
    let d = [40.0, 30.0, 20.0];
    let s = bx([0.0; 3], d);
    let ball = fillet(&s, &three(&s, d), 5.0).unwrap();
    let patch = fillet_spec(&s, &three(&s, d), &set_back(5.0, 5.0)).unwrap();
    let (a, b) = (exact(&s, &ball), exact(&s, &patch));
    // The ball leaves the corner 5^3 (1 - pi / 6) less than the sharp cube.
    let corner = 125.0 * (1.0 - PI / 6.0);
    assert!((a - b).abs() < 0.03 * corner, "{a} {b}");
}

#[test]
fn a_box_with_a_radius_of_its_own_on_every_edge() {
    let d = [60.0, 40.0, 30.0];
    let s = bx([0.0; 3], d);
    let all: Vec<EdgeId> = (0..12).collect();
    let radius = |e: EdgeId| 2.0 + 0.5 * e as f64;
    let spec = FilletSpec {
        own_size: all.iter().map(|&e| (e, radius(e))).collect(),
        ..FilletSpec::new(3.0)
    };
    let start = Instant::now();
    let f = fillet_spec(&s, &all, &spec).unwrap();
    println!("twelve radii: {:?}", start.elapsed());
    assert_eq!((fillets(&f), f.solid.faces.len()), (12, 18 + 8));
    let v = exact(&s, &f);
    // The edges without their corners take less than the part loses; with
    // them, a corner takes at most half the cube of its radius more.
    let whole: f64 = d.iter().product();
    let along = |short: f64| -> f64 {
        all.iter()
            .map(|&e| {
                let edge = &s.edges[e];
                corner_area(radius(e)) * (edge.t1 - edge.t0 - short)
            })
            .sum()
    };
    assert!(
        v < whole - along(24.0) && v > whole - along(0.0) - 4.0 * 6f64.powi(3),
        "{v}"
    );
}

/// A foot of 60 x 40 x 10 with a wall 10 thick standing on it along its
/// back, both flush at the ends.
fn angle() -> Solid {
    solid_of(crate::boolean::unite(
        &bx([0.0; 3], [60.0, 40.0, 10.0]),
        &bx([0.0, 30.0, 0.0], [60.0, 10.0, 50.0]),
    ))
}

/// The root of the wall and the two edges it meets at the end `x`.
fn root_and_end(s: &Solid, x: f64) -> [EdgeId; 3] {
    [
        edge(s, [0.0, 30.0, 10.0], [60.0, 30.0, 10.0]),
        edge(s, [x, 0.0, 10.0], [x, 30.0, 10.0]),
        edge(s, [x, 30.0, 10.0], [x, 30.0, 50.0]),
    ]
}

#[test]
fn a_root_runs_into_the_rounded_end_of_an_angle() {
    let s = angle();
    for radii in [[4.0; 3], [6.0, 2.0, 3.0], [2.0, 5.0, 4.0]] {
        let edges = root_and_end(&s, 0.0);
        let spec = FilletSpec {
            own_size: edges.into_iter().zip(radii).collect(),
            ..FilletSpec::new(4.0)
        };
        let start = Instant::now();
        let f = fillet_spec(&s, &edges, &spec).unwrap_or_else(|e| panic!("{radii:?}: {e}"));
        println!("one corner {radii:?}: {:?}", start.elapsed());
        assert_eq!(fillets(&f), 3);
        // Equal radii beside the root: the root first, then one ring.
        let patches = if radii[1] == radii[2] { 1 } else { 6 };
        assert_eq!(corners(&f), patches);
        // The root adds along 60, the two others take along 30 and 40; what
        // the corner changes lies within a few radii of it.
        let sum = corner_area(radii[0]) * 60.0
            - corner_area(radii[1]) * 30.0
            - corner_area(radii[2]) * 40.0;
        let most = radii.iter().fold(0.0f64, |a, &b| a.max(b));
        let off = exact(&s, &f) - integrated(&s) - sum;
        assert!(off.abs() < most.powi(3), "{radii:?}: {off}");
    }
}

#[test]
fn equal_radii_at_a_corner_of_both_kinds_go_round_in_a_ring() {
    let s = angle();
    let f = fillet_spec(&s, &root_and_end(&s, 0.0), &FilletSpec::new(4.0)).unwrap();
    assert_eq!((fillets(&f), corners(&f)), (3, 1));
}

/// One less the cosine of 6e-4 rad: what the normals of a corner that is held
/// to the curvature, or drawn out along one edge, may differ by at its sides
/// (docs/design/fillet-setback.md §3).
const ROUGH: f64 = 1.8e-7;

#[test]
fn every_section_has_its_corner() {
    let d = [40.0, 30.0, 25.0];
    let s = bx([0.0; 3], d);
    for shape in [
        SectionShape::Conic(0.35),
        SectionShape::Conic(0.7),
        SectionShape::Curvature(0.6),
    ] {
        for curvature in [false, true] {
            let spec = FilletSpec {
                corners: CornerSpec {
                    curvature,
                    ..CornerSpec::default()
                },
                ..shaped(4.0, shape)
            };
            let f = fillet_spec(&s, &three(&s, d), &spec).unwrap();
            // Held to the curvature the patch is a little rougher.
            let slack = if curvature { ROUGH } else { 1e-9 };
            valid_within(&s, &f, true, slack);
            let off = d.iter().product::<f64>() - integrated(&f.solid);
            let sections = taken(shape, 4.0, |_| 1.0) * d.iter().sum::<f64>();
            // The corner starts 6 from the vertex. The three sections there
            // take at least what one of them does, and the patch stays
            // outside the plane through the three starts.
            let start = 6.0f64;
            let one = taken(shape, 4.0, |_| 1.0) * start;
            let more = off - sections;
            assert!(
                more > -2.0 * one && more < start.powi(3) / 6.0,
                "{off} {sections}"
            );
        }
    }
}

#[test]
fn a_setback_too_short_names_the_least_one() {
    let d = [40.0, 30.0, 20.0];
    let s = bx([0.0; 3], d);
    let [x, y, z] = three(&s, d);
    let spec = FilletSpec {
        own_size: vec![(y, 6.0)],
        ..set_back(3.0, 4.0)
    };
    match fillet_spec(&s, &[x, y, z], &spec) {
        // Along x the fillet of radius 6 on y reaches 6 mm.
        Err(FilletError::Setback { edge, least, .. }) => {
            assert!(edge == x || edge == z);
            close(least, 6.0, 1e-9);
        }
        other => panic!("{other:?}"),
    }
    // Two corners that need more than their edge has.
    let spec = FilletSpec {
        own_size: vec![(x, 9.0)],
        ..FilletSpec::new(11.0)
    };
    let all: Vec<EdgeId> = (0..12).collect();
    assert!(matches!(
        fillet_spec(&s, &all, &spec),
        Err(FilletError::UnsupportedVertex { .. })
    ));
}

#[test]
fn a_setback_of_its_own_at_one_end_of_an_edge() {
    for (length, slack) in [(14.0, 1e-9), (20.0, ROUGH)] {
        drawn_out(length, slack);
    }
}

/// Three fillets of a box, the corner drawn out along the first by `length`.
fn drawn_out(length: f64, slack: f64) {
    let d = [60.0, 40.0, 30.0];
    let s = bx([0.0; 3], d);
    let edges = three(&s, d);
    let own = Setback {
        edge: edges[0],
        near: DVec3::new(5.0, 0.0, 0.0),
        length,
    };
    let spec = FilletSpec {
        corners: CornerSpec {
            own: vec![own],
            ..CornerSpec::default()
        },
        ..FilletSpec::new(4.0)
    };
    let f = fillet_spec(&s, &edges, &spec).unwrap();
    valid_within(&s, &f, true, slack);
    // The fillet along x begins `length` from the corner, the others 6.
    let starts = |a: usize| {
        let on =
            |e: &crate::brep::Edge| [e.start, e.end].map(|v| f.solid.vertices[v][a]).into_iter();
        (0..f.solid.faces.len())
            .filter(|&i| matches!(f.faces[i], FilletFace::Fillet { edge, .. } if edge == edges[a]))
            .flat_map(|i| f.solid.faces[i].loops[0].iter())
            .flat_map(|ce| on(&f.solid.edges[ce.edge]))
            .fold(f64::INFINITY, f64::min)
    };
    close(starts(0), length, 1e-9);
    close(starts(1), 6.0, 1e-9);
}

#[test]
fn shaped_fillets_meet_in_a_mitre_beside_a_sharp_edge() {
    let d = [40.0, 30.0, 20.0];
    let s = bx([0.0; 3], d);
    let top: Vec<EdgeId> = (0..12)
        .filter(|&e| {
            [0.0, 1.0].iter().all(|&t| {
                let e = &s.edges[e];
                e.eval(e.t0 + t * (e.t1 - e.t0)).z > 19.0
            })
        })
        .collect();
    assert_eq!(top.len(), 4);
    for shape in [SectionShape::Conic(0.6), SectionShape::Curvature(0.5)] {
        let f = fillet_spec(&s, &top, &shaped(4.0, shape)).unwrap();
        valid_with(&s, &f, false);
        // Each slice at depth y below the top is a rectangle inset by x(y):
        // what goes is the perimeter times the section less 4 x^2.
        let off = 2.0 * (d[0] + d[1]) * taken(shape, 4.0, |_| 1.0) - 8.0 * taken(shape, 4.0, |x| x);
        close(integrated(&f.solid), d.iter().product::<f64>() - off, 1e-6);
        assert_eq!(f.solid.faces.len(), 10);
    }
}
