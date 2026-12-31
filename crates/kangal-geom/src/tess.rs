// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tessellation: boundary representation to triangle mesh
//! (docs/design/kernel.md §6).
//!
//! Every edge is sampled once ([`crate::uv::sample_edge`]) and both faces of
//! the edge use exactly those points, so meshes of closed solids are
//! watertight. Faces are triangulated in three ways:
//!
//! - **Planes:** the loops projected into the plane, triangulated with holes.
//! - **Iso-parametric rectangles** (the face's single loop is the boundary of
//!   a `u`/`v` rectangle in the parameter plane, possibly with pole sides:
//!   every face of the primitives and prisms): a structured grid whose lines
//!   go through the boundary samples, so the grid nodes on the boundary *are*
//!   the edge samples.
//! - **Any other face on a curved surface** ([`crate::trim`]): the
//!   parameter-plane loops (outer and holes) are triangulated, made
//!   Delaunay-like and refined until every triangle is within the chord
//!   tolerance of the surface. Boundary edges are never flipped or split.

use crate::brep::{Face, Solid};
use crate::geom::{Exact, Mesh};
use crate::kept::Kept;
use crate::parallel::{map_if, worth_threads};
use crate::profile::{area, triangulate};
use crate::steps::Steps;
use crate::surface::Surface;
use crate::transform::Transform;
use crate::uv::{edge_samples, loop_points, loop_uv, segments_for, signed_area, UvError, UvPoint};
use crate::{tol, CIRCLE_SEGMENTS};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Mesh of the solid at [`CIRCLE_SEGMENTS`] segments per full turn.
pub fn tessellate(solid: &Solid) -> Mesh {
    tessellate_with(solid, CIRCLE_SEGMENTS)
}

/// Mesh of the solid with `segments` segments per full turn of a curve or of
/// a curved surface direction. Faces that cannot be mapped to their parameter
/// plane (an invalid solid) are left out.
pub fn tessellate_with(solid: &Solid, segments: usize) -> Mesh {
    let samples = edge_samples(solid, segments);
    let faces = face_triangles(solid, &samples, segments);
    collected(solid, &samples, faces)
}

/// [`tessellate`] for the preview of a command: the mesh keeps the solid,
/// so that the view can draw it as finely as it is looked at.
pub fn preview_mesh(solid: &Solid) -> Mesh {
    Mesh {
        exact: vec![Exact {
            solid: Arc::new(solid.clone()),
            at: Transform::identity(),
        }],
        ..tessellate(solid)
    }
}

/// The mesh of the triangles of every face and the samples of every edge.
pub(crate) fn collected(
    solid: &Solid,
    samples: &[Vec<DVec3>],
    faces: Vec<Result<Triangles, UvError>>,
) -> Mesh {
    let mut mesh = Mesh::default();
    let count: usize = faces.iter().flatten().map(|t| t.len()).sum();
    mesh.tris.reserve_exact(count);
    for (id, tris) in faces.into_iter().enumerate() {
        for &[a, b, c] in tris.as_deref().unwrap_or_default() {
            mesh.push_tri(a, b, c, id as u32);
        }
    }
    for (id, _) in solid.edges.iter().enumerate().filter(|(_, e)| !e.seam) {
        for w in samples[id].windows(2) {
            mesh.edges.push([w[0], w[1]]);
            mesh.edge_of.push(id as u32);
        }
    }
    mesh
}

