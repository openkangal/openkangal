// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sewing (docs/design/join.md): separate sheets joined along the boundary
//! edges they share, or curves joined end to end (Surface Design's Join), and the
//! inverse, a body taken apart into its domains or cells (Disassemble).
//!
//! Sheets are sewn in five steps:
//!
//! 1. **Vertices.** The vertices of free edges closer than the merging
//!    distance become one (the first one stays where it is).
//! 2. **Splits.** A free edge with another free edge's vertex on its
//!    interior is split there, so that edges meeting over part of their
//!    length (a closed circle whose vertex lies elsewhere on the other
//!    circle, a long edge along two short ones) end at the same vertices.
//! 3. **Matches.** Two free edges with the same ends that run together
//!    (samples of one within the merging distance of the other) are one
//!    edge: the first is kept, the uses of the second move to it. An edge
//!    that would be used three times (a T-junction) is refused.
//! 4. **Orientation and shells.** The connected pieces are the shells;
//!    each is oriented like its first face ([`orient_sheet`]), so the
//!    result faces the way the first element does.
//! 5. **Checks.** Connexity (one piece, else the widest gap is reported),
//!    tangency (the faces on either side of every sewn edge within
//!    [`TANGENT_ANGLE`]) and validity ([`check_sheet`]; a closed result
//!    also as a solid's skin with [`check_solid`]).
//!
//! The kernel has one tolerance ([`tol::LINEAR`]): a result whose vertices
//! are off its curves or whose edges are off its faces by more than that is
//! not valid. Elements that come within the merging distance of each other
//! but not within `tol::LINEAR` are therefore refused with the gap found
//! ([`JoinError::Inexact`]); Healing ([`crate::heal`]) closes such gaps
//! by moving the geometry onto each other first.

use crate::body::{assign_shells, extract_faces, orient_sheet, wire, BodyError};
use crate::brep::{BodyKind, CoEdge, EdgeId, FaceId, Solid, VertexId};
use crate::check::{check_sheet, check_solid, check_wire, Defect};
use crate::tol;
use crate::wireframe::TANGENT_ANGLE;
use glam::DVec3;
use std::fmt;

/// The default merging distance (mm).
pub const MERGE_DISTANCE: f64 = 1e-3;
/// The largest merging distance accepted (mm).
pub const MAX_MERGE_DISTANCE: f64 = 0.1;

/// Samples per edge for the coincidence and gap tests.
const SAMPLES: usize = 8;

/// The options of a Join.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoinOptions {
    /// Elements closer than this are joined (mm).
    pub distance: f64,
    /// Refuse a result in several pieces.
    pub connexity: bool,
    /// Refuse a result with a sharper edge or corner than `angle` where
    /// elements meet.
    pub tangency: bool,
    /// What still counts as tangent (radians).
    pub angle: f64,
}

impl Default for JoinOptions {
    fn default() -> Self {
        JoinOptions {
            distance: MERGE_DISTANCE,
            connexity: true,
            tangency: false,
            angle: TANGENT_ANGLE,
        }
    }
}

/// Why elements cannot be joined.
#[derive(Clone, Debug, PartialEq)]
pub enum JoinError {
    /// Nothing to join.
    Empty,
    /// The merging distance is not a positive number up to
    /// [`MAX_MERGE_DISTANCE`].
    BadDistance,
    /// Element `index` is a solid, a point body or empty.
    NotJoinable { index: usize },
    /// Sheets and curves together.
    Mixed,
    /// Three or more faces would share the edge through `at`.
    NonManifold { at: DVec3 },
    /// The faces cannot all be oriented alike (a Möbius band).
    NonOrientable,
    /// Elements meet within the merging distance but `gap` apart, more
    /// than the kernel tolerance: they need healing.
    Inexact { gap: f64 },
    /// The result is in several pieces; the widest gap between a piece
    /// and the others.
    Gap { gap: f64 },
    /// The elements meet at an angle (radians) at `at`.
    NotTangent { angle: f64, at: DVec3 },
    /// Two curves run on top of each other at `at`.
    Overlap { at: DVec3 },
    /// Healing would move a face by `gap` mm, more than the merging
    /// distance, or cannot rebuild a face through its moved edges (a
    /// boundary Fill cannot fill; `gap` is then the merging distance or 0).
    Unhealable { gap: f64 },
    /// Element `index` is frozen but would have to move.
    Frozen { index: usize },
    /// The result is not a valid body (a bug or an unsupported case).
    Invalid(Vec<Defect>),
}

