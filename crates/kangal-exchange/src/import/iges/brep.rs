// SPDX-License-Identifier: AGPL-3.0-or-later
//! IGES topology to kernel bodies.
//!
//! | IGES | kernel |
//! |------|--------|
//! | 186 manifold solid B-rep object | a solid: its shell the outer one, its void shells voids |
//! | 514 shell | a shell (one on its own: a solid when closed, else a sheet) |
//! | 510 face | a face; the shell's orientation flag 0 makes it `reversed` |
//! | 508 loop | a loop; an edge use whose flag is 0 runs the edge the other way; vertex uses (a pole) are left out |
//! | 504 edge list, 502 vertex list | edges and vertices, shared by every loop that names them |
//! | 144 trimmed surface (142 boundaries) | a face; trimmed surfaces are sewn by their edges into solids (closed) and sheets (open) |
//! | 108 bounded plane, 128 untrimmed surface | a face bounded by its curve, or by its parameter domain |
//! | a free curve | a wire |
//!
//! The orientation is not taken on trust: each face's loops are turned so
//! that its outer loop runs counter-clockwise about the face's normal
//! (the kernel's rule, whatever the writer's convention was), the faces
//! of a shell are turned to agree with each other over their shared
//! edges, and a shell is turned over when its volume comes out with the
//! wrong sign (an outer shell negative, a void positive). The healing is
//! STEP's (`step::brep::heal_edges`): vertices onto curves, lines
//! through their vertices, B-spline edges onto their faces, seams marked.
//!
//! Sewing trimmed surfaces: their boundary curves become edges; an edge
//! between the same two vertices that runs along an edge already made
//! (each one's middle on the other) is that edge, used the other way.

use super::geom::{bad, chain, type_name, unmapped, Reader, Segment};
use crate::import::bounds::grid_cell;
use crate::import::step::brep::{checked, heal_edges, RawEdge};
use crate::import::step::gaps::Healed;
use crate::import::ImportError;
use glam::DVec3;
use kangal_kernel::brep::{reversed_loop, BodyKind, CoEdge, Lump, Shell, Solid};
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;
use kangal_kernel::uv::{edge_samples, loop_uv, signed_area};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// What the file's geometry makes.
#[derive(Clone, Debug, Default)]
pub struct Bodies {
    pub solids: Vec<Solid>,
    /// The colour of each solid (`solids[i]`), when the file gives one: a
    /// B-rep object's own, else the one colour every face it was sewn from
    /// shares.
    pub colours: Vec<Option<[u8; 3]>>,
    pub sheets: Vec<Solid>,
    pub wires: Vec<Solid>,
    /// Free entities not read, by type: points, annotation-free geometry
    /// the kernel has no form for.
    pub skipped: BTreeMap<u32, usize>,
    /// What was done to the edges of the solids and sheets.
    pub healed: Healed,
}

/// Samples along a segment, its ends included.
const SAMPLES: usize = 16;

fn samples(s: &Segment) -> Vec<DVec3> {
    let (c, [t0, t1]) = s;
    (0..=SAMPLES)
        .map(|k| c.eval(t0 + (t1 - t0) * k as f64 / SAMPLES as f64))
        .collect()
}

fn nearest(pts: &[DVec3], p: DVec3) -> (usize, f64) {
    pts.iter()
        .enumerate()
        .map(|(i, q)| (i, q.distance(p)))
        .fold((0, f64::INFINITY), |a, b| if b.1 < a.1 { b } else { a })
}

fn spacing(pts: &[DVec3]) -> f64 {
    pts.windows(2)
        .map(|w| w[0].distance(w[1]))
        .fold(0.0, f64::max)
}

/// The vertices, edges and faces of one body as they are read.
struct Sew<'r, 'a> {
    r: &'r Reader<'a>,
    solid: Solid,
    raw: Vec<RawEdge>,
    /// Points along each raw edge, start to end (for matching).
    along: Vec<Vec<DVec3>>,
    grid: HashMap<(i64, i64, i64), Vec<usize>>,
    /// Raw edges by their two vertices, the smaller first.
    by_ends: HashMap<(usize, usize), Vec<usize>>,
    /// Listed edges (504 pointer, index): their raw edges in the edge's
    /// direction, and whether that runs against the edge's curve.
    listed: HashMap<(u32, usize), (Vec<usize>, bool)>,
    /// Vertex lists (502), placed, in mm.
    vertex_lists: HashMap<u32, Vec<DVec3>>,
}

