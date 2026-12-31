// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wavefront OBJ: one `o` group per body, welded vertices, one normal per
//! distinct face direction (flat shading, so the sharp edges of a part stay
//! sharp). Indices count across the whole file, as the format requires.

use super::{clean, normal_of, weld, Body};
use std::collections::HashMap;
use std::fmt::Write;

fn num(v: f64) -> f64 {
    clean(v)
}

pub(super) fn encode(bodies: &[Body]) -> Vec<u8> {
    let mut out = String::from(concat!(
        "# ",
        kangal_base::name::shown!(),
        " OBJ export, units: millimetres\n"
    ));
    let (mut v_base, mut n_base) = (0usize, 0usize);
    for body in bodies {
        let welded = weld(&body.mesh);
        // Normals, shared by triangles that face the same way (1e-6 grid).
        let mut normals: Vec<[f64; 3]> = Vec::new();
        let mut normal_index: HashMap<[i64; 3], usize> = HashMap::new();
        let mut face_normals = Vec::with_capacity(welded.triangles.len());
        for t in &welded.triangles {
            let n = normal_of(t.map(|i| welded.vertices[i as usize]));
            let key = [n.x, n.y, n.z].map(|c| (c * 1e6).round() as i64);
            let id = *normal_index.entry(key).or_insert_with(|| {
                normals.push([n.x, n.y, n.z]);
                normals.len() - 1
            });
            face_normals.push(id);
        }
        let name: String = body
            .name
            .chars()
            .map(|c| if c.is_whitespace() { '_' } else { c })
            .collect();
        let _ = writeln!(out, "o {}", if name.is_empty() { "body" } else { &name });
        for v in &welded.vertices {
            let _ = writeln!(out, "v {} {} {}", num(v.x), num(v.y), num(v.z));
        }
        for n in &normals {
            let _ = writeln!(out, "vn {} {} {}", num(n[0]), num(n[1]), num(n[2]));
        }
        for (t, n) in welded.triangles.iter().zip(&face_normals) {
            let n = n_base + n + 1;
            let _ = writeln!(
                out,
                "f {a}//{n} {b}//{n} {c}//{n}",
                a = v_base + t[0] as usize + 1,
                b = v_base + t[1] as usize + 1,
                c = v_base + t[2] as usize + 1,
            );
        }
        v_base += welded.vertices.len();
        n_base += normals.len();
    }
    out.into_bytes()
}