/// The exact outward unit normal of the surface at each vertex of each
/// triangle of `mesh` (a mesh of `solid`'s [`tessellate`]): `normal(uv)` of
/// the face's surface at the vertex's parameters, turned for a reversed
/// face, never the normal of the flat triangle. One array per triangle, in
/// the order of `mesh.tris`; at the apex of a cone, which has a normal for
/// every way down, the one towards the middle of the triangle; the
/// triangle's own normal where the face is a
/// plane (it is the exact one), the triangle belongs to no face of `solid`,
/// or the surface has no normal there (a pole). The triangles are not
/// changed.
pub fn exact_vertex_normals(solid: &Solid, mesh: &Mesh) -> Vec<[DVec3; 3]> {
    use std::collections::HashMap;
    let mut known: HashMap<(u32, [u64; 3]), DVec3> = HashMap::new();
    mesh.tris
        .iter()
        .map(|t| {
            let Some(face) = solid.faces.get(t.face as usize) else {
                return [t.normal; 3];
            };
            if matches!(face.surface, Surface::Plane(_)) {
                return [t.normal; 3];
            }
            let middle = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
            t.p.map(|p| {
                if let Surface::Cone(_) = face.surface {
                    if face.surface.pole_at(p, tol::LINEAR).is_some() {
                        let n = face.surface.normal(face.surface.project(middle));
                        return if face.reversed { -n } else { n };
                    }
                }
                let key = (t.face, p.to_array().map(f64::to_bits));
                *known.entry(key).or_insert_with(|| {
                    let n = face.surface.normal(face.surface.project(p));
                    let n = if face.reversed { -n } else { n };
                    // Near a pole the normal can be undefined; the flat one
                    // is the honest fallback there. A normal pointing away
                    // from the triangle's side is a failed projection.
                    if n.is_finite() && n.length_squared() > 0.5 && n.dot(t.normal) > -0.5 {
                        n.normalize()
                    } else {
                        t.normal
                    }
                })
            })
        })
        .collect()
}

/// The triangles of one face, shared: a face seen before (by
/// [`face_key`]) costs a reference count, not a copy.
pub type Triangles = Arc<[[DVec3; 3]]>;

/// The triangles of every face (counter-clockwise seen from outside), from
/// the given edge samples.
pub fn face_triangles(
    solid: &Solid,
    samples: &[Vec<DVec3>],
    segments: usize,
) -> Vec<Result<Triangles, UvError>> {
    face_triangles_by(solid, samples, &|_| Steps::even(segments))
}

/// [`face_triangles`] with steps of its own for each face.
pub(crate) fn face_triangles_by(
    solid: &Solid,
    samples: &[Vec<DVec3>],
    steps: &(dyn Fn(usize) -> Steps + Sync),
) -> Vec<Result<Triangles, UvError>> {
    let known = |(f, face): (usize, &Face)| {
        let key = face_key(solid, face, samples, steps(f));
        KEPT.get(key).ok_or(key)
    };
    let mut found: Vec<_> = solid.faces.iter().enumerate().map(known).collect();
    let missing: Vec<usize> = (0..found.len()).filter(|&f| found[f].is_err()).collect();
    let made: Vec<Result<Triangles, UvError>> = map_if(
        missing.len() > 1 && worth_threads(solid),
        missing.len(),
        |k| {
            crate::interrupt::stop_here();
            let face = &solid.faces[missing[k]];
            match face.surface {
                Surface::Plane(_) => Ok(planar(face, samples).into()),
                _ => curved(solid, face, samples, steps(missing[k])).map(Into::into),
            }
        },
    );
    for (f, tris) in missing.into_iter().zip(made) {
        if let Err(key) = found[f] {
            // A mesh made for drawing is kept by the view: here it would
            // push out what the update needs again.
            if steps(f).sag.is_none() {
                let size = tris.as_ref().map_or(1, |t| t.len().max(1));
                KEPT.put(key, tris.clone(), size);
            }
        }
        found[f] = Ok(tris);
    }
    let empty = |_| Ok(Vec::new().into());
    found.into_iter().map(|t| t.unwrap_or_else(empty)).collect()
}

/// Feeds the definition of `surface` to `h`: the bits of an analytic
/// surface's few numbers, the digest a B-spline surface computed once, the
/// control data of an extrusion's or a sweep's curves. Never Debug text (a
/// free-form surface's carries its knots, points and cached seeds).
pub(crate) fn hash_surface(surface: &Surface, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    let bits = |h: &mut dyn std::hash::Hasher, xs: &[f64]| {
        for x in xs {
            h.write_u64(x.to_bits());
        }
    };
    let frame = |h: &mut dyn std::hash::Hasher, f: &crate::geom::Frame| {
        for v in [f.origin, f.x, f.y, f.z] {
            bits(h, &v.to_array());
        }
    };
    std::mem::discriminant(surface).hash(h);
    match surface {
        Surface::Plane(p) => {
            for v in [p.origin, p.x, p.y] {
                bits(h, &v.to_array());
            }
        }
        Surface::Cylinder(c) => {
            frame(h, &c.frame);
            bits(h, &[c.radius]);
        }
        Surface::Cone(c) => {
            frame(h, &c.frame);
            bits(h, &[c.radius, c.half_angle]);
        }
        Surface::Sphere(s) => {
            frame(h, &s.frame);
            bits(h, &[s.radius]);
        }
        Surface::Torus(t) => {
            frame(h, &t.frame);
            bits(h, &[t.major, t.minor]);
        }
        Surface::Extrusion(x) => {
            frame(h, &x.frame);
            let c = &x.curve;
            (c.degree(), c.is_periodic(), c.points().len()).hash(h);
            bits(h, c.knots());
            for p in c.points() {
                bits(h, &p.to_array());
            }
            bits(h, c.weights().unwrap_or(&[]));
        }
        Surface::Sweep(x) => x.hash_definition(h),
        Surface::Bspline(b) => b.digest().hash(h),
    }
}

