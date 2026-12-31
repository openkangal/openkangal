// SPDX-License-Identifier: AGPL-3.0-or-later
//! The metal of a weld for the preview: the face of the bead, piece by piece.
//! No body of the product: it is drawn and thrown away.

use crate::welds::Now;
use glam::DVec3;
use kangal_kernel::geom::{Mesh, Tri};

pub(super) fn mesh(now: &Now, start: f64, end: f64, piece: Option<f64>) -> Mesh {
    let mut out = Mesh::default();
    for run in &now.runs {
        let metal = run.metal(start, end, piece);
        let mut at = 0.0;
        for (i, w) in run.path.windows(2).enumerate() {
            let long = w[0].distance(w[1]);
            for [a, b] in &metal {
                let (a, b) = (a.max(at) - at, b.min(at + long) - at);
                if b > a && long > 0.0 {
                    band(&mut out, run.face[i], [a / long, b / long]);
                }
            }
            at += long;
        }
    }
    out
}

fn band(out: &mut Mesh, [a, b, c, d]: [DVec3; 4], [from, to]: [f64; 2]) {
    let p = [
        a.lerp(c, from),
        b.lerp(d, from),
        b.lerp(d, to),
        a.lerp(c, to),
    ];
    let normal = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or_zero();
    // Seen from both sides.
    for (corners, normal) in [
        ([p[0], p[1], p[2]], normal),
        ([p[0], p[2], p[3]], normal),
        ([p[0], p[2], p[1]], -normal),
        ([p[0], p[3], p[2]], -normal),
    ] {
        let face = 0;
        let p = corners;
        out.tris.push(Tri { p, normal, face });
    }
    for i in 0..4 {
        out.edges.push([p[i], p[(i + 1) % 4]]);
        out.edge_of.push(0);
    }
}