impl fmt::Display for JoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JoinError::Empty => write!(f, "nothing to join"),
            JoinError::BadDistance => write!(
                f,
                "the merging distance must be above 0 and at most {MAX_MERGE_DISTANCE} mm"
            ),
            JoinError::NotJoinable { index } => {
                write!(f, "element {} is not a surface or a curve", index + 1)
            }
            JoinError::Mixed => write!(f, "surfaces and curves cannot be joined together"),
            JoinError::NonManifold { at } => write!(
                f,
                "more than two faces would meet at an edge through ({:.3}, {:.3}, {:.3})",
                at.x, at.y, at.z
            ),
            JoinError::NonOrientable => write!(f, "the faces cannot be oriented alike"),
            JoinError::Inexact { gap } => write!(f, "elements are {gap:.3e} mm apart"),
            JoinError::Gap { gap } => write!(f, "gap of {gap:.4} mm"),
            JoinError::NotTangent { angle, .. } => {
                write!(f, "elements meet at {:.2} degrees", angle.to_degrees())
            }
            JoinError::Overlap { .. } => write!(f, "two curves overlap"),
            JoinError::Unhealable { gap } => {
                write!(f, "cannot heal (a face would move {gap:.3e} mm)")
            }
            JoinError::Frozen { index } => {
                write!(f, "element {} is frozen but would have to move", index + 1)
            }
            JoinError::Invalid(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for JoinError {}

/// A joined body and where its faces and edges come from.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    /// A sheet (passes [`check_sheet`]) or a wire (passes [`check_wire`]).
    pub body: Solid,
    /// For every face: the element and its face.
    pub faces: Vec<(usize, FaceId)>,
    /// For every edge: the element and its edge (both pieces of a split
    /// edge come from the edge split).
    pub edges: Vec<(usize, EdgeId)>,
    /// Faces turned over to orient the result like its first element.
    pub flipped: Vec<FaceId>,
    /// A sheet without free edges (a closed skin; making it a solid is
    /// Close Surface).
    pub closed: bool,
}

/// Joins sheets (along shared boundary edges) or wires (end to end).
pub fn join(parts: &[&Solid], options: &JoinOptions) -> Result<Joined, JoinError> {
    if parts.is_empty() {
        return Err(JoinError::Empty);
    }
    if !(options.distance > 0.0 && options.distance <= MAX_MERGE_DISTANCE) {
        return Err(JoinError::BadDistance);
    }
    let mut sheets = false;
    let mut wires = false;
    for (index, p) in parts.iter().enumerate() {
        match p.kind() {
            Some(BodyKind::Sheet) => sheets = true,
            Some(BodyKind::Wire) => wires = true,
            _ => return Err(JoinError::NotJoinable { index }),
        }
    }
    if sheets && wires {
        return Err(JoinError::Mixed);
    }
    if sheets {
        match join_sheets(parts, options) {
            // Within the merging distance but not exact: the flexible
            // elements move onto their neighbours (sew_snap.rs), then sew.
            Err(JoinError::Inexact { gap }) => snap::snapped(parts, options.distance)
                .and_then(|moved| {
                    let refs: Vec<&Solid> = moved.iter().collect();
                    join_sheets(&refs, options).ok()
                })
                .ok_or(JoinError::Inexact { gap }),
            other => other,
        }
    } else {
        join_wires(parts, options)
    }
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (find(parent, a), find(parent, b));
    if a != b {
        parent[a.max(b)] = a.min(b);
    }
}

/// Where faces or edges come from: the element and its face or edge.
type Origins = Vec<(usize, usize)>;

/// The parts side by side, with the origin of every face and edge.
fn gathered(parts: &[&Solid]) -> (Solid, Origins, Origins) {
    let mut s = Solid::side_by_side(parts);
    s.lumps.clear();
    s.shells.clear();
    let mut faces = Vec::new();
    let mut edges = Vec::new();
    for (k, p) in parts.iter().enumerate() {
        faces.extend((0..p.faces.len()).map(|f| (k, f)));
        edges.extend((0..p.edges.len()).map(|e| (k, e)));
    }
    (s, faces, edges)
}

