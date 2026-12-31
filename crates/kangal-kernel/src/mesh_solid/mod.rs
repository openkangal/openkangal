// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mesh to solid: a closed triangle mesh whose triangles carry the region
//! (source face) they come from becomes a B-rep solid. Where a region has
//! an exact surface and its triangles lie on it within the tolerance, the
//! result has one face on that surface per connected piece; everything else
//! is faceted: planar faces from the mesh, reduced towards a face budget by
//! quadric-error edge collapses and merged where coplanar. Design:
//! `docs/design/implicit-core.md` §14 (Convert to Solid).
//!
//! Steps: label triangles on their region's surface and grow the labels
//! over neighbours that also lie on it; split into connected pieces; cut a
//! piece that wraps around a surface of revolution open along a half plane
//! through its axis (its seam), facet pieces reaching a pole; snap the
//! pieces' vertices onto their surfaces (two surfaces: onto the
//! intersection; three: the corner); collapse faceted triangles; build
//! faces, edges on the intersections of neighbouring surfaces, loops and
//! shells; check. A piece whose border cannot be built loses the triangles
//! along it to the facets (then the whole piece), and the build runs again:
//! the result always passes [`check_solid`] or is an error.
//!
//! Hook for free-form faces (not built): a region of faceted triangles could
//! be quad-remeshed and fitted with NURBS patches before the build; it
//! would enter as one more exact piece per patch.

mod build;
mod decimate;
mod snap;
mod work;

#[cfg(test)]
mod tests;

use crate::brep::Solid;
use crate::bvh::Bvh;
use crate::check::{check_solid, Defect};
use crate::surface::Surface;
use crate::tol;
use crate::triangle::closest_on_triangle;
use build::Group;
use glam::DVec3;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use work::{Work, FREE};

/// No region: the triangle is faceted.
pub const NO_REGION: u32 = u32::MAX;

/// The input: a closed, consistently oriented (outward) triangle mesh, the
/// region of every triangle and the exact surface of every region (`None`:
/// faceted).
#[derive(Clone, Copy, Debug)]
pub struct RegionMesh<'a> {
    pub positions: &'a [DVec3],
    pub triangles: &'a [[u32; 3]],
    /// Per triangle: an index into `surfaces`, or [`NO_REGION`].
    pub regions: &'a [u32],
    pub surfaces: &'a [Option<Surface>],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshSolidSpec {
    /// Largest distance of a mesh triangle from the exact surface it is
    /// replaced by, and of the faceted faces from the mesh.
    pub tolerance: f64,
    /// Faces the result should have at most. Faceted triangles are reduced
    /// until the count fits or a further reduction would exceed the
    /// tolerance.
    pub face_budget: usize,
}

/// What a face of the result was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceSource {
    /// A piece of `region`'s exact surface; `piece` is the least input
    /// triangle in it (stable while the mesh is).
    Exact { region: u32, piece: u32 },
    /// A planar facet; the least input triangle in it.
    Facet(u32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshSolidReport {
    pub exact_faces: usize,
    pub planar_faces: usize,
    /// Largest distance of an input vertex from the result (estimated from
    /// the faceted faces and the snap moves).
    pub deviation: f64,
    /// Whether the face count is within the budget.
    pub budget_held: bool,
    /// Regions with a surface whose triangles all ended faceted.
    pub faceted_regions: Vec<u32>,
    /// Builds run (each retry facets more of a failing piece).
    pub attempts: usize,
}

#[derive(Clone, Debug)]
pub struct MeshSolid {
    pub solid: Solid,
    /// Per face of `solid`.
    pub sources: Vec<FaceSource>,
    pub report: MeshSolidReport,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MeshSolidError {
    BadValue(&'static str),
    Empty,
    /// The mesh has `edges` edges not shared by exactly two triangles in
    /// opposite directions.
    NotClosed {
        edges: usize,
    },
    /// Even the fully faceted result is not a valid solid.
    InvalidResult(Vec<Defect>),
    /// No solid could be built, not even from facets alone.
    NotBuilt,
}

impl fmt::Display for MeshSolidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshSolidError::BadValue(what) => write!(f, "invalid value: {what}"),
            MeshSolidError::Empty => write!(f, "the mesh has no triangles"),
            MeshSolidError::NotClosed { edges } => {
                write!(
                    f,
                    "the mesh is not closed: {edges} open or non-manifold edges"
                )
            }
            MeshSolidError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
            MeshSolidError::NotBuilt => write!(f, "no solid can be built from the mesh"),
        }
    }
}

