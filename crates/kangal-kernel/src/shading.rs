// SPDX-License-Identifier: AGPL-3.0-or-later
//! The normals a display mesh is lit with, so that a curved face looks
//! curved and not like the flat triangles it is drawn with.

use crate::brep::Solid;
use crate::geom::Mesh;
use crate::surface::Surface;
use glam::DVec3;
use std::collections::HashMap;

/// A triangle leaning further than this (cosine, about 40 degrees) from the
/// normal found for its corner keeps its own: the face has a sharp bend
/// there, or no normal (a pole).
const SAME_BEND: f64 = 0.77;

/// The unit normal to light each corner of each triangle of `mesh` (a mesh
/// of `solid`) with, in the order of `mesh.tris`. On cylinders, cones,
/// spheres and tori it is that of the surface, so that faces that meet
/// smoothly are lit alike along their common edge; on free-form faces it is
/// the mean of the triangles of the face about the corner, weighted by
/// their angles there: close enough to be looked at, and it costs no
/// projection. What needs the exact normal (zebra stripes) takes
/// [`crate::tess::exact_vertex_normals`].
pub fn shading_normals(solid: &Solid, mesh: &Mesh) -> Vec<[DVec3; 3]> {
    enum Way<'a> {
        Flat,
        Of(&'a Surface, bool),
        Mean,
    }
    let way = |face: u32| match solid.faces.get(face as usize) {
        None => Way::Flat,
        Some(f) => match &f.surface {
            Surface::Plane(_) => Way::Flat,
            s @ (Surface::Cylinder(_)
            | Surface::Cone(_)
            | Surface::Sphere(_)
            | Surface::Torus(_)) => Way::Of(s, f.reversed),
            _ => Way::Mean,
        },
    };
    let sums = corner_sums(mesh, |face| matches!(way(face), Way::Mean));
    (mesh.tris.iter())
        .map(|t| {
            t.p.map(|p| {
                let n = match way(t.face) {
                    Way::Flat => return t.normal,
                    Way::Of(s, reversed) => {
                        let n = s.normal(s.project(p));
                        if reversed {
                            -n
                        } else {
                            n
                        }
                    }
                    Way::Mean => sums.get(&corner(t.face, p)).copied().unwrap_or_default(),
                };
                bent_or_flat(n, t.normal)
            })
        })
        .collect()
}

/// The normals to light `mesh` with where its solid is not at hand (a
/// preview): the mean of the triangles of a face about each corner.
pub fn mean_normals(mesh: &Mesh) -> Vec<[DVec3; 3]> {
    let sums = corner_sums(mesh, |_| true);
    (mesh.tris.iter())
        .map(|t| {
            t.p.map(|p| {
                let sum = sums.get(&corner(t.face, p)).copied().unwrap_or_default();
                bent_or_flat(sum, t.normal)
            })
        })
        .collect()
}

/// Triangles that lean from each other by less than this (cosine, 35
/// degrees) are one bent surface, by more they meet at an edge.
const CREASE: f64 = 0.819_152_044_288_991_8;

/// The normals to light bare triangles with (a mesh from a file, the skin
/// of an analysis), which know no faces: at each corner the mean of the
/// triangles that meet there and lean little from this one. Edges stay
/// sharp, bent places look bent.
pub fn crease_normals(tris: &[[DVec3; 3]]) -> Vec<[DVec3; 3]> {
    let flat: Vec<DVec3> = (tris.iter())
        .map(|[a, b, c]| (*b - *a).cross(*c - *a).normalize_or_zero())
        .collect();
    // -0 and 0 are one place.
    let place = |p: DVec3| (p + DVec3::ZERO).to_array().map(f64::to_bits);
    let mut at: HashMap<[u64; 3], Vec<(u32, f32)>> = HashMap::with_capacity(tris.len());
    for (i, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let angle = (t[(k + 1) % 3] - t[k]).angle_between(t[(k + 2) % 3] - t[k]);
            if angle.is_finite() {
                let around = at.entry(place(t[k])).or_default();
                around.push((i as u32, angle as f32));
            }
        }
    }
    (tris.iter().zip(&flat))
        .map(|(t, &own)| {
            t.map(|p| {
                let around = at.get(&place(p)).map_or(&[][..], Vec::as_slice);
                let sum: DVec3 = (around.iter())
                    .map(|&(i, angle)| (flat[i as usize], f64::from(angle)))
                    .filter(|(n, _)| n.dot(own) > CREASE)
                    .map(|(n, angle)| n * angle)
                    .sum();
                bent_or_flat(sum, own)
            })
        })
        .collect()
}

/// A corner of the triangles of a face.
type Corner = (u32, [u64; 3]);

fn corner(face: u32, p: DVec3) -> Corner {
    (face, p.to_array().map(f64::to_bits))
}

