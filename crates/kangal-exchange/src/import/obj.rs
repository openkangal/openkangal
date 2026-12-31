// SPDX-License-Identifier: AGPL-3.0-or-later
//! OBJ reading: the points (`v`), directions (`vn`) and faces (`f`) of the text
//! format; materials, groups and curves are left out.

use super::points::{sorted, Scanned};
use super::ImportError;
use glam::DVec3;

pub fn read(bytes: &[u8]) -> Result<Scanned, ImportError> {
    let text = String::from_utf8_lossy(bytes);
    let (mut points, mut normals) = (Vec::new(), Vec::new());
    let mut faces: Vec<Vec<u32>> = Vec::new();
    // A line that ends with a backslash goes on in the next.
    let mut whole = String::new();
    for (n, line) in text.lines().enumerate() {
        let bad = || ImportError::new("err_scan_line", (n + 1).to_string());
        if let Some(part) = line.trim_end().strip_suffix('\\') {
            whole.push_str(part);
            whole.push(' ');
            continue;
        }
        whole.push_str(line);
        let own = std::mem::take(&mut whole);
        let mut words = own.split('#').next().unwrap_or("").split_whitespace();
        let first = words.next();
        match first {
            Some("v" | "vn") => {
                let three: Option<Vec<f64>> = words.take(3).map(|w| w.parse().ok()).collect();
                let three = three.filter(|v| v.len() == 3).ok_or_else(bad)?;
                let p = DVec3::new(three[0], three[1], three[2]);
                match first {
                    Some("v") => points.push(p),
                    _ => normals.push(p),
                }
            }
            Some("f") => {
                let corner = |w: &str| -> Option<u32> {
                    let k: i64 = w.split('/').next()?.parse().ok()?;
                    // Counted from 1, or back from the last one so far.
                    let k = if k < 0 {
                        points.len() as i64 + k
                    } else {
                        k - 1
                    };
                    u32::try_from(k).ok()
                };
                let face: Option<Vec<u32>> = words.map(corner).collect();
                faces.push(face.ok_or_else(bad)?);
            }
            _ => {}
        }
    }
    sorted(points, normals, &faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_of_every_spelling_are_read() {
        let text = "mtllib a.mtl\nv 0 0 0\nv 2 0 0 1 0 0\nv 2 2 0\nv 0 2 0\nvn 0 0 1\n\
                    usemtl red\nf 1//1 2//1 \\\n3//1\nf -4/1/1 -2/1/1 -1/1/1 # the other half\n";
        let Scanned::Mesh(m) = read(text.as_bytes()).unwrap() else {
            panic!("faces");
        };
        assert_eq!((m.vertices.len(), m.triangles.len()), (4, 2));
        assert!((m.properties(1.0).area - 4.0).abs() < 1e-12);
        let quad = "v 0 0 0\nv 2 0 0\nv 2 2 0\nv 0 2 0\nf 1 2 3 4\n";
        let Scanned::Mesh(m) = read(quad.as_bytes()).unwrap() else {
            panic!("a face");
        };
        assert_eq!(m.triangles.len(), 2);
    }

    #[test]
    fn a_file_without_faces_is_points() {
        let found = read(b"v 0 0 0\nv 1 0 0\nvn 0 0 1\nvn 0 0 1\n").unwrap();
        assert!(matches!(found, Scanned::Points(c) if c.normals.len() == 2));
        assert_eq!(read(b"v 0 0\n").unwrap_err().detail, "1");
        assert_eq!(
            read(b"v 0 0 0\nf 1 2 3\n").unwrap_err().key,
            "err_scan_corner"
        );
        assert_eq!(read(b"o nothing\n").unwrap_err().key, "err_scan_empty");
    }
}