impl std::error::Error for MeshSolidError {}

/// Builds runs before the result is faceted whole.
const ATTEMPTS: usize = 8;

/// The solid of `mesh`; see the module documentation.
pub fn mesh_solid(
    mesh: &RegionMesh<'_>,
    spec: &MeshSolidSpec,
) -> Result<MeshSolid, MeshSolidError> {
    if !(spec.tolerance.is_finite() && spec.tolerance > tol::LINEAR) {
        return Err(MeshSolidError::BadValue("tolerance"));
    }
    if spec.face_budget == 0 {
        return Err(MeshSolidError::BadValue("face budget"));
    }
    if mesh.regions.len() != mesh.triangles.len() {
        return Err(MeshSolidError::BadValue("one region per triangle"));
    }
    if mesh.triangles.is_empty() {
        return Err(MeshSolidError::Empty);
    }
    if !mesh.positions.iter().all(|p| p.is_finite()) {
        return Err(MeshSolidError::BadValue("positions"));
    }
    let n = mesh.positions.len() as u32;
    if mesh
        .triangles
        .iter()
        .any(|t| t.iter().any(|&v| v >= n) || t[0] == t[1] || t[1] == t[2] || t[2] == t[0])
    {
        return Err(MeshSolidError::BadValue("triangles"));
    }
    let (pos, tris) = split_pinches(mesh.positions, mesh.triangles)?;
    // `index[t]`: the input triangle of triangle `t` once noise is gone.
    let index = without_noise(&pos, &tris, spec.tolerance);
    let tris: Vec<[u32; 3]> = index.iter().map(|&t| tris[t as usize]).collect();
    if index.is_empty() {
        return Err(MeshSolidError::Empty);
    }
    let regions: Vec<u32> = index
        .iter()
        .map(|&t| mesh.regions[t as usize])
        .map(|r| {
            if (r as usize) < mesh.surfaces.len() {
                r
            } else {
                NO_REGION
            }
        })
        .collect();
    let tol = spec.tolerance;
    let mut free = vec![false; tris.len()];
    let mut strikes: HashMap<u32, usize> = HashMap::new();
    for attempt in 1..=ATTEMPTS {
        if attempt == ATTEMPTS {
            free.iter_mut().for_each(|f| *f = true);
        }
        let mut w = Work::new(&pos, &tris, &regions, mesh.surfaces, &free, tol);
        w.grow(&free);
        w.find_pieces();
        if w.open_wrapped() {
            w.find_pieces();
        }
        let members = w.members();
        let failed = snap::snap(&mut w, tol);
        if !failed.is_empty() {
            for p in failed {
                for &t in &members[p as usize] {
                    free[w.origin[t] as usize] = true;
                }
            }
            continue;
        }
        let snap_moves = w
            .pos
            .iter()
            .zip(&pos)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        let pieces = w.pieces.len();
        let target = spec.face_budget.saturating_sub(pieces).max(1);
        decimate::decimate(&mut w, &pos, target, 0.5 * tol, tol);
        let built = match build::build(&w) {
            Ok(b) => b,
            // A mesh whose triangles do not close round a vertex names no
            // piece to blame: everything is faceted at once.
            Err(unbuilt) if unbuilt.along.is_empty() && unbuilt.pieces.is_empty() => {
                if free.iter().all(|f| *f) {
                    break;
                }
                free.iter_mut().for_each(|f| *f = true);
                continue;
            }
            Err(unbuilt) => {
                // Peel the triangles along the failed borders; a piece
                // failing again is faceted whole.
                for &p in &unbuilt.pieces {
                    let s = strikes.entry(w.pieces[p as usize].first).or_default();
                    *s += 1;
                    if *s >= 3 {
                        for &t in &members[p as usize] {
                            free[w.origin[t] as usize] = true;
                        }
                    }
                }
                for &o in &unbuilt.along {
                    free[o as usize] = true;
                }
                continue;
            }
        };
        if let Err(defects) = check_solid(&built.solid) {
            let bad = defect_pieces(&built, &defects);
            if bad.is_empty() || attempt == ATTEMPTS {
                if attempt == ATTEMPTS {
                    return Err(MeshSolidError::InvalidResult(defects));
                }
                free.iter_mut().for_each(|f| *f = true);
            }
            for p in bad {
                for &t in &members[p as usize] {
                    free[w.origin[t] as usize] = true;
                }
            }
            continue;
        }
        let mut done = finish(&w, built, mesh, &pos, spec, snap_moves, attempt);
        for s in &mut done.sources {
            match s {
                FaceSource::Exact { piece, .. } => *piece = index[*piece as usize],
                FaceSource::Facet(t) => *t = index[*t as usize],
            }
        }
        return Ok(done);
    }
    Err(MeshSolidError::NotBuilt)
}