impl<'r, 'a> Sew<'r, 'a> {
    fn new(r: &'r Reader<'a>) -> Self {
        Sew {
            r,
            solid: Solid::default(),
            raw: Vec::new(),
            along: Vec::new(),
            grid: HashMap::new(),
            by_ends: HashMap::new(),
            listed: HashMap::new(),
            vertex_lists: HashMap::new(),
        }
    }

    fn merge(&self) -> f64 {
        self.r.merge
    }

    fn cell(&self, p: DVec3) -> (i64, i64, i64) {
        grid_cell(p, 2.0 * self.merge())
    }

    /// The vertex at `p`: one already there within the merge tolerance, or
    /// a new one.
    fn vertex_at(&mut self, p: DVec3) -> usize {
        let (cx, cy, cz) = self.cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(vs) = self.grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &v in vs {
                            if self.solid.vertices[v].distance(p) <= self.merge() {
                                return v;
                            }
                        }
                    }
                }
            }
        }
        let v = self.solid.add_vertex(p);
        self.grid.entry((cx, cy, cz)).or_default().push(v);
        v
    }

    /// Is the segment no more than a point?
    fn degenerate(&self, pts: &[DVec3]) -> bool {
        pts.iter()
            .all(|p| p.distance(pts[0]) <= 10.0 * self.merge())
    }

    fn push_raw(&mut self, seg: &Segment, start: usize, end: usize, pts: Vec<DVec3>) -> usize {
        let i = self.raw.len();
        self.raw.push(RawEdge {
            curve: seg.0.clone(),
            start,
            end,
        });
        self.along.push(pts);
        self.by_ends
            .entry((start.min(end), start.max(end)))
            .or_default()
            .push(i);
        i
    }

    /// The co-edge of a boundary segment: an edge already made along the
    /// same points, used the other way or the same, else a new edge.
    /// `None` for a segment that shrinks to a point.
    fn shared(&mut self, seg: &Segment) -> Option<CoEdge> {
        let pts = samples(seg);
        if self.degenerate(&pts) {
            return None;
        }
        let a = self.vertex_at(pts[0]);
        let b = self.vertex_at(pts[SAMPLES]);
        let mid = pts[SAMPLES / 2];
        let tol = 10.0 * self.merge();
        let key = (a.min(b), a.max(b));
        for &c in self.by_ends.get(&key).into_iter().flatten() {
            let cs = &self.along[c];
            let (k, d) = nearest(cs, mid);
            let (_, d2) = nearest(&pts, cs[SAMPLES / 2]);
            let on = self.raw[c].curve.closest(mid).1.distance(mid) <= tol;
            if on && d <= spacing(cs) + tol && d2 <= spacing(&pts) + tol {
                let reversed = if a != b {
                    self.raw[c].start != a
                } else {
                    let here = pts[SAMPLES / 2 + 1] - pts[SAMPLES / 2 - 1];
                    let there = cs[(k + 1).min(SAMPLES)] - cs[k.saturating_sub(1)];
                    here.dot(there) < 0.0
                };
                return Some(CoEdge { edge: c, reversed });
            }
        }
        let e = self.push_raw(seg, a, b, pts);
        Some(CoEdge {
            edge: e,
            reversed: false,
        })
    }

    /// Point `index` (from 1) of vertex list `de`.
    fn listed_vertex(&mut self, de: u32, index: i64) -> Result<usize, ImportError> {
        if !self.vertex_lists.contains_key(&de) {
            let r = self.r;
            let e = r.typed(de, &[502])?;
            let n = r.count(e, 1)?;
            let place = r.placement(e, r.unit)?;
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let p = DVec3::new(
                    r.num(e, 2 + 3 * i)?,
                    r.num(e, 3 + 3 * i)?,
                    r.num(e, 4 + 3 * i)?,
                ) * r.unit;
                pts.push(place.point(p));
            }
            self.vertex_lists.insert(de, pts);
        }
        let p = usize::try_from(index)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.vertex_lists[&de].get(i).copied())
            .ok_or_else(|| bad(de, format!("no vertex {index}")))?;
        Ok(self.vertex_at(p))
    }

    /// Edge `index` (from 1) of edge list `de`: its raw edges from its
    /// start vertex to its end vertex, and whether that runs against its
    /// curve.
    fn listed_edge(&mut self, de: u32, index: i64) -> Result<(Vec<usize>, bool), ImportError> {
        let Ok(ix) = usize::try_from(index) else {
            return Err(bad(de, format!("no edge {index}")));
        };
        if let Some(e) = self.listed.get(&(de, ix)) {
            return Ok(e.clone());
        }
        let r = self.r;
        let e = r.typed(de, &[504])?;
        let n = r.count(e, 1)?;
        if ix == 0 || ix > n {
            return Err(bad(de, format!("no edge {index}")));
        }
        let at = 2 + 5 * (ix - 1);
        let curve = r.ptr(e, at)?;
        let start = self.listed_vertex(r.ptr(e, at + 1)?, r.int(e, at + 2)?)?;
        let end = self.listed_vertex(r.ptr(e, at + 3)?, r.int(e, at + 4)?)?;
        let mut segs = chain(r.curves(curve)?);
        let (Some(first), Some(last)) = (segs.first(), segs.last()) else {
            return Err(bad(de, format!("edge {index} has no curve")));
        };
        let (ps, pe) = (first.0.eval(first.1[0]), last.0.eval(last.1[1]));
        let (vs, ve) = (self.solid.vertices[start], self.solid.vertices[end]);
        let flipped =
            start != end && ps.distance(ve) + pe.distance(vs) < ps.distance(vs) + pe.distance(ve);
        if flipped {
            segs.reverse();
            for s in &mut segs {
                let (c, range) = s.0.reversed_over(s.1);
                *s = (c, range);
            }
        }
        let mut out = Vec::new();
        let count = segs.len();
        let mut from = start;
        for (k, seg) in segs.iter().enumerate() {
            let pts = samples(seg);
            let to = if k + 1 == count {
                end
            } else {
                self.vertex_at(pts[SAMPLES])
            };
            if self.degenerate(&pts) && from == to {
                continue;
            }
            out.push(self.push_raw(seg, from, to, pts));
            from = to;
        }
        self.listed.insert((de, ix), (out.clone(), flipped));
        Ok((out, flipped))
    }

    /// Loop 508: its co-edges in order.
    fn listed_loop(&mut self, de: u32) -> Result<Vec<CoEdge>, ImportError> {
        let r = self.r;
        let e = r.typed(de, &[508])?;
        let n = r.count(e, 1)?;
        r.spend(de, 1 + n)?;
        let mut i = 2;
        let mut out = Vec::new();
        for _ in 0..n {
            let kind = r.int(e, i)?;
            let list = r.ptr(e, i + 1)?;
            let index = r.int(e, i + 2)?;
            let agrees = r.int(e, i + 3)? != 0;
            let k = r.count(e, i + 4)?;
            i += 5 + 2 * k;
            if kind == 1 {
                // A vertex use: a loop that shrinks to a pole.
                continue;
            }
            let (edges, flipped) = self.listed_edge(list, index)?;
            if agrees != flipped {
                out.extend(edges.iter().map(|&edge| CoEdge {
                    edge,
                    reversed: false,
                }));
            } else {
                out.extend(edges.iter().rev().map(|&edge| CoEdge {
                    edge,
                    reversed: true,
                }));
            }
        }
        Ok(out)
    }

    /// Face 510, used by its shell with orientation flag `agrees`.
    fn listed_face(&mut self, de: u32, agrees: bool) -> Result<usize, ImportError> {
        let r = self.r;
        let e = r.typed(de, &[510])?;
        let surface = r.surface(r.ptr(e, 1)?)?;
        let n = r.count(e, 2)?;
        let outer = r.int(e, 3)? != 0;
        if n > 1 && !outer {
            return Err(unmapped(e, "a face whose loops include no outer one"));
        }
        let mut loops = Vec::new();
        for k in 0..n {
            let lp = self.listed_loop(r.ptr(e, 4 + k)?)?;
            if !lp.is_empty() {
                loops.push(lp);
            }
        }
        if loops.is_empty() {
            return Err(bad(de, "a face without loops"));
        }
        // The loops run about the surface's normal; the kernel's about the
        // face's (the orientation pass checks either way).
        let reversed = !agrees;
        if reversed {
            loops = loops.iter().map(|l| reversed_loop(l)).collect();
        }
        Ok(self.solid.add_face(surface, reversed, loops))
    }

    /// Shell 514: its faces.
    fn listed_shell(&mut self, de: u32) -> Result<Vec<usize>, ImportError> {
        let r = self.r;
        let e = r.typed(de, &[514])?;
        let n = r.count(e, 1)?;
        let mut faces = Vec::with_capacity(n);
        for k in 0..n {
            let face = r.ptr(e, 2 + 2 * k)?;
            let agrees = r.int(e, 3 + 2 * k)? != 0;
            faces.push(self.listed_face(face, agrees)?);
        }
        Ok(faces)
    }

    /// A boundary curve (a 142, or any curve) as a loop.
    fn boundary(&mut self, de: u32) -> Result<Vec<CoEdge>, ImportError> {
        let segs = chain(self.r.curves(de)?);
        Ok(segs.iter().filter_map(|s| self.shared(s)).collect())
    }

    /// The four sides of a B-spline surface's domain as a loop.
    fn domain_loop(&mut self, surface: &Surface, what: u32) -> Result<Vec<CoEdge>, ImportError> {
        let Surface::Bspline(s) = surface else {
            let e = self.r.entity(what)?;
            return Err(unmapped(e, "an untrimmed surface with no bounds"));
        };
        let [[u0, u1], [v0, v1]] = s.domain();
        let iso = |dir: usize, t: f64| -> Result<Curve, ImportError> {
            s.iso(dir, t)
                .map(|c| Curve::Bspline(std::sync::Arc::new(c)))
                .map_err(|why| super::geom::bad_geometry(what, why.to_string()))
        };
        let bottom = (iso(1, v0)?, [u0, u1]);
        let right = (iso(0, u1)?, [v0, v1]);
        let top = iso(1, v1)?.reversed_over([u0, u1]);
        let left = iso(0, u0)?.reversed_over([v0, v1]);
        Ok([bottom, right, top, left]
            .iter()
            .filter_map(|seg| self.shared(seg))
            .collect())
    }

    /// Trimmed surface 144 as a face.
    fn trimmed(&mut self, de: u32) -> Result<usize, ImportError> {
        let r = self.r;
        let e = r.typed(de, &[144])?;
        let sd = r.ptr(e, 1)?;
        let surface = r.surface(sd)?;
        let n1 = r.int(e, 2)?;
        let n2 = r.count(e, 3)?;
        let outer_de = r.ptr(e, 4)?;
        let mut loops = Vec::new();
        let outer = if n1 == 0 || outer_de == 0 {
            self.domain_loop(&surface, sd)?
        } else {
            self.boundary(outer_de)?
        };
        loops.push(outer);
        for k in 0..n2 {
            let lp = self.boundary(r.ptr(e, 5 + k)?)?;
            if !lp.is_empty() {
                loops.push(lp);
            }
        }
        if loops[0].is_empty() {
            return Err(bad(de, "a trimmed surface whose outer boundary is a point"));
        }
        Ok(self.solid.add_face(surface, false, loops))
    }

    /// A bounded plane (108, form 1) as a face.
    fn bounded_plane(&mut self, de: u32) -> Result<usize, ImportError> {
        let r = self.r;
        let e = r.typed(de, &[108])?;
        let surface = r.surface(de)?;
        let lp = self.boundary(r.ptr(e, 5)?)?;
        if lp.is_empty() {
            return Err(bad(de, "a plane bounded by a point"));
        }
        Ok(self.solid.add_face(surface, false, vec![lp]))
    }

    /// An untrimmed surface (128) as a face over its domain.
    fn whole_surface(&mut self, de: u32) -> Result<usize, ImportError> {
        let surface = self.r.surface(de)?;
        let lp = self.domain_loop(&surface, de)?;
        if lp.is_empty() {
            return Err(bad(de, "a surface whose domain is a point"));
        }
        Ok(self.solid.add_face(surface, false, vec![lp]))
    }

    /// The faces made, healed; what that took is added to `total`.
    fn healed(self, total: &mut Healed) -> Result<Solid, ImportError> {
        let (solid, healed) =
            heal_edges(self.solid, self.raw, self.r.merge, self.r.widest).map_err(iges_key)?;
        *total = total.and(healed);
        Ok(solid)
    }
}