/// A 128-bit digest of everything [`face_triangles`] reads for one face: the
/// surface, the side, the loops' sample points and the segment count (and,
/// for a sphere, whose rings are chained by vertices and seams, the loops'
/// edges and vertices). Two faces with the same digest triangulate the same,
/// and their loops are the same in the parameter plane.
pub(crate) fn face_key(
    solid: &Solid,
    face: &Face,
    samples: &[Vec<DVec3>],
    steps: impl Into<Steps>,
) -> u128 {
    use std::hash::{Hash, Hasher};
    let steps = steps.into();
    let feed = |h: &mut std::collections::hash_map::DefaultHasher| {
        hash_surface(&face.surface, h);
        (face.reversed, steps.digest()).hash(h);
        for lp in &face.loops {
            lp.len().hash(h);
            for p in loop_points(lp, samples) {
                p.to_array().map(f64::to_bits).hash(h);
            }
            if matches!(face.surface, Surface::Sphere(_)) {
                for ce in lp {
                    let e = &solid.edges[ce.edge];
                    (ce.edge, ce.reversed, e.seam, e.start, e.end).hash(h);
                }
            }
        }
    };
    let mut a = std::collections::hash_map::DefaultHasher::new();
    let mut b = std::collections::hash_map::DefaultHasher::new();
    0xa5u8.hash(&mut b);
    feed(&mut a);
    feed(&mut b);
    (u128::from(a.finish()) << 64) | u128::from(b.finish())
}

/// Triangles of faces seen recently, by [`face_key`]: about 72 MB of them.
/// A solid is triangulated again and again while it is built (the checks of
/// every operation's input and result, the boolean inputs, the assembly),
/// mostly with faces that did not change: the free-form faces of a part cost
/// tens of milliseconds each.
static KEPT: Kept<Result<Triangles, UvError>> = Kept::new(1 << 19);

/// A planar face: loops projected into its plane, outer loop counter-clockwise
/// and holes clockwise seen against the outward normal.
fn planar(face: &Face, samples: &[Vec<DVec3>]) -> Vec<[DVec3; 3]> {
    let plane = face.plane().expect("a planar face");
    let mut rings: Vec<(Vec<DVec2>, Vec<DVec3>)> = face
        .loops
        .iter()
        .map(|l| {
            let pts = loop_points(l, samples);
            (pts.iter().map(|&p| plane.project(p)).collect(), pts)
        })
        .collect();
    for (i, (ring, pts)) in rings.iter_mut().enumerate() {
        if (area(ring) > 0.0) != (i == 0) {
            ring.reverse();
            pts.reverse();
        }
    }
    let Some(((outer, _), holes)) = rings.split_first() else {
        return Vec::new();
    };
    let holes: Vec<Vec<DVec2>> = holes.iter().map(|(r, _)| r.clone()).collect();
    let (_, tris) = triangulate(outer, &holes);
    let p3: Vec<DVec3> = rings.iter().flat_map(|(_, p)| p.iter().copied()).collect();
    tris.into_iter().map(|t| t.map(|i| p3[i])).collect()
}