/// The pieces among the faces, loops and edges named by `defects`; a
/// facet named stands for the pieces next to it.
fn defect_pieces(built: &build::Built, defects: &[Defect]) -> BTreeSet<u32> {
    let s = &built.solid;
    let faces_of = |e: usize| {
        s.faces
            .iter()
            .enumerate()
            .filter(move |(_, face)| face.loops.iter().flatten().any(|c| c.edge == e))
            .map(|(f, _)| f)
    };
    let mut faces: BTreeSet<usize> = BTreeSet::new();
    for d in defects {
        let text = format!("{d:?}");
        faces.extend(numbers_after(&text, "face: "));
        faces.extend(numbers_after(&text, "Face("));
        for e in numbers_after(&text, "edge: ")
            .into_iter()
            .chain(numbers_after(&text, "Edge("))
        {
            faces.extend(faces_of(e));
        }
    }
    let piece = |f: usize| match built.groups.get(f) {
        Some(Group::Piece(p)) => Some(*p),
        _ => None,
    };
    let mut out = BTreeSet::new();
    for &f in &faces {
        match piece(f) {
            Some(p) => {
                out.insert(p);
            }
            None => {
                let Some(face) = s.faces.get(f) else { continue };
                for c in face.loops.iter().flatten() {
                    out.extend(faces_of(c.edge).filter_map(piece));
                }
            }
        }
    }
    out
}