/// Merges the vertices among `which` closer than `distance` (each to the
/// lowest index of its cluster) and points every edge at the survivors.
/// Returns the widest distance merged.
fn merge_vertices(s: &mut Solid, which: &[VertexId], distance: f64) -> f64 {
    let mut parent: Vec<usize> = (0..s.vertices.len()).collect();
    for (i, &a) in which.iter().enumerate() {
        for &b in &which[i + 1..] {
            if s.vertices[a].distance(s.vertices[b]) <= distance {
                union(&mut parent, a, b);
            }
        }
    }
    let mut widest: f64 = 0.0;
    for v in 0..s.vertices.len() {
        let r = find(&mut parent, v);
        widest = widest.max(s.vertices[v].distance(s.vertices[r]));
    }
    for e in &mut s.edges {
        e.start = find(&mut parent, e.start);
        e.end = find(&mut parent, e.end);
    }
    widest
}

/// The vertices of the free edges, once each.
fn free_vertices(s: &Solid, free: &[EdgeId]) -> Vec<VertexId> {
    let mut v: Vec<VertexId> = free
        .iter()
        .flat_map(|&e| [s.edges[e].start, s.edges[e].end])
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Splits edge `e` (used once) at parameter `t` and vertex `v`: the edge
/// keeps `[t0, t]`, a new edge takes `[t, t1]`; the face's loop runs
/// through both.
pub(crate) fn split_edge(
    s: &mut Solid,
    origins: &mut Vec<(usize, EdgeId)>,
    e: EdgeId,
    t: f64,
    v: VertexId,
) {
    let mut second = s.edges[e].clone();
    second.t0 = t;
    second.start = v;
    s.edges[e].t1 = t;
    s.edges[e].end = v;
    let new = s.edges.len();
    s.edges.push(second);
    origins.push(origins[e]);
    for face in &mut s.faces {
        for lp in &mut face.loops {
            if let Some(i) = lp.iter().position(|ce| ce.edge == e) {
                if lp[i].reversed {
                    lp.splice(i..=i, [CoEdge::rev(new), CoEdge::rev(e)]);
                } else {
                    lp.splice(i..=i, [CoEdge::fwd(e), CoEdge::fwd(new)]);
                }
                return;
            }
        }
    }
}

/// Samples of edge `e` strictly inside its range.
fn inner_samples(s: &Solid, e: EdgeId) -> Vec<DVec3> {
    let edge = &s.edges[e];
    (1..SAMPLES)
        .map(|k| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / SAMPLES as f64))
        .collect()
}

/// The farthest any sample of `a` lies from edge `b`.
fn deviation(s: &Solid, a: EdgeId, b: EdgeId) -> f64 {
    let eb = &s.edges[b];
    inner_samples(s, a)
        .into_iter()
        .map(|p| eb.eval(eb.curve.project_in(p, eb.t0, eb.t1)).distance(p))
        .fold(0.0, f64::max)
}

fn same_ends(s: &Solid, a: EdgeId, b: EdgeId) -> bool {
    let (ea, eb) = (&s.edges[a], &s.edges[b]);
    (ea.start == eb.start && ea.end == eb.end) || (ea.start == eb.end && ea.end == eb.start)
}

/// Does edge `b` run the same way as edge `a` (they share their ends)?
fn same_sense(s: &Solid, a: EdgeId, b: EdgeId) -> bool {
    let (ea, eb) = (&s.edges[a], &s.edges[b]);
    if ea.start != ea.end {
        return ea.start == eb.start;
    }
    // Closed edges: compare the tangents where they start.
    let ta = ea.curve.d1(ea.t0);
    let tb = eb
        .curve
        .d1(eb.curve.project_in(ea.eval(ea.t0), eb.t0, eb.t1));
    ta.dot(tb) > 0.0
}

/// Removes edges no co-edge uses and vertices no edge uses (`keep_edge`
/// says which edges stay in a wire, where no face uses them).
fn compact(s: &mut Solid, origins: &mut Vec<(usize, EdgeId)>, keep_edge: &[bool]) {
    let mut new_edge = vec![usize::MAX; s.edges.len()];
    let mut edges = Vec::new();
    let mut kept_origins = Vec::new();
    for (e, edge) in s.edges.iter().enumerate() {
        if keep_edge[e] {
            new_edge[e] = edges.len();
            edges.push(edge.clone());
            kept_origins.push(origins[e]);
        }
    }
    for ce in s
        .faces
        .iter_mut()
        .flat_map(|f| f.loops.iter_mut().flatten())
    {
        ce.edge = new_edge[ce.edge];
    }
    let mut new_vertex = vec![usize::MAX; s.vertices.len()];
    let mut vertices = Vec::new();
    for e in &mut edges {
        for v in [&mut e.start, &mut e.end] {
            if new_vertex[*v] == usize::MAX {
                new_vertex[*v] = vertices.len();
                vertices.push(s.vertices[*v]);
            }
            *v = new_vertex[*v];
        }
    }
    s.edges = edges;
    s.vertices = vertices;
    *origins = kept_origins;
}

