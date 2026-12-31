// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures inside a bar from those on its ends (docs/design/
//! design-loop.md, "Results that travel"): they change evenly along it.

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::heat::{from_walls, WarmSkin};
use kangal_analysis::*;

const LONG: f64 = 60.0;
const HIGH: [f64; 2] = [12.0, 8.0];

/// The end at `x` as two triangles that look away from the bar.
fn end(x: f64, nodes: &mut Vec<DVec3>, triangles: &mut Vec<[u32; 3]>) {
    let first = nodes.len() as u32;
    let [y, z] = HIGH;
    nodes.extend([[0.0, 0.0], [y, 0.0], [y, z], [0.0, z]].map(|[y, z]| DVec3::new(x, y, z)));
    let own = [[0, 1, 2], [0, 2, 3]].map(|t: [u32; 3]| t.map(|n| n + first));
    let turned = own.map(|[a, b, c]| [a, c, b]);
    triangles.extend(if x > 0.0 { own } else { turned });
}

#[test]
fn a_bar_between_two_warm_ends() {
    let solid = block(LONG, HIGH[0], HIGH[1]);
    let mut stage = |_| true;
    let mut watch = Watch {
        stage: &mut stage,
        stopped: || false,
    };
    let meshed = mesh(&solid, &MeshSpec::of_size(5.0), &mut watch).unwrap();
    let (mut nodes, mut triangles) = (Vec::new(), Vec::new());
    end(0.0, &mut nodes, &mut triangles);
    end(LONG, &mut nodes, &mut triangles);
    let kelvin: Vec<f64> = nodes.iter().map(|n| 300.0 + 2.0 * n.x).collect();
    let skin = WarmSkin {
        nodes: &nodes,
        triangles: &triangles,
        kelvin: &kelvin,
    };
    let stopped: fn() -> bool = || false;
    let inside = from_walls(skin, &meshed, &stopped).unwrap();
    for (p, t) in meshed.places().iter().zip(&inside) {
        let hand = 300.0 + 2.0 * p.x;
        assert!((t - hand).abs() < 0.05, "{t} for {hand} at {p}");
    }
    let away: Vec<DVec3> = nodes.iter().map(|n| *n + DVec3::Z * 90.0).collect();
    let elsewhere = WarmSkin {
        nodes: &away,
        ..skin
    };
    assert!(from_walls(elsewhere, &meshed, &stopped).is_err());
}
