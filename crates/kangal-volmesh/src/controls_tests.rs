// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `controls`: refusals, and the sources collected.

use super::*;
use crate::{Bias, EdgeDivisions};

fn block() -> Solid {
    kangal_geom::primitive::make_box(&Frame::WORLD, 40.0, 20.0, 10.0).unwrap()
}

#[test]
fn nonsense_is_refused_by_name() {
    let s = block();
    let sphere = |radius| Region::Sphere {
        center: DVec3::ZERO,
        radius,
    };
    let refused = |set: &dyn Fn(&mut MeshOptions), word: &str| {
        let mut o = MeshOptions::new(5.0);
        set(&mut o);
        match Controls::new(&s, &o) {
            Err(MeshError::BadInput(text)) => {
                assert!(text.contains(word), "{text:?} does not say {word:?}");
            }
            Err(e) => panic!("{word}: {e}"),
            Ok(_) => panic!("{word}: accepted"),
        }
    };
    refused(&|o| o.local_sizes.push((6, 1.0)), "face 6");
    refused(&|o| o.edge_sizes.push((12, 1.0)), "edge 12");
    refused(&|o| o.edge_sizes.push((0, 0.0)), "edge 0");
    refused(&|o| o.vertex_sizes.push((8, 1.0)), "vertex 8");
    refused(&|o| o.max_size = Some(f64::NAN), "largest");
    refused(&|o| o.min_size = Some(6.0), "smallest");
    refused(&|o| o.growth = 0.9, "growth");
    refused(&|o| o.per_circle = Some(2), "circle");
    let influence = |region, size| {
        move |o: &mut MeshOptions| {
            o.influences.push(Influence { region, size });
        }
    };
    refused(&influence(sphere(0.0), 1.0), "radius");
    refused(&influence(sphere(1.0), -1.0), "size");
    let skewed = Frame {
        y: DVec3::new(0.6, 0.8, 0.0),
        ..Frame::WORLD
    };
    let skewed = Region::Box {
        frame: skewed,
        size: DVec3::ONE,
    };
    refused(&influence(skewed, 1.0), "axes");
    let point = |radius| SizePoint {
        at: DVec3::ZERO,
        radius,
        size: 1.0,
    };
    refused(&|o| o.points.push(point(-1.0)), "point");
    let divided = |edge, count, bias| EdgeDivisions { edge, count, bias };
    refused(&|o| o.divisions.push(divided(12, 3, Bias::Even)), "edge 12");
    refused(
        &|o| o.divisions.push(divided(1, 0, Bias::Even)),
        "at least 1",
    );
    refused(&|o| o.divisions.push(divided(1, 3, Bias::End(0.5))), "bias");
}

#[test]
fn the_smallest_size_counts_sizes_and_pieces() {
    let s = block();
    let long = (0..12)
        .find(|&e| {
            let e = &s.edges[e];
            (s.vertices[e.start].distance(s.vertices[e.end]) - 40.0).abs() < 1e-9
        })
        .unwrap();
    let mut o = MeshOptions::new(5.0);
    assert_eq!(
        Controls::new(&s, &o).unwrap().smallest(),
        f64::INFINITY,
        "no controls"
    );
    o.edge_sizes.push((0, 2.0));
    assert_eq!(Controls::new(&s, &o).unwrap().smallest(), 2.0);
    // 1 3 9 27 of 40.
    o.divisions.push(EdgeDivisions {
        edge: long,
        count: 4,
        bias: Bias::Start(27.0),
    });
    assert!((Controls::new(&s, &o).unwrap().smallest() - 1.0).abs() < 1e-9);
}