fn join_sheets(parts: &[&Solid], options: &JoinOptions) -> Result<Joined, JoinError> {
    let (mut s, faces, mut origins) = gathered(parts);
    let d = options.distance;
    let free_now = |s: &Solid| -> Vec<EdgeId> { s.free_edges() };
    // 1. Vertices.
    let free = free_now(&s);
    let ends = free_vertices(&s, &free);
    let widest = merge_vertices(&mut s, &ends, d);
    if widest > tol::LINEAR {
        return Err(JoinError::Inexact { gap: widest });
    }
    // 2. Splits, until no free vertex lies inside a free edge.
    let mut inexact: f64 = 0.0;
    loop {
        let free = free_now(&s);
        let verts = free_vertices(&s, &free);
        let mut cut = None;
        'search: for &e in &free {
            let edge = &s.edges[e];
            let (a, b) = (s.vertices[edge.start], s.vertices[edge.end]);
            for &v in &verts {
                if v == edge.start || v == edge.end {
                    continue;
                }
                let p = s.vertices[v];
                if p.distance(a) <= d || p.distance(b) <= d {
                    continue;
                }
                let t = edge.curve.project_in(p, edge.t0, edge.t1);
                let gap = edge.eval(t).distance(p);
                if gap <= d && t > edge.t0 && t < edge.t1 {
                    inexact = inexact.max(gap);
                    cut = Some((e, t, v));
                    break 'search;
                }
            }
        }
        match cut {
            Some((e, t, v)) => split_edge(&mut s, &mut origins, e, t, v),
            None => break,
        }
    }
    if inexact > tol::LINEAR {
        return Err(JoinError::Inexact { gap: inexact });
    }
    // 3. Matches.
    let uses = s.edge_use_counts();
    let free = free_now(&s);
    let mut partner: Vec<Option<EdgeId>> = vec![None; s.edges.len()];
    let mut sewn = Vec::new();
    for &a in &free {
        if partner[a].is_some() {
            continue;
        }
        let mut found: Vec<EdgeId> = Vec::new();
        for b in 0..s.edges.len() {
            if b == a || !same_ends(&s, a, b) {
                continue;
            }
            let dev = deviation(&s, a, b).max(deviation(&s, b, a));
            if dev > d {
                continue;
            }
            if dev > tol::LINEAR {
                return Err(JoinError::Inexact { gap: dev });
            }
            if uses[b] != 1 || partner[b].is_some() {
                return Err(JoinError::NonManifold {
                    at: s.edges[a].eval(0.5 * (s.edges[a].t0 + s.edges[a].t1)),
                });
            }
            found.push(b);
        }
        match found.as_slice() {
            [] => {}
            [b] => {
                partner[a] = Some(*b);
                partner[*b] = Some(a);
                sewn.push((a, *b));
            }
            _ => {
                return Err(JoinError::NonManifold {
                    at: s.edges[a].eval(0.5 * (s.edges[a].t0 + s.edges[a].t1)),
                })
            }
        }
    }
    let mut keep = vec![true; s.edges.len()];
    for &(a, b) in &sewn {
        let flip = !same_sense(&s, a, b);
        for ce in s
            .faces
            .iter_mut()
            .flat_map(|f| f.loops.iter_mut().flatten())
        {
            if ce.edge == b {
                ce.edge = a;
                ce.reversed ^= flip;
            }
        }
        keep[b] = false;
    }
    let used = s.edge_use_counts();
    for (k, n) in keep.iter_mut().zip(used) {
        *k &= n > 0;
    }
    // Which edges were sewn, carried through the compaction.
    let mut was_sewn = vec![false; s.edges.len()];
    for &(a, _) in &sewn {
        was_sewn[a] = true;
    }
    let sewn_flags: Vec<bool> = (0..s.edges.len())
        .filter(|&e| keep[e])
        .map(|e| was_sewn[e])
        .collect();
    compact(&mut s, &mut origins, &keep);
    // A sewn edge used twice by one face closes it on itself: a seam.
    for (e, _) in sewn_flags.iter().enumerate().filter(|(_, &f)| f) {
        {
            let users: Vec<FaceId> = s.edge_faces(e);
            s.edges[e].seam = users.len() == 2 && users[0] == users[1];
        }
    }
    // 4. Shells and orientation.
    assign_shells(&mut s);
    let flipped = orient_sheet(&mut s).map_err(|e| match e {
        BodyError::NonManifoldEdge { edge } => JoinError::NonManifold {
            at: s.edges[edge].eval(0.5 * (s.edges[edge].t0 + s.edges[edge].t1)),
        },
        _ => JoinError::NonOrientable,
    })?;
    // 5. Checks.
    if options.connexity && s.shells.len() > 1 {
        return Err(JoinError::Gap {
            gap: widest_gap(&s),
        });
    }
    if options.tangency {
        for e in (0..s.edges.len()).filter(|&e| sewn_flags[e]) {
            let users = s.edge_faces(e);
            if users.len() != 2 || users[0] == users[1] {
                continue;
            }
            let edge = &s.edges[e];
            let at = edge.eval(0.5 * (edge.t0 + edge.t1));
            let n = |f: FaceId| {
                let face = &s.faces[f];
                face.normal(face.surface.project(at))
            };
            let angle = n(users[0]).dot(n(users[1])).clamp(-1.0, 1.0).acos();
            if angle > options.angle {
                return Err(JoinError::NotTangent { angle, at });
            }
        }
    }
    check_sheet(&s).map_err(JoinError::Invalid)?;
    let closed = s.free_edges().is_empty();
    if closed {
        let mut skin = s.clone();
        skin.shells.clear();
        let all = (0..skin.faces.len()).collect();
        skin.add_lump(all);
        if check_solid(&skin).is_err() {
            skin.invert_faces();
            check_solid(&skin).map_err(JoinError::Invalid)?;
        }
    }
    Ok(Joined {
        body: s,
        faces,
        edges: origins,
        flipped,
        closed,
    })
}

