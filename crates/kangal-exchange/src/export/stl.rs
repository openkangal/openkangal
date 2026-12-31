// SPDX-License-Identifier: AGPL-3.0-or-later
//! STL: binary (one stream of triangles, the format has no way to name bodies)
//! and ASCII (one `solid` per body). Normals come from the triangle's own
//! corners, so they agree with the counter-clockwise winding.

use super::{clean, normal_of, Body};

/// Binary STL: 80 header bytes, the triangle count, then per triangle the
/// normal and three corners as little-endian `f32` and a zero attribute.
pub(super) fn binary(bodies: &[Body]) -> Vec<u8> {
    let count: usize = bodies.iter().map(|b| b.mesh.tris.len()).sum();
    let mut out = Vec::with_capacity(84 + 50 * count);
    let mut header = [0u8; 80];
    let text = concat!(
        kangal_base::name::shown!(),
        " binary STL, units: millimetres"
    )
    .as_bytes();
    header[..text.len()].copy_from_slice(text);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(count as u32).to_le_bytes());
    for body in bodies {
        for t in &body.mesh.tris {
            let n = normal_of(t.p);
            for v in [n, t.p[0], t.p[1], t.p[2]] {
                for c in [v.x, v.y, v.z] {
                    out.extend_from_slice(&(clean(c) as f32).to_le_bytes());
                }
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
    }
    out
}

fn float(v: f64) -> String {
    format!("{:.7e}", clean(v) as f32)
}

fn name_of(body: &Body) -> String {
    // Names are one word in STL.
    let name: String = body
        .name
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect();
    if name.is_empty() {
        "body".to_owned()
    } else {
        name
    }
}

/// ASCII STL: a `solid ... endsolid` block per body.
pub(super) fn ascii(bodies: &[Body]) -> Vec<u8> {
    let mut out = String::new();
    for body in bodies {
        let name = name_of(body);
        out.push_str(&format!("solid {name}\n"));
        for t in &body.mesh.tris {
            let n = normal_of(t.p);
            out.push_str(&format!(
                "  facet normal {} {} {}\n    outer loop\n",
                float(n.x),
                float(n.y),
                float(n.z)
            ));
            for p in t.p {
                out.push_str(&format!(
                    "      vertex {} {} {}\n",
                    float(p.x),
                    float(p.y),
                    float(p.z)
                ));
            }
            out.push_str("    endloop\n  endfacet\n");
        }
        out.push_str(&format!("endsolid {name}\n"));
    }
    out.into_bytes()
}