fn curved(
    solid: &Solid,
    face: &Face,
    samples: &[Vec<DVec3>],
    steps: Steps,
) -> Result<Vec<[DVec3; 3]>, UvError> {
    let mut loops = face
        .loops
        .iter()
        .map(|l| loop_uv(face, l, samples))
        .collect::<Result<Vec<_>, _>>()?;
    crate::uv::align_holes(&face.surface, &mut loops);
    if loops.is_empty() {
        return Ok(Vec::new());
    }
    // A free-form face may bulge between its edges: its interior is refined
    // by the chord tolerance instead of a grid from the edge samples.
    if loops.len() == 1 && !matches!(face.surface, Surface::Bspline(_)) {
        if let Some(tris) = grid(face, &loops[0], steps) {
            return Ok(tris);
        }
    }
    if let Surface::Sphere(sphere) = &face.surface {
        if let Some(rings) = seamless_rings(solid, face, samples) {
            if let Some(tris) = crate::trim::triangulate_sphere_face(face, sphere, &rings, steps) {
                return Ok(tris);
            }
        }
    }
    Ok(crate::trim::triangulate_face(face, &loops, steps))
}

/// The boundary of a face without its seams, as closed rings of edge samples
/// in loop direction (closing point not repeated). Seams are not boundaries:
/// dropping them leaves the face's boundary curves on the surface, which the
/// pieces of the loops form when chained by their vertices. `None` when the
/// pieces do not chain up.
pub(crate) fn seamless_rings(
    solid: &Solid,
    face: &Face,
    samples: &[Vec<DVec3>],
) -> Option<Vec<Vec<DVec3>>> {
    // (loop, position, co-edge) of every non-seam co-edge.
    let pieces: Vec<(usize, usize, crate::brep::CoEdge)> = face
        .loops
        .iter()
        .enumerate()
        .flat_map(|(l, lp)| lp.iter().enumerate().map(move |(k, ce)| (l, k, *ce)))
        .filter(|(_, _, ce)| !solid.edges[ce.edge].seam)
        .collect();
    let mut used = vec![false; pieces.len()];
    let mut rings = Vec::new();
    for first in 0..pieces.len() {
        if used[first] {
            continue;
        }
        let start = solid.coedge_start(pieces[first].2);
        let mut ring = Vec::new();
        let mut cur = first;
        loop {
            used[cur] = true;
            let ce = pieces[cur].2;
            let s = &samples[ce.edge];
            if ce.reversed {
                ring.extend(s.iter().rev().take(s.len() - 1));
            } else {
                ring.extend(&s[..s.len() - 1]);
            }
            let end = solid.coedge_end(ce);
            // Prefer the next piece of the same loop (a loop touching itself
            // at a vertex stays one ring), then any piece starting here.
            let next_in_loop = (cur + 1 < pieces.len()
                && pieces[cur + 1].0 == pieces[cur].0
                && !used[cur + 1]
                && solid.coedge_start(pieces[cur + 1].2) == end)
                .then_some(cur + 1);
            let next = next_in_loop.or_else(|| {
                (end != start)
                    .then(|| {
                        (0..pieces.len())
                            .find(|&j| !used[j] && solid.coedge_start(pieces[j].2) == end)
                    })
                    .flatten()
            });
            match next {
                Some(j) => cur = j,
                None if end == start => break,
                None => return None,
            }
        }
        rings.push(ring);
    }
    Some(rings)
}

fn degenerate(t: &[DVec3; 3]) -> bool {
    t[0] == t[1] || t[1] == t[2] || t[2] == t[0]
}

/// Which parameters of the surface are angles.
fn angular(surface: &Surface) -> (bool, bool) {
    match surface {
        Surface::Plane(_) => (false, false),
        Surface::Cylinder(_) | Surface::Cone(_) => (true, false),
        Surface::Sphere(_) | Surface::Torus(_) => (true, true),
        // The curve direction follows the spline's own samples (the edge
        // samples of its caps), the height is straight.
        Surface::Extrusion(_) => (false, false),
        // Along the chain like an extrusion's curve; across, the section
        // arc is short (at most a quarter turn for a fillet).
        Surface::Sweep(_) => (false, false),
        // Never gridded (see `curved`): the refinement follows curvature.
        Surface::Bspline(_) => (false, false),
    }
}

/// Grid lines over `[lo, hi]`: one cell for a straight direction, otherwise
/// cells of at most one segment angle.
fn uniform(lo: f64, hi: f64, angle: bool, segments: usize) -> Vec<f64> {
    let n = if angle {
        segments_for(hi - lo, segments)
    } else {
        1
    };
    (0..=n)
        .map(|k| {
            if k == n {
                hi
            } else {
                lo + (hi - lo) * k as f64 / n as f64
            }
        })
        .collect()
}