/// Samples of the edges of shell `k` (its free edges, or all its edges
/// when it is closed).
fn shell_samples(s: &Solid, k: usize) -> Vec<DVec3> {
    let mut edges: Vec<EdgeId> = s.shells[k]
        .faces
        .iter()
        .flat_map(|&f| s.faces[f].loops.iter().flatten().map(|ce| ce.edge))
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let counts = s.edge_use_counts();
    let free: Vec<EdgeId> = edges.iter().copied().filter(|&e| counts[e] == 1).collect();
    let pick = if free.is_empty() { edges } else { free };
    pick.iter()
        .flat_map(|&e| {
            let edge = &s.edges[e];
            (0..=SAMPLES)
                .map(move |k| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / SAMPLES as f64))
        })
        .collect()
}

/// The widest gap between a piece and the others: for every piece, the
/// smallest distance to another piece, and the largest of these.
fn widest_gap(s: &Solid) -> f64 {
    let samples: Vec<Vec<DVec3>> = (0..s.shells.len()).map(|k| shell_samples(s, k)).collect();
    gap_of(&samples)
}

fn gap_of(pieces: &[Vec<DVec3>]) -> f64 {
    let mut widest: f64 = 0.0;
    for (i, a) in pieces.iter().enumerate() {
        let mut nearest = f64::INFINITY;
        for (j, b) in pieces.iter().enumerate() {
            if i == j {
                continue;
            }
            for p in a {
                for q in b {
                    nearest = nearest.min(p.distance(*q));
                }
            }
        }
        if nearest.is_finite() {
            widest = widest.max(nearest);
        }
    }
    widest
}

