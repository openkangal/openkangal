// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies cut in two and put together again. Across the cut a face of one
//! half runs on tangent to a face of the other (a wall into the fillet
//! beside it): their surfaces touch along the whole edge between them.

use super::fluency::volume;
use crate::boolean::{intersect, subtract, unite, BooleanResult};
use crate::brep::Solid;
use crate::check::check_solid_deep;
use crate::fillet::{fillet_spec, FilletSpec, SectionShape};
use crate::testing::bx;
use glam::DVec3;

fn solid(r: Result<BooleanResult, crate::boolean::BooleanError>, what: &str) -> Solid {
    match r {
        Ok(BooleanResult::Solid { solid, .. }) => solid,
        other => panic!("{what}: {other:?}"),
    }
}

/// An L-shaped pad whose outer upright edge and one long top edge are filleted.
fn pad(shape: SectionShape) -> Solid {
    let l = solid(
        subtract(
            &bx([0.0; 3], [80.0, 60.0, 30.0]),
            &bx([30.0, 25.0, -1.0], [60.0, 60.0, 40.0]),
        ),
        "pad",
    );
    let edge = |a: DVec3, b: DVec3| {
        (0..l.edges.len())
            .find(|&e| {
                let ends = [l.vertices[l.edges[e].start], l.vertices[l.edges[e].end]];
                ends.iter()
                    .all(|p| p.distance(a) < 1e-6 || p.distance(b) < 1e-6)
            })
            .unwrap()
    };
    let top = edge(DVec3::new(0.0, 0.0, 30.0), DVec3::new(80.0, 0.0, 30.0));
    let spec = FilletSpec {
        shape,
        ..FilletSpec::new(6.0)
    };
    fillet_spec(&l, &[top], &spec).unwrap().solid
}

#[test]
fn halves_of_a_filleted_pad_are_joined_again() {
    let shapes = [
        SectionShape::Circular,
        SectionShape::Conic(0.5),
        SectionShape::Curvature(0.6),
    ];
    for shape in shapes {
        let whole = pad(shape);
        for (from, turn) in [(40.0, 0.0), (18.0, 0.0), (45.0, 0.35)] {
            let half = bx([0.0, -200.0, -200.0], [400.0, 400.0, 400.0]);
            let t = crate::transform::Transform::rotation(DVec3::ZERO, DVec3::Z, turn).unwrap();
            let half = half.transformed(&t);
            let t = crate::transform::Transform::translation(DVec3::X * from);
            let half = half.transformed(&t);
            let what = format!("{shape:?} at {from}, {turn}");
            let a = solid(subtract(&whole, &half), &what);
            let b = solid(intersect(&whole, &half), &what);
            let again = solid(unite(&a, &b), &what);
            assert_eq!(check_solid_deep(&again), Ok(()), "{what}");
            let (v, w) = (volume(&whole), volume(&again));
            assert!((v - w).abs() < 1e-6 * v, "{what}: {v} {w}");
            assert_eq!(again.faces.len(), whole.faces.len(), "{what}");
        }
    }
}