/// The numbers after every `label` in a defect's debug text.
fn numbers_after(text: &str, label: &str) -> Vec<usize> {
    text.match_indices(label)
        .filter_map(|(i, _)| {
            let digits: String = text[i + label.len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            digits.parse().ok()
        })
        .collect()
}

fn finish(
    w: &Work<'_>,
    built: build::Built,
    mesh: &RegionMesh<'_>,
    pos: &[DVec3],
    spec: &MeshSolidSpec,
    snap_moves: f64,
    attempts: usize,
) -> MeshSolid {
    let sources: Vec<FaceSource> = built
        .groups
        .iter()
        .map(|g| match *g {
            Group::Piece(p) => FaceSource::Exact {
                region: w.pieces[p as usize].region,
                piece: w.pieces[p as usize].first,
            },
            Group::Facet(t) => FaceSource::Facet(t),
        })
        .collect();
    let exact_faces = w.pieces.len();
    let planar_faces = sources.len() - exact_faces;
    let kept: BTreeSet<u32> = w.pieces.iter().map(|p| p.region).collect();
    let faceted_regions = (0..mesh.surfaces.len() as u32)
        .filter(|&r| mesh.surfaces[r as usize].is_some() && !kept.contains(&r))
        .filter(|&r| mesh.regions.contains(&r))
        .collect();
    let deviation = snap_moves.max(facet_deviation(w, pos, spec.tolerance));
    MeshSolid {
        solid: built.solid,
        report: MeshSolidReport {
            exact_faces,
            planar_faces,
            deviation,
            budget_held: sources.len() <= spec.face_budget,
            faceted_regions,
            attempts,
        },
        sources,
    }
}

/// Largest distance of an input vertex that no exact piece holds any more
/// from the result. A vertex still on a piece lies on its exact face (its
/// snap move counts). Any other vertex, also one a collapse slid along a
/// piece's border, is measured at its input position against every face
/// of the result: a faceted triangle as it is, a piece's triangle by its
/// nearest point pulled onto the piece's surface (the exact face there,
/// not the chord), so a vertex next to an exact face is not measured
/// against a farther facet.
fn facet_deviation(w: &Work<'_>, pos: &[DVec3], tol: f64) -> f64 {
    let live: Vec<usize> = (0..w.tris.len()).filter(|&t| w.alive[t]).collect();
    if !live.iter().any(|&t| w.piece[t] == FREE) {
        return 0.0;
    }
    let corners: Vec<[DVec3; 3]> = live
        .iter()
        .map(|&t| w.tris[t].map(|i| w.pos[i as usize]))
        .collect();
    let boxes: Vec<(DVec3, DVec3)> = corners
        .iter()
        .map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2])))
        .collect();
    let bvh = Bvh::new(&boxes);
    // Input vertices that a piece triangle of the result still holds.
    let mut on_piece = vec![false; pos.len()];
    for &t in &live {
        if w.piece[t] != FREE {
            for &v in &w.tris[t] {
                if (v as usize) < on_piece.len() {
                    on_piece[v as usize] = true;
                }
            }
        }
    }
    let distance = |p: DVec3, i: usize| {
        let q = closest_on_triangle(p, corners[i]);
        let t = live[i];
        if w.piece[t] == FREE {
            p.distance(q)
        } else {
            p.distance(w.surface(w.label[t]).closest(q).1)
        }
    };
    let mut worst: f64 = 0.0;
    for (v, &p) in pos.iter().enumerate() {
        if on_piece[v] {
            continue;
        }
        let mut r = tol;
        let d = loop {
            let lo = p - DVec3::splat(r);
            let hi = p + DVec3::splat(r);
            let best = bvh
                .overlapping(lo, hi)
                .into_iter()
                .map(|i| distance(p, i))
                .fold(f64::INFINITY, f64::min);
            if best <= r || r > 1e3 * tol {
                break best;
            }
            r *= 4.0;
        };
        if d.is_finite() {
            worst = worst.max(d);
        }
    }
    worst
}

/// Distance from `p` to triangle `[a, b, c]`.
fn point_triangle(p: DVec3, tri: [DVec3; 3]) -> f64 {
    p.distance(closest_on_triangle(p, tri))
}

/// The triangles left once closed pieces of the mesh that hold no
/// material are dropped, in order: sheets of no thickness (volume below
/// `tol³ / 1000`, two sides of one surface) and inverted pieces (negative
/// volume) that lie in no positive piece, so they are not a void of
/// anything. A mesher leaves such pieces at sharp concave corners.
fn without_noise(pos: &[DVec3], tris: &[[u32; 3]], tol: f64) -> Vec<u32> {
    let mut parent: Vec<u32> = (0..tris.len() as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    let mut by_edge: HashMap<(u32, u32), u32> = HashMap::with_capacity(tris.len() * 2);
    for (t, tri) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            if let Some(&o) = by_edge.get(&(b, a)) {
                let (x, y) = (find(&mut parent, t as u32), find(&mut parent, o));
                parent[x as usize] = y;
            } else {
                by_edge.insert((a, b), t as u32);
            }
        }
    }
    let mut volume: HashMap<u32, f64> = HashMap::new();
    let mut members: HashMap<u32, Vec<u32>> = HashMap::new();
    for (t, tri) in tris.iter().enumerate() {
        let r = find(&mut parent, t as u32);
        let [a, b, c] = tri.map(|i| pos[i as usize]);
        *volume.entry(r).or_default() += a.dot(b.cross(c)) / 6.0;
        members.entry(r).or_default().push(t as u32);
    }
    let thin = tol * tol * tol * 1e-3;
    let solids: Vec<Vec<[DVec3; 3]>> = members
        .iter()
        .filter(|(r, _)| volume[r] > thin)
        .map(|(_, m)| {
            m.iter()
                .map(|&t| tris[t as usize].map(|i| pos[i as usize]))
                .collect()
        })
        .collect();
    let mut keep = vec![false; tris.len()];
    for (r, m) in &members {
        let v = volume[r];
        let held = if v > thin {
            true
        } else if v < -thin {
            let probe = pos[tris[m[0] as usize][0] as usize];
            solids.iter().any(|s| build::inside(s, probe))
        } else {
            false
        };
        if held {
            for &t in m {
                keep[t as usize] = true;
            }
        }
    }
    (0..tris.len() as u32)
        .filter(|&t| keep[t as usize])
        .collect()
}