fn join_wires(parts: &[&Solid], options: &JoinOptions) -> Result<Joined, JoinError> {
    let (mut s, _, mut origins) = gathered(parts);
    let all: Vec<VertexId> = (0..s.vertices.len()).collect();
    let widest = merge_vertices(&mut s, &all, options.distance);
    if widest > tol::LINEAR {
        return Err(JoinError::Inexact { gap: widest });
    }
    let keep = vec![true; s.edges.len()];
    compact(&mut s, &mut origins, &keep);
    // Curves on top of each other.
    for a in 0..s.edges.len() {
        for b in a + 1..s.edges.len() {
            if same_ends(&s, a, b) && deviation(&s, a, b) <= options.distance {
                let e = &s.edges[a];
                return Err(JoinError::Overlap {
                    at: e.eval(0.5 * (e.t0 + e.t1)),
                });
            }
        }
    }
    // Pieces: edges joined at vertices.
    let mut parent: Vec<usize> = (0..s.vertices.len()).collect();
    for e in &s.edges {
        union(&mut parent, e.start, e.end);
    }
    let mut roots: Vec<usize> = (0..s.vertices.len())
        .map(|v| find(&mut parent, v))
        .collect();
    roots.sort_unstable();
    roots.dedup();
    if options.connexity && roots.len() > 1 {
        let pieces: Vec<Vec<DVec3>> = roots
            .iter()
            .map(|&r| {
                (0..s.vertices.len())
                    .filter(|&v| find(&mut parent.clone(), v) == r)
                    .map(|v| s.vertices[v])
                    .collect()
            })
            .collect();
        return Err(JoinError::Gap {
            gap: gap_of(&pieces),
        });
    }
    if options.tangency {
        for v in 0..s.vertices.len() {
            // The directions leaving the vertex along its edges.
            let mut away = Vec::new();
            for e in &s.edges {
                if e.start == v {
                    away.push(e.curve.d1(e.t0).normalize_or_zero());
                }
                if e.end == v {
                    away.push(-e.curve.d1(e.t1).normalize_or_zero());
                }
            }
            if let [a, b] = away.as_slice() {
                let angle = (-*a).dot(*b).clamp(-1.0, 1.0).acos();
                if angle > options.angle {
                    return Err(JoinError::NotTangent {
                        angle,
                        at: s.vertices[v],
                    });
                }
            }
        }
    }
    check_wire(&s).map_err(JoinError::Invalid)?;
    Ok(Joined {
        body: s,
        faces: Vec::new(),
        edges: origins,
        flipped: Vec::new(),
        closed: false,
    })
}

/// A piece of a disassembled body and where it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// A sheet or a wire.
    pub body: Solid,
    /// For a sheet, the faces of the input it copies, in order.
    pub faces: Vec<FaceId>,
    /// For a wire, the edges of the input it copies, in order.
    pub edges: Vec<EdgeId>,
}

/// The domains of a sheet or wire (its connected pieces) or, with
/// `cells`, every face or every edge on its own (Disassemble, All
/// Cells and Domains Only). Pieces are ordered by their first face or edge.
pub fn disassemble(body: &Solid, cells: bool) -> Result<Vec<Cell>, JoinError> {
    match body.kind() {
        Some(BodyKind::Sheet) => {
            let groups: Vec<Vec<FaceId>> = if cells {
                (0..body.faces.len()).map(|f| vec![f]).collect()
            } else {
                let mut s = body.clone();
                assign_shells(&mut s);
                s.shells.into_iter().map(|sh| sh.faces).collect()
            };
            groups
                .into_iter()
                .map(|faces| {
                    let x = extract_faces(body, &faces).map_err(|e| match e {
                        BodyError::InvalidResult(d) => JoinError::Invalid(d),
                        _ => JoinError::Invalid(Vec::new()),
                    })?;
                    Ok(Cell {
                        body: x.sheet,
                        faces,
                        edges: Vec::new(),
                    })
                })
                .collect()
        }
        Some(BodyKind::Wire) => {
            let n = body.vertices.len();
            let mut parent: Vec<usize> = (0..n).collect();
            if !cells {
                for e in &body.edges {
                    union(&mut parent, e.start, e.end);
                }
            }
            let mut groups: Vec<(usize, Vec<EdgeId>)> = Vec::new();
            for (i, e) in body.edges.iter().enumerate() {
                let key = if cells { i } else { find(&mut parent, e.start) };
                match groups.iter_mut().find(|g| g.0 == key) {
                    Some(g) => g.1.push(i),
                    None => groups.push((key, vec![i])),
                }
            }
            groups
                .into_iter()
                .map(|(_, edges)| {
                    let curves: Vec<_> = edges
                        .iter()
                        .map(|&e| {
                            let edge = &body.edges[e];
                            (edge.curve.clone(), [edge.t0, edge.t1])
                        })
                        .collect();
                    let w = wire(&curves).map_err(|e| match e {
                        BodyError::InvalidResult(d) => JoinError::Invalid(d),
                        _ => JoinError::Invalid(Vec::new()),
                    })?;
                    Ok(Cell {
                        body: w,
                        faces: Vec::new(),
                        edges,
                    })
                })
                .collect()
        }
        _ => Err(JoinError::NotJoinable { index: 0 }),
    }
}

#[path = "sew_snap.rs"]
pub(crate) mod snap;

#[cfg(test)]
#[path = "sew_tests.rs"]
mod tests;
