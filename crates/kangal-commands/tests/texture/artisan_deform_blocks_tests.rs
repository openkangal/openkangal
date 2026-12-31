// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bend, twist, taper, shear and pull as blocks (docs/design/artisan-core.md
//! §18): what the maps keep and change is worked out by hand.

use super::artisan_body_blocks_tests::Blocks;
use crate::artisan_geometry::shape_of;
use glam::DVec3;
use kangal_artisan::{NodeId, Value};

/// A bar of 10 x 10 along z from 0 to 100, centred on the axis.
fn bar(g: &mut Blocks) -> NodeId {
    let id = g.add("solid.box@1");
    for (port, v) in [("x", 10.0), ("y", 10.0), ("z", 100.0)] {
        g.number(id, port, v);
    }
    let to = g.add("transform.move@1");
    g.wire((id, "body"), (to, "geometry"));
    let v = g.values(id, "body");
    let points = &shape_of(&v[0]).unwrap().solid.vertices;
    let low = points.iter().fold(DVec3::INFINITY, |a, p| a.min(*p));
    let by = DVec3::new(-5.0, -5.0, 0.0) - low;
    g.set(to, "vector", vec![Value::Vector(by)]);
    to
}

fn changed(g: &mut Blocks, ty: &str, port: &str, v: f64) -> (f64, DVec3, DVec3) {
    let bar = bar(g);
    let id = g.add(ty);
    g.wire((bar, "geometry"), (id, "geometry"));
    g.number(id, port, v);
    let made = g.values(id, "geometry");
    let solid = &shape_of(&made[0]).unwrap().solid;
    let points = || solid.vertices.iter().copied();
    let volume = crate::measure::solid_properties(solid).unwrap().volume;
    (
        volume,
        points().fold(DVec3::INFINITY, DVec3::min),
        points().fold(DVec3::NEG_INFINITY, DVec3::max),
    )
}

#[test]
fn a_bar_is_bent_twisted_tapered_and_sheared() {
    let close = |a: f64, b: f64, by: f64| assert!((a - b).abs() < by, "{a} is not {b}");
    let mut g = Blocks::default();
    // About its own middle a bend and a twist keep the volume.
    let (v, _, hi) = changed(&mut g, "transform.bend@1", "angle", 0.8);
    close(v, 10_000.0, 2.0);
    // The arc's radius is 125: its end is 125 (1 - cos 0.8) to the side.
    assert!(hi.x > 125.0 * (1.0 - 0.8f64.cos()), "{hi}");
    let (v, ..) = changed(&mut g, "transform.twist@1", "angle", 1.0);
    close(v, 10_000.0, 2.0);
    // Half as wide at the end: a frustum, (1 + 1/2 + 1/4) / 3 of the bar.
    let (v, ..) = changed(&mut g, "transform.taper@1", "factor", 0.5);
    close(v, 10_000.0 * 1.75 / 3.0, 1.0);
    let (v, lo, hi) = changed(&mut g, "transform.shear@1", "distance", 20.0);
    close(v, 10_000.0, 1.0);
    close(lo.x, -5.0, 1e-9);
    close(hi.x, 25.0, 1e-9);
}
