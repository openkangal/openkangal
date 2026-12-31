// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes and bare points of a scanner (docs/design/import.md, *Meshes*): STL,
//! PLY, OBJ and lists of points.

use super::mesh::MeshData;
use super::{obj, ply, stl, ImportError};
use glam::{DVec2, DVec3};

/// Points without triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cloud {
    pub points: Vec<DVec3>,
    /// The way the surface looks at each, where the file says it; else empty.
    pub normals: Vec<DVec3>,
}

/// What a file of a scanner holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Scanned {
    Mesh(MeshData),
    Points(Cloud),
}

/// The file endings read here.
pub const MESHES: &[&str] = &["stl", "ply", "obj", "xyz", "asc", "pts"];

/// Reads the file `name`, in its own unit.
pub fn read(name: &str, bytes: &[u8]) -> Result<Scanned, ImportError> {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match ending.as_deref() {
        Some("ply") => ply::read(bytes),
        Some("obj") => obj::read(bytes),
        Some("xyz" | "asc" | "pts") => list(bytes),
        _ => stl::read(bytes).map(Scanned::Mesh),
    }
}

/// `found` as a mesh, or as bare points when it has no faces.
pub(super) fn sorted(
    points: Vec<DVec3>,
    normals: Vec<DVec3>,
    faces: &[Vec<u32>],
) -> Result<Scanned, ImportError> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err(ImportError::new("err_scan_number", String::new()));
    }
    if points.is_empty() {
        return Err(ImportError::new("err_scan_empty", String::new()));
    }
    if faces.is_empty() {
        let is_whole = normals.len() == points.len() && normals.iter().all(|n| n.is_finite());
        let normals = match is_whole {
            true => normals,
            false => Vec::new(),
        };
        return Ok(Scanned::Points(Cloud { points, normals }));
    }
    let count = points.len();
    if let Some(bad) = faces.iter().flatten().find(|i| **i as usize >= count) {
        return Err(ImportError::new("err_scan_corner", (bad + 1).to_string()));
    }
    let soup: Vec<[DVec3; 3]> = (faces.iter())
        .flat_map(|f| cut(&points, f))
        .map(|t| t.map(|i| points[i as usize]))
        .collect();
    // Many programs write every triangle with corners of its own.
    let mesh = stl::weld(&soup);
    match mesh.triangles.is_empty() {
        true => Err(ImportError::new("err_scan_empty", String::new())),
        false => Ok(Scanned::Mesh(mesh)),
    }
}

/// A face cut into triangles, ear by ear, in the plane it lies about.
fn cut(points: &[DVec3], face: &[u32]) -> Vec<[u32; 3]> {
    if face.len() < 3 {
        return Vec::new();
    }
    if face.len() == 3 {
        return vec![[face[0], face[1], face[2]]];
    }
    let at = |i: u32| points[i as usize];
    let normal: DVec3 = (0..face.len())
        .map(|k| {
            let (a, b) = (at(face[k]), at(face[(k + 1) % face.len()]));
            (a - at(face[0])).cross(b - at(face[0]))
        })
        .sum();
    let Some(normal) = normal.try_normalize() else {
        return Vec::new();
    };
    let (x, y) = normal.any_orthonormal_pair();
    let y = if x.cross(y).dot(normal) < 0.0 { -y } else { y };
    let flat = |i: u32| DVec2::new(at(i).dot(x), at(i).dot(y));
    let left = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    let mut ring = face.to_vec();
    let mut out = Vec::with_capacity(face.len() - 2);
    while ring.len() > 3 {
        let n = ring.len();
        let is_ear = |k: &usize| {
            let own = [ring[(k + n - 1) % n], ring[*k], ring[(k + 1) % n]];
            let [a, b, c] = own.map(flat);
            let is_inside = |i: &u32| {
                let p = flat(*i);
                !own.contains(i)
                    && left(a, b, p) >= 0.0
                    && left(b, c, p) >= 0.0
                    && left(c, a, p) >= 0.0
            };
            left(a, b, c) > 0.0 && !ring.iter().any(is_inside)
        };
        // A face that crosses itself has none: then the first corner goes.
        let k = (0..n).find(is_ear).unwrap_or(0);
        out.push([ring[(k + n - 1) % n], ring[k], ring[(k + 1) % n]]);
        ring.remove(k);
    }
    out.push([ring[0], ring[1], ring[2]]);
    out
}

