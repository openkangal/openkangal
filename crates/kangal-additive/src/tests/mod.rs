// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a build must come to where the answer is known.

mod bridge;
mod cuts;
mod grids;
mod growing;
mod heated;
mod oven;
mod props;
mod rounds;
mod warm;

use glam::DVec3;
use kangal_kernel::geom::Tri;

/// The closed skins of some boxes.
fn boxes(all: &[[DVec3; 2]]) -> Vec<Tri> {
    let mut out = Vec::new();
    for [lo, hi] in all {
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (from, sign) in [(lo, -1.0), (hi, 1.0)] {
                let corner = |a: bool, b: bool| {
                    let mut p = *from;
                    p[u] = if a { hi[u] } else { lo[u] };
                    p[v] = if b { hi[v] } else { lo[v] };
                    p
                };
                let [a, b, c, d] = [
                    corner(false, false),
                    corner(true, false),
                    corner(true, true),
                    corner(false, true),
                ];
                let mut normal = DVec3::ZERO;
                normal[axis] = sign;
                for p in [[a, b, c], [a, c, d]] {
                    let p = if sign > 0.0 { p } else { [p[0], p[2], p[1]] };
                    let face = out.len() as u32 / 2;
                    out.push(Tri { p, normal, face });
                }
            }
        }
    }
    out
}

fn a_box(lo: [f64; 3], hi: [f64; 3]) -> [DVec3; 2] {
    [DVec3::from(lo), DVec3::from(hi)]
}

fn never() -> bool {
    false
}