/// The normals of the triangles about each corner of the faces `of` takes,
/// weighted by their angles there and summed.
fn corner_sums(mesh: &Mesh, of: impl Fn(u32) -> bool) -> HashMap<Corner, DVec3> {
    let mut sums: HashMap<Corner, DVec3> = HashMap::new();
    for t in mesh.tris.iter().filter(|t| of(t.face)) {
        for k in 0..3 {
            let (a, b) = (t.p[(k + 1) % 3] - t.p[k], t.p[(k + 2) % 3] - t.p[k]);
            let angle = a.angle_between(b);
            if angle.is_finite() {
                *sums.entry(corner(t.face, t.p[k])).or_default() += t.normal * angle;
            }
        }
    }
    sums
}

/// `sum` as a unit normal, or `flat` where the face has a sharp bend.
fn bent_or_flat(sum: DVec3, flat: DVec3) -> DVec3 {
    let n = sum.normalize_or_zero();
    if n.is_finite() && n.dot(flat) > SAME_BEND {
        n
    } else {
        flat
    }
}

/// Cosine of the largest angle between the faces of a smooth edge (half a
/// degree, as the views of a drawing tell them).
const SMOOTH_COS: f64 = 0.999_961_923_064_171_4;

/// Which edges of `solid` are smooth: their two faces run into each other
/// there (the border of a fillet). In the order of its edges.
pub fn smooth_edges(solid: &Solid) -> Vec<bool> {
    let mut faces_of: Vec<Vec<usize>> = vec![Vec::new(); solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            if let Some(faces) = faces_of.get_mut(ce.edge) {
                faces.push(f);
            }
        }
    }
    (solid.edges.iter().zip(&faces_of))
        .map(|(e, faces)| {
            let [a, b] = faces[..] else { return false };
            if a == b {
                return false;
            }
            let (a, b) = (&solid.faces[a], &solid.faces[b]);
            (1..=3).all(|k| {
                let p = e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 4.0);
                let normal = |f: &crate::brep::Face| f.normal(f.surface.project(p));
                normal(a).dot(normal(b)) >= SMOOTH_COS
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use crate::primitive::make_cylinder;
    use crate::tess::{exact_vertex_normals, tessellate};

    #[test]
    fn a_cylinder_is_lit_round_and_its_ends_flat() {
        let f = Frame::WORLD;
        let solid = make_cylinder(&f, 10.0, 5.0).unwrap();
        let mesh = tessellate(&solid);
        let lit = shading_normals(&solid, &mesh);
        assert_eq!(lit.len(), mesh.tris.len());
        let exact = exact_vertex_normals(&solid, &mesh);
        let mut round = 0;
        for ((l, e), t) in lit.iter().zip(&exact).zip(&mesh.tris) {
            for k in 0..3 {
                assert!((l[k] - e[k]).length() < 1e-9);
                round += usize::from((l[k] - t.normal).length() > 1e-3);
            }
        }
        assert!(round > 0, "the round face is lit flat");
    }

    /// A preview is lit nearly as the body it becomes, and flat faces stay
    /// flat up to their sharp edges.
    #[test]
    fn without_the_solid_the_light_is_nearly_the_same() {
        let solid = make_cylinder(&Frame::WORLD, 10.0, 5.0).unwrap();
        let mesh = tessellate(&solid);
        let (with, without) = (shading_normals(&solid, &mesh), mean_normals(&mesh));
        for (a, b) in with.iter().flatten().zip(without.iter().flatten()) {
            assert!(a.dot(*b) > 5f64.to_radians().cos(), "{a} and {b}");
        }
    }

    #[test]
    fn no_edge_of_a_cylinder_is_smooth() {
        let solid = make_cylinder(&Frame::WORLD, 10.0, 5.0).unwrap();
        assert!(smooth_edges(&solid).iter().all(|s| !s));
    }

    #[test]
    fn a_free_form_face_is_lit_nearly_as_it_bends() {
        let solid = crate::testing::spline_sphere(10.0);
        let mesh = tessellate(&solid);
        let exact = exact_vertex_normals(&solid, &mesh);
        let worst = (shading_normals(&solid, &mesh).iter().zip(&exact))
            .flat_map(|(l, e)| (0..3).map(|k| l[k].dot(e[k])))
            .fold(1.0, f64::min);
        assert!(worst > 8f64.to_radians().cos(), "off by {worst}");
    }

    /// Bare triangles: a tube is lit round, its rims stay sharp.
    #[test]
    fn triangles_that_lean_little_are_lit_as_one_surface() {
        let solid = make_cylinder(&Frame::WORLD, 10.0, 5.0).unwrap();
        let mesh = tessellate(&solid);
        let exact = exact_vertex_normals(&solid, &mesh);
        let bare: Vec<[DVec3; 3]> = mesh.tris.iter().map(|t| t.p).collect();
        for (lit, exact) in crease_normals(&bare).iter().zip(&exact) {
            for k in 0..3 {
                assert!(lit[k].dot(exact[k]) > 4f64.to_radians().cos());
            }
        }
    }
}