/// STEP's healing keys as IGES ones.
pub fn iges_key(mut e: ImportError) -> ImportError {
    e.key = match e.key {
        "err_step_bad_geometry" => "err_iges_bad_geometry",
        "err_step_bad_solid" => "err_iges_bad_solid",
        "err_step_bad_entity" => "err_iges_bad_entity",
        k => k,
    };
    e
}

/// Turns each face's loops so that its outer loop runs counter-clockwise
/// about the face's normal in the parameter plane.
fn orient_loops(solid: &mut Solid) {
    let samples = edge_samples(solid, kangal_kernel::CIRCLE_SEGMENTS);
    for f in 0..solid.faces.len() {
        let face = &solid.faces[f];
        let Some(outer) = face.loops.first() else {
            continue;
        };
        let Ok(uv) = loop_uv(face, outer, &samples) else {
            continue;
        };
        let sense = if face.reversed { -1.0 } else { 1.0 };
        if sense * signed_area(&uv) < 0.0 {
            let face = &mut solid.faces[f];
            face.loops = face.loops.iter().map(|l| reversed_loop(l)).collect();
        }
    }
}

/// Does face `f` run edge `e` forwards (its first use)?
fn uses(solid: &Solid, f: usize) -> Vec<(usize, bool)> {
    solid.faces[f]
        .loops
        .iter()
        .flatten()
        .map(|ce| (ce.edge, !ce.reversed))
        .collect()
}

