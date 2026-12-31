// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat pattern of a sheet part (docs/design/sheetmetal-core.md §3):
//! walls are the nodes of a tree rooted at the first wall, bends its links.
//! Every bend unrolls to a strip `angle·(R + K·T)` wide, so every wall gets
//! a rigid map from its plane coordinates to the flat plane (the first
//! wall's plane, which stays in place). From these maps come the flat
//! outline, the flat solid, and the point maps between the folded and the
//! flat sheet both ways. All of it comes from the records, none from faces.

use super::cut_over::{map_region, Shapes};
use super::plane_region::difference;
use super::{cutout, outward, BendFrame, Cut, EdgeRef, SheetError, SheetPart};
use crate::boolean::{unite_unmerged, BooleanResult};
use crate::brep::{FaceId, Solid};
use crate::check::check_solid;
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{circle_points, contains, Loop, LoopKind, Region, Seg};
use crate::tol::LINEAR;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// A rigid, orientation-keeping map of the plane: `p ↦ origin + x·p.x +
/// x⊥·p.y` with `x` a unit vector and `x⊥` it turned by +90°.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iso2 {
    pub origin: DVec2,
    pub x: DVec2,
}

impl Iso2 {
    pub const IDENTITY: Iso2 = Iso2 {
        origin: DVec2::ZERO,
        x: DVec2::X,
    };

    pub fn apply(&self, p: DVec2) -> DVec2 {
        self.origin + self.apply_vector(p)
    }

    pub fn apply_vector(&self, v: DVec2) -> DVec2 {
        self.x * v.x + self.x.perp() * v.y
    }

    /// The inverse map.
    pub fn invert(&self, q: DVec2) -> DVec2 {
        let d = q - self.origin;
        DVec2::new(d.dot(self.x), d.dot(self.x.perp()))
    }

    /// The inverse map as a map.
    pub fn inverse(&self) -> Iso2 {
        Iso2 {
            origin: self.invert(DVec2::ZERO),
            x: DVec2::new(self.x.x, -self.x.y),
        }
    }

    /// `outer ∘ self`: first this map, then `outer`.
    pub fn then(&self, outer: &Iso2) -> Iso2 {
        Iso2 {
            origin: outer.apply(self.origin),
            x: outer.apply_vector(self.x),
        }
    }
}

/// The flat pattern of a [`SheetPart`]. [`FlatPattern::solid`] passes
/// [`check_solid`].
#[derive(Clone, Debug)]
pub struct FlatPattern {
    /// The records it was computed from.
    pub part: SheetPart,
    /// The flat plane: the first wall's plane. Flat points are given in
    /// space, on this plane's frame, with the sheet's heights unchanged.
    pub plane: Plane,
    /// For every wall, the map from its plane coordinates to flat
    /// coordinates.
    pub walls: Vec<Iso2>,
    /// The flat outline with every opening of the sheet, those of cutouts
    /// too, in flat coordinates.
    pub region: Region,
    /// The flat outline thickened by `T`, as the walls are.
    pub solid: Solid,
    /// Every wall's outer and hole outlines in its own plane coordinates.
    outlines: Vec<(Vec<DVec2>, Vec<Vec<DVec2>>)>,
    frames: Vec<BendFrame>,
}

fn map_seg(seg: &Seg, iso: &Iso2) -> Seg {
    match seg {
        Seg::Line => Seg::Line,
        Seg::Arc {
            center,
            radius,
            ccw,
        } => Seg::Arc {
            center: iso.apply(*center),
            radius: *radius,
            ccw: *ccw,
        },
        Seg::Spline { curve, reversed } => Seg::Spline {
            curve: Arc::new(curve.map_points(|p| iso.apply(p))),
            reversed: *reversed,
        },
    }
}

