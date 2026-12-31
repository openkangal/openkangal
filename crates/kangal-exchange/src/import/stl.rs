// SPDX-License-Identifier: AGPL-3.0-or-later
//! STL reading: binary (80 header bytes, a count, 50 bytes a triangle) and
//! ASCII (`solid ... facet normal ... outer loop vertex ... endsolid`).
//!
//! A binary file may begin with the word `solid` too, so the kind is told
//! by the size: a binary file is exactly `84 + 50 n` bytes for the count
//! `n` it gives. Corners are welded (same place within a millionth of the
//! file's size), triangles that collapse are dropped, and each triangle
//! keeps its corners' order: the normal written in the file is ignored, as
//! most programs do (it is often zero or wrong).

use super::mesh::MeshData;
use super::ImportError;
use glam::DVec3;
use std::collections::HashMap;

/// Reads an STL file into a welded mesh in the file's own unit.
pub fn read(bytes: &[u8]) -> Result<MeshData, ImportError> {
    let soup = if is_binary(bytes) {
        binary(bytes)?
    } else {
        ascii(bytes)?
    };
    let mesh = weld(&soup);
    match mesh.triangles.is_empty() {
        // None, or none that is more than a line.
        true => Err(ImportError::new("err_stl_empty", String::new())),
        false => Ok(mesh),
    }
}

fn is_binary(bytes: &[u8]) -> bool {
    if bytes.len() < 84 {
        return false;
    }
    let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    n.checked_mul(50).and_then(|b| b.checked_add(84)) == Some(bytes.len())
}

fn binary(bytes: &[u8]) -> Result<Vec<[DVec3; 3]>, ImportError> {
    let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let f =
        |at: usize| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let base = 84 + 50 * i + 12;
        let p = |k: usize| {
            let at = base + 12 * k;
            DVec3::new(f(at) as f64, f(at + 4) as f64, f(at + 8) as f64)
        };
        let t = [p(0), p(1), p(2)];
        if t.iter().any(|v| !v.is_finite()) {
            return Err(ImportError::new(
                "err_stl_bad_number",
                format!("triangle {}", i + 1),
            ));
        }
        out.push(t);
    }
    Ok(out)
}

fn ascii(bytes: &[u8]) -> Result<Vec<[DVec3; 3]>, ImportError> {
    let text = String::from_utf8_lossy(bytes);
    let mut words = text.split_ascii_whitespace().peekable();
    if !words
        .peek()
        .is_some_and(|w| w.eq_ignore_ascii_case("solid"))
    {
        return Err(ImportError::new("err_stl_not_stl", String::new()));
    }
    let mut out = Vec::new();
    let mut corners: Vec<DVec3> = Vec::with_capacity(3);
    while let Some(w) = words.next() {
        if w.eq_ignore_ascii_case("vertex") {
            let mut xyz = [0.0; 3];
            for c in &mut xyz {
                let word = words.next().unwrap_or("");
                *c = word
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| {
                        ImportError::new(
                            "err_stl_bad_number",
                            format!("triangle {}: '{word}'", out.len() + 1),
                        )
                    })?;
            }
            corners.push(DVec3::from_array(xyz));
        } else if w.eq_ignore_ascii_case("endloop") {
            // A facet of more than three corners is a fan.
            for k in 1..corners.len().saturating_sub(1) {
                out.push([corners[0], corners[k], corners[k + 1]]);
            }
            corners.clear();
        }
    }
    Ok(out)
}

/// Shares corners that lie at the same place and drops triangles with two
/// equal corners.
pub(super) fn weld(soup: &[[DVec3; 3]]) -> MeshData {
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for p in soup.iter().flatten() {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let size = (hi - lo).max_element().max(1e-9);
    let cell = size * 1e-6;
    let key = |p: DVec3| {
        let q = (p - lo) / cell;
        (q.x.round() as i64, q.y.round() as i64, q.z.round() as i64)
    };
    let mut index: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut mesh = MeshData::default();
    for t in soup {
        let mut ids = [0u32; 3];
        for (k, p) in t.iter().enumerate() {
            ids[k] = *index.entry(key(*p)).or_insert_with(|| {
                mesh.vertices.push(*p);
                (mesh.vertices.len() - 1) as u32
            });
        }
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
            mesh.triangles.push(ids);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_bodies() -> Vec<crate::export::Body> {
        let f = kangal_kernel::geom::Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let solid = kangal_kernel::primitive::make_box(&f, 10.0, 20.0, 30.0).unwrap();
        vec![crate::export::Body {
            name: "box".into(),
            mesh: kangal_kernel::tess::tessellate(&solid),
            beams: None,
            appearance: None,
        }]
    }

    #[test]
    fn binary_and_ascii_files_of_our_export_read_back_closed() {
        for format in [
            crate::export::Format::StlBinary,
            crate::export::Format::StlAscii,
        ] {
            let bytes = crate::export::encode(format, &cube_bodies());
            let m = read(&bytes).unwrap();
            assert!(m.is_closed(), "{format:?}");
            assert_eq!(m.vertices.len(), 8, "{format:?}");
            let p = m.properties(1.0);
            assert!((p.volume.unwrap() - 6000.0).abs() < 1e-3, "{format:?}");
            assert!((p.area - 2200.0).abs() < 1e-3, "{format:?}");
        }
    }

    #[test]
    fn a_binary_file_that_begins_with_solid_is_still_binary() {
        let mut bytes = crate::export::encode(crate::export::Format::StlBinary, &cube_bodies());
        bytes[..5].copy_from_slice(b"solid");
        assert_eq!(read(&bytes).unwrap().triangles.len(), 12);
    }

    #[test]
    fn broken_files_are_refused_by_key() {
        assert_eq!(read(b"hello").unwrap_err().key, "err_stl_not_stl");
        assert_eq!(
            read(b"solid x\nendsolid x\n").unwrap_err().key,
            "err_stl_empty"
        );
        let bad = b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 zz\n";
        assert_eq!(read(bad).unwrap_err().key, "err_stl_bad_number");
    }
}