/// The faces using each edge, with the sense of the use.
fn edge_uses(solid: &Solid, faces: &[usize]) -> HashMap<usize, Vec<(usize, bool)>> {
    let mut m: HashMap<usize, Vec<(usize, bool)>> = HashMap::new();
    for &f in faces {
        for (e, fwd) in uses(solid, f) {
            m.entry(e).or_default().push((f, fwd));
        }
    }
    m
}

/// Turns faces of `faces` so that every edge two of them share runs one
/// way in one and the other way in the other (from the first face out).
fn agree(solid: &mut Solid, faces: &[usize]) {
    let mut faces_of: HashMap<usize, Vec<usize>> = HashMap::new();
    for &f in faces {
        for (e, _) in uses(solid, f) {
            let v = faces_of.entry(e).or_default();
            if !v.contains(&f) {
                v.push(f);
            }
        }
    }
    let sense = |s: &Solid, f: usize, e: usize| {
        s.faces[f]
            .loops
            .iter()
            .flatten()
            .find(|ce| ce.edge == e)
            .map(|ce| !ce.reversed)
    };
    let mut done: HashSet<usize> = HashSet::new();
    for &start in faces {
        if !done.insert(start) {
            continue;
        }
        let mut queue = VecDeque::from([start]);
        while let Some(f) = queue.pop_front() {
            for (e, fwd) in uses(solid, f) {
                for &g in faces_of.get(&e).into_iter().flatten() {
                    if g == f || done.contains(&g) {
                        continue;
                    }
                    if sense(solid, g, e) == Some(fwd) {
                        solid.faces[g].invert();
                    }
                    done.insert(g);
                    queue.push_back(g);
                }
            }
        }
    }
}