/// The structured grid of a face whose loop is the boundary of a parameter
/// rectangle. `None` when the loop is not such a boundary, or when opposite
/// sides are not sampled alike (the grid would not be conforming).
fn grid(face: &Face, lp: &[UvPoint], steps: Steps) -> Option<Vec<[DVec3; 3]>> {
    let n = lp.len();
    if n < 3 {
        return None;
    }
    let (mut lo, mut hi) = (lp[0].uv, lp[0].uv);
    for q in lp {
        lo = lo.min(q.uv);
        hi = hi.max(q.uv);
    }
    let size = hi - lo;
    if size.x <= tol::PARAM || size.y <= tol::PARAM {
        return None;
    }
    let eps = (lo.abs().max(hi.abs()) + DVec2::ONE) * 1e-9;
    let sides = |q: DVec2| {
        [
            (q.y - lo.y).abs() <= eps.y,
            (q.y - hi.y).abs() <= eps.y,
            (q.x - lo.x).abs() <= eps.x,
            (q.x - hi.x).abs() <= eps.x,
        ]
    };
    for i in 0..n {
        let (a, b) = (sides(lp[i].uv), sides(lp[(i + 1) % n].uv));
        if !(0..4).any(|s| a[s] && b[s]) {
            return None;
        }
    }
    let rect = size.x * size.y;
    if (signed_area(lp).abs() - rect).abs() > 1e-9 * rect {
        return None;
    }
    // The points of each side, sorted along it.
    let side = |s: usize| {
        let mut pts: Vec<(f64, DVec3)> = lp
            .iter()
            .filter(|q| sides(q.uv)[s])
            .map(|q| (if s < 2 { q.uv.x } else { q.uv.y }, q.p))
            .collect();
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let e = if s < 2 { eps.x } else { eps.y };
        pts.dedup_by(|b, a| (b.0 - a.0).abs() <= e);
        pts
    };
    let [bottom, top, left, right] = [side(0), side(1), side(2), side(3)];
    let flat = |pts: &[(f64, DVec3)]| pts.iter().all(|q| q.1 == pts[0].1);
    let (ang_u, ang_v) = angular(&face.surface);
    // Grid lines along one direction from two opposite sides.
    let lines = |a: &[(f64, DVec3)],
                 b: &[(f64, DVec3)],
                 lo: f64,
                 hi: f64,
                 ang: bool,
                 e: f64,
                 segments: usize| {
        let keys = |p: &[(f64, DVec3)]| p.iter().map(|q| q.0).collect::<Vec<_>>();
        let ks = match (flat(a), flat(b)) {
            (false, false) => {
                let (ka, kb) = (keys(a), keys(b));
                if ka.len() != kb.len() || ka.iter().zip(&kb).any(|(x, y)| (x - y).abs() > e) {
                    return None;
                }
                ka
            }
            (false, true) => keys(a),
            (true, false) => keys(b),
            (true, true) => uniform(lo, hi, ang, segments),
        };
        // Lines along a curved direction must be no farther apart than the
        // segment angle, or the cells would be too coarse.
        let step = TAU / segments as f64 * (1.0 + 1e-6);
        if ang && ks.windows(2).any(|w| w[1] - w[0] > step) {
            return None;
        }
        Some(ks)
    };
    let us = lines(&bottom, &top, lo.x, hi.x, ang_u, eps.x, steps.u)?;
    let vs = lines(&left, &right, lo.y, hi.y, ang_v, eps.y, steps.v)?;
    let (nu, nv) = (us.len(), vs.len());
    let node = |i: usize, j: usize| -> DVec3 {
        let pick = |pts: &[(f64, DVec3)], k: usize| {
            if flat(pts) {
                pts[0].1
            } else {
                pts[k].1
            }
        };
        if j == 0 {
            pick(&bottom, i)
        } else if j == nv - 1 {
            pick(&top, i)
        } else if i == 0 {
            pick(&left, j)
        } else if i == nu - 1 {
            pick(&right, j)
        } else {
            face.surface.eval(DVec2::new(us[i], vs[j]))
        }
    };
    let mut tris = Vec::with_capacity(2 * (nu - 1) * (nv - 1));
    for i in 0..nu - 1 {
        for j in 0..nv - 1 {
            let (p00, p10, p11, p01) = (
                node(i, j),
                node(i + 1, j),
                node(i + 1, j + 1),
                node(i, j + 1),
            );
            let pair = if face.reversed {
                [[p00, p11, p10], [p00, p01, p11]]
            } else {
                [[p00, p10, p11], [p00, p11, p01]]
            };
            tris.extend(pair.into_iter().filter(|t| !degenerate(t)));
        }
    }
    Some(tris)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) use crate::testing::assert_watertight;
    pub(crate) use crate::testing::{cut_cylinder, sphere_cut, spline_sphere};

    use crate::check::check_solid;
    use crate::geom::Frame;
    use crate::primitive::tests::bound;
    use std::f64::consts::PI;

    #[test]
    fn exact_vertex_normals_are_the_surface_normals_not_the_triangle_normals() {
        let (solid, _, _) = cut_cylinder(10.0, 20.0, 0.1);
        let mesh = tessellate(&solid);
        let normals = exact_vertex_normals(&solid, &mesh);
        assert_eq!(normals.len(), mesh.tris.len());
        let mut curved = 0;
        for (t, n3) in mesh.tris.iter().zip(&normals) {
            let face = &solid.faces[t.face as usize];
            for (p, n) in t.p.iter().zip(n3) {
                assert!((n.length() - 1.0).abs() < 1e-9);
                if let Surface::Cylinder(c) = &face.surface {
                    // Radial and outward, exactly (the flat triangle's
                    // normal is off by half the angle between vertices).
                    let l = c.frame.to_local(*p);
                    let radial = DVec3::new(l.x, l.y, 0.0).normalize();
                    let want = c.frame.x * radial.x + c.frame.y * radial.y;
                    let want = if face.reversed { -want } else { want };
                    assert!((*n - want).length() < 1e-9, "{n:?} {want:?}");
                    curved += 1;
                }
            }
        }
        assert!(curved > 0);
    }

    /// Every triangle at the apex has the normal of its own side of the cone.
    #[test]
    fn normals_at_the_apex_of_a_cone_look_the_way_of_their_triangles() {
        let solid = crate::primitive::make_cone(&Frame::WORLD, 2.0, 0.0, 4.0).unwrap();
        let mesh = tessellate(&solid);
        let normals = exact_vertex_normals(&solid, &mesh);
        let apex = DVec3::Z * 4.0;
        let mut met = 0;
        for (t, n3) in mesh.tris.iter().zip(&normals) {
            for (p, n) in t.p.iter().zip(n3) {
                assert!(n.dot(t.normal) > 0.9, "{p}: {n} against {}", t.normal);
                met += usize::from(p.distance(apex) < 1e-9);
            }
        }
        assert!(met > 8, "{met} triangles at the apex");
    }

    #[test]
    fn trimmed_curved_faces_are_watertight_with_the_right_volume() {
        // (name, (solid, volume, area), radius of curvature)
        let bodies = [
            ("cut cylinder", cut_cylinder(2.0, 5.0, 0.8), 2.0),
            ("steep cut cylinder", cut_cylinder(1.0, 3.0, 2.5), 1.0),
            ("sphere cap", sphere_cut(4.0, 1.0, 0.3, true), 4.0),
            ("sphere without cap", sphere_cut(4.0, 1.0, 0.3, false), 4.0),
            ("thin sphere cap", sphere_cut(4.0, 3.5, 0.2, true), 4.0),
            (
                "sphere cut below the centre",
                sphere_cut(4.0, -2.0, 0.4, true),
                4.0,
            ),
        ];
        for (name, (s, volume, area), radius) in bodies {
            assert_eq!(check_solid(&s), Ok(()), "{name}");
            for n in [64, 256] {
                let samples = edge_samples(&s, n);
                // The curved face goes through the general triangulation.
                let curved = s
                    .faces
                    .iter()
                    .find(|f| !matches!(f.surface, Surface::Plane(_)))
                    .unwrap();
                let lp = loop_uv(curved, &curved.loops[0], &samples).unwrap();
                assert!(grid(curved, &lp, Steps::even(n)).is_none(), "{name}");
                let mesh = tessellate_with(&s, n);
                assert_watertight(&mesh);
                // The trimmed-face path refines to twice the sagitta of one
                // segment: the volume between mesh and surface is at most the
                // area times that deviation.
                let deviation = 2.0 * radius * (1.0 - (PI / n as f64).cos());
                let ev = (mesh.volume() - volume).abs();
                assert!(ev <= area * deviation, "{name} n={n}: volume error {ev}");
                let ea = (mesh.area() - area).abs() / area;
                assert!(ea <= 2.0 * bound(2.0, n), "{name} n={n}: area error {ea}");
                // Not much larger than the structured grid would be.
                assert!(
                    mesh.tris.len() < 40 * n * n,
                    "{name}: {} triangles",
                    mesh.tris.len()
                );
                // No triangle faces into the material, and the triangles
                // follow the surface normal except boundary slivers (three
                // consecutive boundary samples, a sagitta thin).
                let mut tilted = 0.0;
                for t in &mesh.tris {
                    let f = &s.faces[t.face as usize];
                    let c = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
                    let outward = f.normal(f.surface.project(c));
                    let a = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length() / 2.0;
                    assert!(t.normal.dot(outward) > -1e-6, "{name}: a triangle faces in");
                    if t.normal.dot(outward) < 0.9 {
                        tilted += a;
                    }
                }
                assert!(
                    tilted < 1e-3 * mesh.area(),
                    "{name} n={n}: tilted area {tilted}"
                );
            }
        }
    }

    /// A sphere from an IGES file: the curvature sampled next to its collapsed
    /// rows spikes, which must not drive the chord tolerance to its floor nor
    /// the tilt rule to split at the poles pass after pass. It tessellates to a
    /// count of the native sphere's order, as closely: every triangle within
    /// the native sphere's display tolerance of the surface, watertight, the
    /// volume right.
    #[test]
    fn an_iges_spline_sphere_tessellates_like_the_native_one() {
        let r = 7.0;
        let s = spline_sphere(r);
        assert_eq!(check_solid(&s), Ok(()));
        let Surface::Bspline(b) = &s.faces[0].surface else {
            unreachable!()
        };
        // The surface is the sphere (to rounding).
        for k in 0..=20 {
            for j in 0..=20 {
                let uv = DVec2::new(4.0 * k as f64 / 20.0, 2.0 * j as f64 / 20.0);
                assert!((b.eval(uv).length() - r).abs() < 1e-9);
            }
        }
        // Its display radius is the sphere's halved, as `min_radius` away
        // from the poles.
        assert!(
            b.display_radius() > 0.4 * r && b.display_radius() <= r,
            "{}",
            b.display_radius()
        );
        let native = tessellate(&crate::primitive::make_sphere(&Frame::WORLD, r).unwrap());
        let mesh = tessellate(&s);
        assert_watertight(&mesh);
        assert!(
            mesh.tris.len() < 20_000,
            "{} triangles (native {})",
            mesh.tris.len(),
            native.tris.len()
        );
        let display = 2.0 * r * (1.0 - (PI / CIRCLE_SEGMENTS as f64).cos());
        for t in &mesh.tris {
            for q in [(t.p[0] + t.p[1] + t.p[2]) / 3.0, (t.p[0] + t.p[1]) / 2.0] {
                assert!(r - q.length() <= display + 1e-9, "{}", r - q.length());
            }
        }
        let exact = 4.0 / 3.0 * PI * r.powi(3);
        assert!((mesh.volume() - exact).abs() <= 4.0 * PI * r * r * display);
    }

    /// The cache key of a B-spline surface is its digest, computed once:
    /// equal definitions share it, a changed weight does not. Two solids
    /// with equal spline faces tessellate to the same triangles.
    #[test]
    fn spline_faces_are_keyed_by_their_definition() {
        let (a, b) = (spline_sphere(5.0), spline_sphere(5.0));
        let digest = |s: &Solid| match &s.faces[0].surface {
            Surface::Bspline(b) => b.digest(),
            _ => unreachable!(),
        };
        assert_eq!(digest(&a), digest(&b));
        assert_ne!(digest(&a), digest(&spline_sphere(5.000001)));
        let samples = edge_samples(&a, CIRCLE_SEGMENTS);
        let (ta, tb) = (
            face_triangles(&a, &samples, CIRCLE_SEGMENTS),
            face_triangles(&b, &samples, CIRCLE_SEGMENTS),
        );
        assert_eq!(ta[0].as_deref().unwrap(), tb[0].as_deref().unwrap());
    }
}