/// How far vertices that share a point move apart (mm; at most a tenth of
/// their shortest edge).
const PINCH_APART: f64 = 1e-4;

/// Checks that every edge is shared by two triangles in opposite
/// directions, and gives each fan of triangles around a vertex its own copy
/// of the vertex where a vertex has several (a pinch); vertices on one
/// point are then moved apart.
fn split_pinches(
    positions: &[DVec3],
    triangles: &[[u32; 3]],
) -> Result<(Vec<DVec3>, Vec<[u32; 3]>), MeshSolidError> {
    let mut directed: HashMap<(u32, u32), u32> = HashMap::with_capacity(triangles.len() * 3);
    let mut bad = 0;
    for (t, tri) in triangles.iter().enumerate() {
        for k in 0..3 {
            if directed
                .insert((tri[k], tri[(k + 1) % 3]), t as u32)
                .is_some()
            {
                bad += 1;
            }
        }
    }
    bad += directed
        .keys()
        .filter(|&&(a, b)| !directed.contains_key(&(b, a)))
        .count();
    if bad > 0 {
        return Err(MeshSolidError::NotClosed { edges: bad });
    }
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); positions.len()];
    for (t, tri) in triangles.iter().enumerate() {
        for &v in tri {
            around[v as usize].push(t as u32);
        }
    }
    let mut pos = positions.to_vec();
    let mut tris = triangles.to_vec();
    for v in 0..positions.len() as u32 {
        let fan = &around[v as usize];
        if fan.is_empty() {
            continue;
        }
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        let mut first = true;
        for &start in fan {
            if seen.contains(&start) {
                continue;
            }
            // Turn about v from `start` through shared edges.
            let mut members = vec![start];
            seen.insert(start);
            let mut t = start;
            loop {
                let tri = triangles[t as usize];
                let k = tri.iter().position(|&q| q == v).unwrap();
                let y = tri[(k + 1) % 3];
                let next = directed[&(y, v)];
                if next == start || !seen.insert(next) {
                    break;
                }
                members.push(next);
                t = next;
            }
            if first {
                first = false;
                continue;
            }
            let copy = pos.len() as u32;
            pos.push(positions[v as usize]);
            for m in members {
                for q in tris[m as usize].iter_mut() {
                    if *q == v {
                        *q = copy;
                    }
                }
            }
        }
    }
    apart(&mut pos, &tris);
    Ok((pos, tris))
}

/// Moves every vertex that shares its point with another (the copies of a
/// pinch, or the mesher's copies along two sheets that touch) a little into
/// its own fan, so that the solid's vertices and edges are distinct points:
/// a boolean on it later meets them as separate, not as one non-manifold
/// vertex or edge.
fn apart(pos: &mut [DVec3], tris: &[[u32; 3]]) {
    let key = |p: DVec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    let mut at: HashMap<[u64; 3], Vec<u32>> = HashMap::new();
    for (v, &p) in pos.iter().enumerate() {
        at.entry(key(p)).or_default().push(v as u32);
    }
    let shared: BTreeSet<u32> = at
        .into_values()
        .filter(|vs| vs.len() > 1)
        .flatten()
        .collect();
    if shared.is_empty() {
        return;
    }
    let mut sum: HashMap<u32, (DVec3, f64)> = shared
        .iter()
        .map(|&v| (v, (DVec3::ZERO, f64::INFINITY)))
        .collect();
    for tri in tris {
        for k in 0..3 {
            if let Some((s, shortest)) = sum.get_mut(&tri[k]) {
                for q in [tri[(k + 1) % 3], tri[(k + 2) % 3]] {
                    let d = pos[q as usize] - pos[tri[k] as usize];
                    *s += d;
                    *shortest = shortest.min(d.length());
                }
            }
        }
    }
    for (v, (s, shortest)) in sum {
        let step = PINCH_APART.min(0.1 * shortest);
        pos[v as usize] += s.normalize_or_zero() * step;
    }
}