/// The signed volume bounded by shell `sh`.
fn shell_volume(solid: &Solid, sh: usize) -> Option<f64> {
    let mut t = solid.clone();
    t.lumps = vec![Lump { shells: vec![sh] }];
    kangal_kernel::measure::solid_properties(&t).map(|p| p.volume)
}

/// Orients a solid read from a B-rep: loops, faces within each shell,
/// then each shell by its volume.
fn orient_solid(solid: &mut Solid) {
    orient_loops(solid);
    for sh in 0..solid.shells.len() {
        let faces = solid.shells[sh].faces.clone();
        agree(solid, &faces);
    }
    for l in 0..solid.lumps.len() {
        let shells = solid.lumps[l].shells.clone();
        for (k, &sh) in shells.iter().enumerate() {
            let Some(v) = shell_volume(solid, sh) else {
                continue;
            };
            if (k == 0 && v < 0.0) || (k > 0 && v > 0.0) {
                for f in solid.shells[sh].faces.clone() {
                    solid.faces[f].invert();
                }
            }
        }
    }
}

/// The faces `faces` of `solid` as a body of their own (vertices and
/// edges renumbered); a lump when `closed`, else a sheet's shell.
fn extract(solid: &Solid, faces: &[usize], closed: bool) -> Solid {
    let mut out = Solid::default();
    let mut vmap: HashMap<usize, usize> = HashMap::new();
    let mut emap: HashMap<usize, usize> = HashMap::new();
    let mut fids = Vec::with_capacity(faces.len());
    for &f in faces {
        let face = &solid.faces[f];
        let mut loops = Vec::with_capacity(face.loops.len());
        for l in &face.loops {
            let mut lp = Vec::with_capacity(l.len());
            for ce in l {
                let e = *emap.entry(ce.edge).or_insert_with(|| {
                    let old = &solid.edges[ce.edge];
                    let mut v = |i: usize| {
                        *vmap
                            .entry(i)
                            .or_insert_with(|| out.add_vertex(solid.vertices[i]))
                    };
                    let (s, t) = (v(old.start), v(old.end));
                    let e = out.add_edge(old.curve.clone(), [old.t0, old.t1], s, t, old.seam);
                    out.edges[e].gap = old.gap;
                    e
                });
                lp.push(CoEdge {
                    edge: e,
                    reversed: ce.reversed,
                });
            }
            loops.push(lp);
        }
        fids.push(out.add_face(face.surface.clone(), face.reversed, loops));
    }
    if closed {
        out.add_lump(fids);
    } else {
        out.shells.push(Shell { faces: fids });
    }
    out
}