/// A list of points: three numbers a line, or six with the direction. Three
/// more that are no direction, such as colours, are left out.
fn list(bytes: &[u8]) -> Result<Scanned, ImportError> {
    let text = String::from_utf8_lossy(bytes);
    let (mut points, mut normals) = (Vec::new(), Vec::new());
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        let is_word = |c: char| c.is_alphabetic() && !matches!(c, 'e' | 'E');
        let has_words = line.starts_with(['#', '/']) || line.contains(is_word);
        // Heads and remarks; the first line may give the number of points.
        let of = |s: &str| s.parse::<f64>().ok();
        let numbers = line.split([' ', '\t', ',', ';']).filter(|w| !w.is_empty());
        let numbers: Option<Vec<f64>> = numbers.map(of).collect();
        let is_head = points.is_empty() && numbers.as_ref().is_none_or(|v| v.len() < 3);
        if line.is_empty() || has_words || is_head {
            continue;
        }
        let bad = || ImportError::new("err_scan_line", (n + 1).to_string());
        let v = numbers.filter(|v| v.len() >= 3).ok_or_else(bad)?;
        points.push(DVec3::new(v[0], v[1], v[2]));
        // The direction stands last: after the colour where there are nine.
        if let Some(d) = v.len().checked_sub(3).filter(|k| *k >= 3) {
            let d = DVec3::new(v[d], v[d + 1], v[d + 2]);
            if (d.length() - 1.0).abs() < 0.01 {
                normals.push(d);
            }
        }
    }
    sorted(points, normals, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_of_points_are_read_with_their_directions() {
        let text = "# a scan\n3\n0 0 0 0 0 1\n1, 0, 0, 0, 0, 1\n0;1;1e0;0;1;0\n";
        let Scanned::Points(c) = read("a.xyz", text.as_bytes()).unwrap() else {
            panic!("no triangles");
        };
        assert_eq!(c.points[2], DVec3::new(0.0, 1.0, 1.0));
        assert_eq!(c.normals, [DVec3::Z, DVec3::Z, DVec3::Y]);
        // Colours are no directions.
        let text = "0 0 0 255 0 0\n1 0 0 255 0 0\n";
        let Scanned::Points(c) = read("a.ASC", text.as_bytes()).unwrap() else {
            panic!("no triangles");
        };
        assert_eq!((c.points.len(), c.normals.len()), (2, 0));
        let e = read("a.pts", b"0 0 0\n1 2\n").unwrap_err();
        assert_eq!((e.key, e.detail.as_str()), ("err_scan_line", "2"));
        assert_eq!(read("a.pts", b"").unwrap_err().key, "err_scan_empty");
    }

    /// An L: its inner corner is no ear, and no triangle lies outside.
    #[test]
    fn a_hollow_face_is_cut_inside_of_itself() {
        let flat = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 3), (0, 3)];
        let points: Vec<DVec3> = (flat.iter())
            .map(|(x, y)| DVec3::new(f64::from(*x), f64::from(*y), 2.0))
            .collect();
        let area = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| points[i as usize]);
            0.5 * (b - a).cross(c - a).z
        };
        let cuts = cut(&points, &[0, 1, 2, 3, 4, 5]);
        assert_eq!(cuts.len(), 4);
        assert!(cuts.iter().all(|t| area(t) > 0.0));
        assert!((cuts.iter().map(area).sum::<f64>() - 6.0).abs() < 1e-12);
    }
}