pub(super) fn map_loop(lp: &Loop, iso: &Iso2) -> Loop {
    if *iso == Iso2::IDENTITY {
        return lp.clone();
    }
    match lp.kind {
        LoopKind::Circle { center, radius } => {
            let center = iso.apply(center);
            Loop {
                points: circle_points(center, radius),
                kind: LoopKind::Circle { center, radius },
                src: lp.src.clone(),
                segs: Vec::new(),
            }
        }
        LoopKind::Chain => Loop {
            points: lp.points.iter().map(|&p| iso.apply(p)).collect(),
            kind: LoopKind::Chain,
            src: lp.src.clone(),
            segs: lp.segs.iter().map(|s| map_seg(s, iso)).collect(),
        },
    }
}

/// Distance between the segments `a b` and `c d`.
pub(super) fn segment_distance(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> f64 {
    let side = |o: DVec2, p: DVec2, q: DVec2| (p - o).perp_dot(q - o);
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    let to_seg = |p: DVec2, s: DVec2, e: DVec2| {
        let v = e - s;
        let l = v.length_squared();
        let t = if l > 0.0 {
            ((p - s).dot(v) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance(s + v * t)
    };
    to_seg(a, c, d)
        .min(to_seg(b, c, d))
        .min(to_seg(c, a, b))
        .min(to_seg(d, a, b))
}

/// Whether the closed polygon `pts` is simple: no two edges that are not
/// neighbours come within `LINEAR` of each other.
pub(super) fn is_simple(pts: &[DVec2]) -> bool {
    let m = pts.len();
    for i in 0..m {
        for j in i + 2..m {
            if i == 0 && j == m - 1 {
                continue;
            }
            let (a, b) = (pts[i], pts[(i + 1) % m]);
            let (c, d) = (pts[j], pts[(j + 1) % m]);
            if segment_distance(a, b, c, d) < LINEAR {
                return false;
            }
        }
    }
    true
}

/// Drops corners between two straight edges in line, and the tip of an
/// edge that runs back over the one before (a slit beside a bend that has
/// no relief closes in the flat).
fn merge_in_line(ring: &mut Vec<(DVec2, Seg)>) {
    loop {
        let m = ring.len();
        if m <= 3 {
            return;
        }
        let found = (0..m).find(|&i| {
            let prev = (i + m - 1) % m;
            let (a, b, c) = (ring[prev].0, ring[i].0, ring[(i + 1) % m].0);
            let (u, v) = (b - a, c - b);
            ring[prev].1 == Seg::Line
                && ring[i].1 == Seg::Line
                && u.perp_dot(v).abs() <= LINEAR * u.length().max(v.length())
        });
        match found {
            Some(i) => {
                ring.remove(i);
            }
            None => return,
        }
    }
}

/// Whether `p` lies in the outline `outer` with holes `holes`, its
/// boundary included (to `LINEAR`).
pub(super) fn in_outline(outer: &[DVec2], holes: &[Vec<DVec2>], p: DVec2) -> bool {
    let near = |pts: &[DVec2]| {
        let m = pts.len();
        (0..m).any(|i| segment_distance(p, p, pts[i], pts[(i + 1) % m]) <= LINEAR)
    };
    (contains(outer, p) || near(outer)) && holes.iter().all(|h| !contains(h, p) || near(h))
}

impl SheetPart {
    /// For every wall, the map from its plane coordinates to flat ones.
    pub(super) fn flat_maps(&self) -> Vec<Iso2> {
        let mut walls = vec![Iso2::IDENTITY; self.walls.len()];
        for i in self.bend_order() {
            let (b, f) = (&self.bends[i], self.bend_frame(i));
            let [pa, pb] = b.edge_points;
            let (o, e) = (outward(pa, pb), (pb - pa).normalize());
            // The child's coordinate along the edge is measured from its
            // own origin, which stays where the bend began when a later
            // corner shortens the bend.
            let along = (self.walls[b.child].plane.origin - f.origin).dot(f.e);
            let to_parent = Iso2 {
                origin: pa + o * b.allowance() + e * along,
                x: o,
            };
            walls[b.child] = to_parent.then(&walls[b.parent]);
        }
        walls
    }
}

impl FlatPattern {
    pub(super) fn new(part: &SheetPart) -> Result<FlatPattern, SheetError> {
        let part = &part.with_flat_holes();
        part.wall(0)?;
        let frames: Vec<BendFrame> = (0..part.bends.len()).map(|i| part.bend_frame(i)).collect();
        let walls = part.flat_maps();
        let mut region = if part.bends.is_empty() {
            part.walls[0].region.clone()
        } else {
            let mut ring = Vec::new();
            flat_ring(part, &walls, 0, 0, &mut ring)?;
            if ring.len() > 1 && ring[0].0.distance(ring[ring.len() - 1].0) <= LINEAR {
                ring.pop();
            }
            merge_in_line(&mut ring);
            let m = ring.len();
            let mut holes = Vec::new();
            for (w, wall) in part.walls.iter().enumerate() {
                for h in &wall.region.holes {
                    holes.push(map_loop(h, &walls[w]));
                }
            }
            Region {
                outer: Loop {
                    points: ring.iter().map(|r| r.0).collect(),
                    kind: LoopKind::Chain,
                    src: (0..m).collect(),
                    segs: ring.into_iter().map(|r| r.1).collect(),
                },
                holes,
            }
        };
        if !is_simple(&region.outer.outline()) || region.outer.exact_area() <= 0.0 {
            return Err(SheetError::FlatOverlap);
        }
        // A cut that goes over a bend is kept by every wall it meets.
        let mut cuts: Vec<Cut> = Vec::new();
        for (w, wall) in part.walls.iter().enumerate() {
            for c in &wall.cuts {
                let laid = map_cut(c, &walls[w]);
                if !cuts.iter().any(|k| same_cut(k, &laid)) {
                    cuts.push(laid);
                }
            }
        }
        if !cuts.is_empty() {
            let cuts: Vec<Region> = cuts.into_iter().map(|c| c.region).collect();
            region = match <[Region; 1]>::try_from(difference(&region, &cuts)?) {
                Ok([whole]) => whole,
                Err(_) => {
                    return Err(SheetError::Refused(
                        "the cutouts part the flat pattern in pieces",
                    ))
                }
            };
        }
        let plane = part.walls[0].plane;
        let h0 = part.offset;
        let slab = |r: &Region| {
            prism(
                &plane,
                std::slice::from_ref(r),
                h0,
                h0 + part.params.thickness,
            )
            .0
        };
        // Every wall and bend strip a slab of its own, united without
        // merging: the bend limits stay edges (the bend lines) and every
        // face lies on one record ([`FlatPattern::record_at`]). The single
        // slab of the outline if the union cannot be made.
        let solid = match record_slabs(part, &walls, &slab)? {
            Some(s) if check_solid(&s).is_ok() => s,
            _ => slab(&region),
        };
        check_solid(&solid).map_err(SheetError::InvalidResult)?;
        let outlines = part
            .walls
            .iter()
            .map(|w| (w.region.outer.outline(), cutout::hole_outlines(w)))
            .collect();
        Ok(FlatPattern {
            part: part.clone(),
            plane,
            walls,
            region,
            solid,
            outlines,
            frames,
        })
    }

    fn heights_hold(&self, z: f64) -> bool {
        let h0 = self.part.offset;
        (h0 - LINEAR..=h0 + self.part.params.thickness + LINEAR).contains(&z)
    }

    /// The flat point of the folded sheet point `p`: in the flat plane's
    /// frame, at the same height in the sheet. Points in a bend unroll
    /// along it: at turn `φ` they land `φ·(R + K·T)` past the support's
    /// tangent line at every depth. `None` when `p` is not in the sheet.
    pub fn to_flat(&self, p: DVec3) -> Option<DVec3> {
        if self.part.formed.is_some() {
            return None;
        }
        let t = self.part.params.thickness;
        for (w, wall) in self.part.walls.iter().enumerate() {
            let z = (p - wall.plane.origin).dot(wall.plane.normal());
            let q = wall.plane.project(p);
            let (outer, holes) = &self.outlines[w];
            if self.heights_hold(z) && in_outline(outer, holes, q) {
                return Some(self.plane.point(self.walls[w].apply(q), z));
            }
        }
        for (b, f) in self.part.bends.iter().zip(&self.frames) {
            let (phi, r, along) = f.locate(p);
            let slack = LINEAR / b.radius;
            if (b.radius - LINEAR..=b.radius + t + LINEAR).contains(&r)
                && (-slack..=b.angle + slack).contains(&phi)
                && (-LINEAR..=b.length() + LINEAR).contains(&along)
            {
                let [pa, pb] = b.edge_points;
                let (o, e) = (outward(pa, pb), (pb - pa).normalize());
                let local = pa + o * (phi * b.neutral_radius()) + e * along;
                let uv = self.walls[b.parent].apply(local);
                return Some(self.plane.point(uv, f.z_of_r(r)));
            }
        }
        None
    }

    /// The folded point of the flat point `q` (the inverse of
    /// [`FlatPattern::to_flat`]). `None` when `q` is not in the flat sheet.
    pub fn to_folded(&self, q: DVec3) -> Option<DVec3> {
        if self.part.formed.is_some() {
            return None;
        }
        let uv = self.plane.project(q);
        let z = (q - self.plane.origin).dot(self.plane.normal());
        if !self.heights_hold(z) {
            return None;
        }
        for (w, wall) in self.part.walls.iter().enumerate() {
            let local = self.walls[w].invert(uv);
            let (outer, holes) = &self.outlines[w];
            if in_outline(outer, holes, local) {
                return Some(wall.plane.point(local, z));
            }
        }
        for (i, (b, f)) in self.part.bends.iter().zip(&self.frames).enumerate() {
            let [pa, pb] = b.edge_points;
            let (o, e) = (outward(pa, pb), (pb - pa).normalize());
            let d = self.walls[b.parent].invert(uv) - pa;
            let (across, along) = (d.dot(o), d.dot(e));
            if (-LINEAR..=b.allowance() + LINEAR).contains(&across)
                && (-LINEAR..=b.length() + LINEAR).contains(&along)
                && !self.part.open_in_bend(i, pa + d)
            {
                let phi = across / b.neutral_radius();
                return Some(f.point(phi, f.r_of_z(z), along));
            }
        }
        None
    }

    /// The record a flat point (flat-plane coordinates) lies in: a wall, or
    /// the strip a bend unrolls to. Points on a limit between them go to
    /// the wall.
    pub fn record_at(&self, uv: DVec2) -> Option<FlatRecord> {
        for (w, iso) in self.walls.iter().enumerate() {
            let (outer, holes) = &self.outlines[w];
            if in_outline(outer, holes, iso.invert(uv)) {
                return Some(FlatRecord::Wall(w));
            }
        }
        self.part.bends.iter().enumerate().find_map(|(i, b)| {
            let [pa, pb] = b.edge_points;
            let (o, e) = (outward(pa, pb), (pb - pa).normalize());
            let d = self.walls[b.parent].invert(uv) - pa;
            let (across, along) = (d.dot(o), d.dot(e));
            ((-LINEAR..=b.allowance() + LINEAR).contains(&across)
                && (-LINEAR..=b.length() + LINEAR).contains(&along)
                && !self.part.open_in_bend(i, pa + d))
            .then_some(FlatRecord::Bend(i))
        })
    }

    /// The record a planar face of [`FlatPattern::solid`] parallel to the
    /// flat plane (a top or bottom face) lies on, decided at a point inside
    /// it.
    pub fn face_record(&self, face: FaceId) -> Option<FlatRecord> {
        use crate::boolean::chart::{interior_uv, metric, FaceChart};
        let f = self.solid.faces.get(face)?;
        let ch = FaceChart::new(&self.solid.vertices, &self.solid.edges, f).ok()?;
        let uv = interior_uv(&ch.polys, metric(&ch.surface, (ch.lo + ch.hi) / 2.0))?;
        self.record_at(self.plane.project(ch.surface.eval(uv)))
    }

    /// The bend lines: for every bend, the two limits of its strip (the
    /// tangent lines), in flat-plane coordinates.
    pub fn bend_lines(&self) -> Vec<[DVec2; 2]> {
        self.part
            .bends
            .iter()
            .flat_map(|b| {
                let [pa, pb] = b.edge_points;
                let o = outward(pa, pb) * b.allowance();
                let iso = &self.walls[b.parent];
                [
                    [iso.apply(pa), iso.apply(pb)],
                    [iso.apply(pa + o), iso.apply(pb + o)],
                ]
            })
            .collect()
    }

    /// The flat outline's extent along the flat plane's `x` and `y` axes.
    pub fn extent(&self) -> DVec2 {
        let pts = self.region.outer.outline();
        let lo = pts.iter().fold(DVec2::splat(f64::MAX), |a, &p| a.min(p));
        let hi = pts.iter().fold(DVec2::splat(f64::MIN), |a, &p| a.max(p));
        hi - lo
    }
}

/// The outer ring of wall `w` in flat coordinates, from its corner `start`
/// round to the corner before it, with the rings of the walls bent off its
/// edges spliced in. An edge with a bend becomes: the edge up to the bend,
/// the strip's side, the child's ring (its bend edge may run on past the
/// strip where a corner shortened the bend), the strip's other side, and
/// the rest of the edge.
fn flat_ring(
    part: &SheetPart,
    isos: &[Iso2],
    w: usize,
    start: usize,
    out: &mut Vec<(DVec2, Seg)>,
) -> Result<(), SheetError> {
    let outer = &part.walls[w].region.outer;
    let iso = &isos[w];
    if outer.kind != LoopKind::Chain {
        return Err(SheetError::Unsupported {
            edge: EdgeRef { wall: w, edge: 0 },
            what: "a bent wall bounded by a full circle",
        });
    }
    let n = outer.points.len();
    let push = |out: &mut Vec<(DVec2, Seg)>, p: DVec2| {
        if out.last().is_none_or(|l| l.0.distance(p) > LINEAR) {
            out.push((p, Seg::Line));
        }
    };
    for k in 0..n {
        let i = (start + k) % n;
        let p = iso.apply(outer.points[i]);
        match part.bends.iter().find(|b| b.parent == w && b.edge == i) {
            Some(b) => {
                let [pa, pb] = b.edge_points;
                let o = outward(pa, pb) * b.allowance();
                let child = &part.walls[b.child].region.outer;
                let m = child.points.len();
                let c_iso = &isos[b.child];
                push(out, p);
                push(out, iso.apply(pa));
                push(out, iso.apply(pa + o));
                // The child's ring from the end of its bend edge (abreast
                // of `pa`) round to its start (abreast of `pb`).
                let from = (b.child_edge + 1) % m;
                if out
                    .last()
                    .is_some_and(|l| l.0.distance(c_iso.apply(child.points[from])) <= LINEAR)
                {
                    out.pop();
                }
                flat_ring(part, isos, b.child, from, out)?;
                push(out, iso.apply(pb + o));
                push(out, iso.apply(pb));
                // The rest of the edge, to the next corner, follows.
            }
            None => {
                if out.last().is_some_and(|l| l.0.distance(p) <= LINEAR) {
                    out.pop();
                }
                out.push((p, map_seg(&outer.segs[i], iso)))
            }
        }
    }
    Ok(())
}

/// The flat slabs of every wall and bend strip of `part`, united without
/// merging. `None` when a union fails (the caller then uses the outline's
/// single slab).
fn record_slabs(
    part: &SheetPart,
    isos: &[Iso2],
    slab: &dyn Fn(&Region) -> Solid,
) -> Result<Option<Solid>, SheetError> {
    if part.bends.iter().any(|b| !b.cuts.is_empty()) {
        let h0 = part.offset;
        let laid = |w: usize, left: &[Region]| -> Result<Solid, SheetError> {
            let left = left.iter().map(|r| map_region(r, &isos[w]));
            let left: Vec<_> = left.collect();
            Ok(prism(&part.walls[0].plane, &left, h0, h0 + part.params.thickness).0)
        };
        let made = Shapes {
            part,
            wall: &|w| {
                let own = std::slice::from_ref(&part.walls[w].region);
                let cuts = (part.walls[w].cuts.iter())
                    .map(|c| map_cut(c, &isos[w]))
                    .collect::<Vec<_>>();
                cutout::subtract_cuts(
                    laid(w, own)?,
                    &part.walls[0].plane,
                    cuts.iter(),
                    h0,
                    part.params.thickness,
                )
            },
            bend: &|i| laid(part.bends[i].parent, &[part.strip(i)]),
            wall_left: &laid,
            bend_left: &|i, left| laid(part.bends[i].parent, left),
        }
        .assemble();
        return match made {
            Ok(solid) => Ok(Some(solid)),
            Err(SheetError::Boolean(_)) => Ok(None),
            Err(e) => Err(e),
        };
    }
    let mut pieces = Vec::new();
    for (w, wall) in part.walls.iter().enumerate() {
        if part.is_bare(w) {
            continue;
        }
        let region = Region {
            outer: map_loop(&wall.region.outer, &isos[w]),
            holes: wall
                .region
                .holes
                .iter()
                .map(|h| map_loop(h, &isos[w]))
                .collect(),
        };
        let cuts = wall
            .cuts
            .iter()
            .map(|c| map_cut(c, &isos[w]))
            .collect::<Vec<_>>();
        let plane = part.walls[0].plane;
        pieces.push(cutout::subtract_cuts(
            slab(&region),
            &plane,
            cuts.iter(),
            part.offset,
            part.params.thickness,
        )?);
    }
    for b in &part.bends {
        let [pa, pb] = b.edge_points;
        let o = outward(pa, pb) * b.allowance();
        let iso = &isos[b.parent];
        let pts = [pa, pb, pb + o, pa + o].map(|q| iso.apply(q));
        let mut strip = Loop::polygon(pts.to_vec(), vec![0, 1, 2, 3]);
        if strip.exact_area() < 0.0 {
            strip = strip.reversed();
        }
        pieces.push(slab(&Region {
            outer: strip,
            holes: Vec::new(),
        }));
    }
    let mut it = pieces.into_iter();
    let Some(mut solid) = it.next() else {
        return Ok(None);
    };
    for piece in it {
        match unite_unmerged(&solid, &piece) {
            Ok(BooleanResult::Solid { solid: s, .. }) => solid = s,
            _ => return Ok(None),
        }
    }
    Ok(Some(solid))
}

/// A cutout of wall `wall` taken to flat coordinates.
pub(super) fn map_cut(c: &Cut, iso: &Iso2) -> Cut {
    Cut {
        tag: c.tag,
        region: Region {
            outer: map_loop(&c.region.outer, iso),
            holes: c.region.holes.iter().map(|h| map_loop(h, iso)).collect(),
        },
    }
}

/// Whether two cuts in the same coordinates have the same outline: one kept
/// by two walls, or by both halves of a mirrored sheet.
pub(super) fn same_cut(a: &Cut, b: &Cut) -> bool {
    let (p, q) = (&a.region.outer.points, &b.region.outer.points);
    let there = |p: &DVec2| q.iter().any(|q| p.distance(*q) <= LINEAR);
    p.len() == q.len() && p.iter().all(there)
}

/// What a point of the flat pattern lies in ([`FlatPattern::record_at`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatRecord {
    Wall(usize),
    Bend(usize),
}