/// Faces sewn from separate surfaces: split into connected pieces, each
/// turned to agree, a closed piece a solid (turned outward), an open one
/// a sheet.
fn pieces(solid: &mut Solid, bodies: &mut Bodies) -> Result<(), ImportError> {
    orient_loops(solid);
    let n = solid.faces.len();
    let all: Vec<usize> = (0..n).collect();
    let by_edge = edge_uses(solid, &all);
    // Connected pieces by shared edges.
    let mut piece = vec![usize::MAX; n];
    let mut count = 0;
    for s in 0..n {
        if piece[s] != usize::MAX {
            continue;
        }
        let mut queue = VecDeque::from([s]);
        piece[s] = count;
        while let Some(f) = queue.pop_front() {
            for (e, _) in uses(solid, f) {
                for &(g, _) in &by_edge[&e] {
                    if piece[g] == usize::MAX {
                        piece[g] = count;
                        queue.push_back(g);
                    }
                }
            }
        }
        count += 1;
    }
    for p in 0..count {
        let faces: Vec<usize> = (0..n).filter(|&f| piece[f] == p).collect();
        agree(solid, &faces);
        let uses = edge_uses(solid, &faces);
        let closed = uses.values().all(|u| u.len() == 2);
        let body = checked(extract(solid, &faces, closed)).map_err(iges_key)?;
        match body.kind() {
            Some(BodyKind::Solid) => bodies.solids.push(body),
            _ => bodies.sheets.push(body),
        }
    }
    Ok(())
}

/// Is entity `e` free (independent, shown, and not read as part of
/// anything so far)?
fn free(r: &Reader, de: u32) -> bool {
    let Some(e) = r.g.get(de) else {
        return false;
    };
    e.status.subordinate == 0 && e.status.blank == 0 && !r.used.borrow().contains(&de)
}

const CURVES: &[u32] = &[100, 102, 104, 106, 110, 126, 142];
const SKIPPED_GEOMETRY: &[u32] = &[
    112, 114, 116, 118, 120, 122, 130, 140, 141, 143, 190, 192, 194, 196, 198,
];

/// Every body the file's free entities make.
pub fn bodies(r: &Reader) -> Result<Bodies, ImportError> {
    let mut out = Bodies::default();
    let des: Vec<(u32, u32, i32)> =
        r.g.entities
            .iter()
            .map(|e| (e.de, e.kind, e.form))
            .collect();
    // Solids.
    for &(de, kind, _) in &des {
        if kind != 186 || !free(r, de) {
            continue;
        }
        let e = r.typed(de, &[186])?;
        let mut sew = Sew::new(r);
        let outer = sew.listed_shell(r.ptr(e, 1)?)?;
        let lump = sew.solid.add_lump(outer);
        let n = r.count(e, 3)?;
        for k in 0..n {
            let void = sew.listed_shell(r.ptr(e, 4 + 2 * k)?)?;
            sew.solid.add_void(lump, void);
        }
        let mut solid = sew.healed(&mut out.healed)?;
        orient_solid(&mut solid);
        out.solids.push(checked(solid).map_err(iges_key)?);
        out.colours.push(colour_of(r, de));
    }
    // Shells and faces on their own.
    for &(de, kind, _) in &des {
        if !matches!(kind, 514 | 510) || !free(r, de) {
            continue;
        }
        let mut sew = Sew::new(r);
        if kind == 514 {
            sew.listed_shell(de)?;
        } else {
            sew.listed_face(de, true)?;
        }
        let mut solid = sew.healed(&mut out.healed)?;
        pieces(&mut solid, &mut out)?;
        out.colours.resize(out.solids.len(), colour_of(r, de));
    }
    // Trimmed and bounded surfaces, sewn together.
    let mut sew = Sew::new(r);
    let mut sewn = Vec::new();
    for &(de, kind, form) in &des {
        if !free(r, de) {
            continue;
        }
        match (kind, form) {
            (144, _) => {
                sew.trimmed(de)?;
                sewn.push(de);
            }
            (108, 1) => {
                sew.bounded_plane(de)?;
                sewn.push(de);
            }
            _ => {}
        }
    }
    for &(de, kind, _) in &des {
        if kind == 128 && free(r, de) {
            sew.whole_surface(de)?;
            sewn.push(de);
        }
    }
    if !sew.solid.faces.is_empty() {
        let mut solid = sew.healed(&mut out.healed)?;
        let before = out.solids.len();
        pieces(&mut solid, &mut out)?;
        // The solids sewn here take the colour all their surfaces share.
        let colours: Vec<Option<[u8; 3]>> = sewn.iter().map(|&de| colour_of(r, de)).collect();
        let shared = match colours.first() {
            Some(&Some(c)) if colours.iter().all(|x| *x == Some(c)) => Some(c),
            _ => None,
        };
        out.colours.resize(before, None);
        out.colours.resize(out.solids.len(), shared);
    }
    // Free curves: a wire each.
    for &(de, kind, form) in &des {
        if !CURVES.contains(&kind) || !free(r, de) {
            continue;
        }
        if kind == 106 && !matches!(form, 11 | 12 | 63) {
            *out.skipped.entry(kind).or_default() += 1;
            continue;
        }
        let segs = chain(r.curves(de)?);
        let mut sew = Sew::new(r);
        let mut prev = None;
        for seg in &segs {
            let pts = samples(seg);
            if sew.degenerate(&pts) {
                continue;
            }
            let a = prev.unwrap_or_else(|| sew.vertex_at(pts[0]));
            let b = sew.vertex_at(pts[SAMPLES]);
            sew.push_raw(seg, a, b, pts);
            prev = Some(b);
        }
        if sew.raw.is_empty() {
            continue;
        }
        let wire = sew.healed(&mut out.healed)?;
        out.wires.push(checked(wire).map_err(iges_key)?);
    }
    for &(de, kind, _) in &des {
        if SKIPPED_GEOMETRY.contains(&kind) && free(r, de) {
            *out.skipped.entry(kind).or_default() += 1;
        }
    }
    Ok(out)
}

/// The colour of entity `de`: a standard colour number (1 to 8) or a
/// colour definition (314, its three values percent of red, green, blue).
fn colour_of(r: &Reader, de: u32) -> Option<[u8; 3]> {
    let e = r.g.get(de)?;
    match e.colour {
        1 => Some([0, 0, 0]),
        2 => Some([255, 0, 0]),
        3 => Some([0, 255, 0]),
        4 => Some([0, 0, 255]),
        5 => Some([255, 255, 0]),
        6 => Some([255, 0, 255]),
        7 => Some([0, 255, 255]),
        8 => Some([255, 255, 255]),
        c if c < 0 => {
            let d = r.g.get(u32::try_from(-c).ok()?)?;
            if d.kind != 314 {
                return None;
            }
            let ch = |k: usize| {
                let v = d.param(k).as_f64()?;
                Some((v.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8)
            };
            Some([ch(1)?, ch(2)?, ch(3)?])
        }
        _ => None,
    }
}

/// What was left out, for the notice: `2 sheets, 1 wire, 3 points`.
pub fn describe(b: &Bodies, with_solids: bool) -> String {
    let mut parts = Vec::new();
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    if with_solids && !b.solids.is_empty() {
        parts.push(plural(b.solids.len(), "solid", "solids"));
    }
    if !b.sheets.is_empty() {
        parts.push(plural(b.sheets.len(), "sheet", "sheets"));
    }
    if !b.wires.is_empty() {
        parts.push(plural(b.wires.len(), "wire", "wires"));
    }
    for (&kind, &n) in &b.skipped {
        parts.push(format!("{n} x {} ({kind})", type_name(kind)));
    }
    if parts.is_empty() {
        "nothing".into()
    } else {
        parts.join(", ")
    }
}
