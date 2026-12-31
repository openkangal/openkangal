// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tetrahedra of bodies and room while they are made: the points with
//! what is known of them, the first tetrahedralisation, and moving the free
//! points for a better shape between two of them.

use super::grid::spread;
use super::near::{Jitter, PointTree};
use super::outside::of_room;
use super::room::Room;
use super::samples::{keep_apart, Piece, Sampled};
use super::shape::{BodyShape, Sizes};
use super::{SpaceMesh, SpaceOptions};
use crate::delaunay::{morton_order, Delaunay, InsertError, SUPER};
use crate::size::SizeField;
use crate::sources::Shape;
use crate::MeshError;
use glam::DVec3;

/// Free points keep this part of the size from those on surfaces, when they
/// are made and after they were moved.
const CLEAR: f64 = 0.62;
const CLEAR_MOVED: f64 = 0.45;
/// And this part of it from the skins of the bodies: the points of a skin
/// can lie far enough apart for one just above it, and there no point of the
/// skin has room any more.
const CLEAR_SKIN: f64 = 0.2;
/// How often the free points are moved to the middle of what is around them.
const MOVES: usize = 2;
/// The points go this part of the room beyond it, so that its outside is
/// made of element faces.
const BEYOND: f64 = 0.12;
const SHIFT: f64 = 0.03;
/// Skins of bodies are this part of the size away from the room's outside
/// or on it.
const SAME: f64 = 0.55;

/// What is known of a point.
#[derive(Clone, Debug)]
pub(super) struct Node {
    /// -1 inside, 0 on the surface of, 1 outside each body and, last, the
    /// room.
    pub sides: Vec<i8>,
    /// The surfaces it lies on: owner and face, or side of the room.
    pub faces: Vec<(u32, u32)>,
    /// Belongs to a surface: it is never moved.
    pub fixed: bool,
}

pub(super) struct Builder<'a> {
    pub shapes: &'a [BodyShape<'a>],
    pub room: &'a Room,
    pub opts: &'a SpaceOptions,
    pub sizes: Sizes<'a>,
    pub dt: Delaunay,
    /// Of the points of `dt` from [`SUPER`] on.
    pub nodes: Vec<Node>,
    /// By the places of their ends, which stay when all is made anew.
    pub pieces: Vec<([DVec3; 2], Piece)>,
    pub notes: Vec<String>,
    /// The points put there by the sizes, before any repair.
    pub wanted: usize,
}

impl<'a> Builder<'a> {
    pub fn new(
        shapes: &'a [BodyShape<'a>],
        room: &'a Room,
        opts: &'a SpaceOptions,
        bodies: Sampled,
    ) -> Result<Builder<'a>, MeshError> {
        let smallest = bodies
            .sizes
            .iter()
            .map(|s| s.1)
            .chain(opts.points.iter().map(|p| p.size))
            .fold(opts.largest, f64::min);
        if !(smallest > 0.0 && opts.largest.is_finite()) {
            return Err(MeshError::BadInput("size must be positive".into()));
        }
        let mut field = SizeField::new(opts.largest, smallest, 1.0 + opts.growth);
        for (t, h) in &bodies.sizes {
            field.add(*t, *h);
        }
        for p in &opts.points {
            let (center, radius) = (p.at, p.radius);
            field.control(Shape::Ball { center, radius }, p.size);
        }
        field.finish();
        let sizes = Sizes { field, shapes };
        let outer = of_room(room, &|p| sizes.at(p), shapes.len() as u32);
        let mut out = Builder {
            shapes,
            room,
            opts,
            sizes,
            dt: Delaunay::new(DVec3::ZERO, DVec3::ONE),
            nodes: Vec::new(),
            pieces: Vec::new(),
            notes: Vec::new(),
            wanted: 0,
        };
        let all = out.joined(bodies, outer);
        let places: Vec<DVec3> = all.points.iter().map(|p| p.at).collect();
        for p in &places {
            if out.room.signed(*p) > 1e-6 * out.room.radius {
                return Err(MeshError::BadInput(
                    "a body reaches out of the room around it".into(),
                ));
            }
        }
        let ends = |p: &Piece| p.ends.map(|v| places[v as usize]);
        out.pieces = all.pieces.iter().map(|p| (ends(p), *p)).collect();
        let mut points = Vec::with_capacity(places.len());
        for s in all.points {
            let mut node = out.node(s.at, &s.faces);
            node.fixed = true;
            points.push((s.at, node));
        }
        out.free_points(&places, &mut points);
        out.wanted = points.len();
        out.make(points)?;
        Ok(out)
    }

    /// The points of the bodies with those of the room's outside, where they
    /// do not coincide.
    fn joined(&self, bodies: Sampled, outer: Sampled) -> Sampled {
        let first = bodies.points.len() as u32;
        let mut all = bodies;
        all.points.extend(outer.points);
        all.pieces.extend(outer.pieces.iter().map(|p| Piece {
            ends: p.ends.map(|v| v + first),
            ..*p
        }));
        let gap: Vec<f64> = all
            .points
            .iter()
            .map(|p| SAME * self.sizes.at(p.at))
            .collect();
        // Bodies among each other are apart already.
        let bodies = self.shapes.len() as u32;
        let signed = |owner: u32, p: DVec3| self.signed(owner, p);
        let room = |owner: u32, p: DVec3| {
            if owner < bodies && self.room.signed(p) != 0.0 {
                return 1.0;
            }
            signed(owner, p)
        };
        keep_apart(all, &gap, &room)
    }

    /// How far `p` is out of a body or the room; 0 on the surface.
    pub fn signed(&self, owner: u32, p: DVec3) -> f64 {
        match self.shapes.get(owner as usize) {
            Some(s) => s.signed(p, self.opts.touch),
            None => self.room.signed(p),
        }
    }

    /// `p` moved onto the surface of an owner.
    pub fn onto(&self, owner: u32, p: DVec3) -> DVec3 {
        match self.shapes.get(owner as usize) {
            Some(s) => s.nearest(p).0,
            None => self.room.snapped(p),
        }
    }

    /// What there is to know of a point that lies on `faces` at least.
    pub fn node(&self, p: DVec3, faces: &[(u32, u32)]) -> Node {
        let owners = self.shapes.len() as u32 + 1;
        let mut out = Node {
            sides: Vec::with_capacity(owners as usize),
            faces: faces.to_vec(),
            fixed: false,
        };
        for owner in 0..owners {
            let known = faces.iter().any(|f| f.0 == owner);
            let d = if known { 0.0 } else { self.signed(owner, p) };
            out.sides.push(if d == 0.0 { 0 } else { d.signum() as i8 });
            if d == 0.0 && !known {
                match self.shapes.get(owner as usize) {
                    Some(s) => {
                        (s.nearest(p).1.iter()).for_each(|f| out.faces.push((owner, *f as u32)))
                    }
                    None => (self.room.sides_at(p).iter())
                        .for_each(|s| out.faces.push((owner, s.number()))),
                }
            }
        }
        out
    }

    /// Is `p` far enough from the skins of all bodies for a free point, the
    /// size there being `h`?
    fn off_skins(&self, p: DVec3, h: f64) -> bool {
        let far = |b: &BodyShape| b.signed(p, self.opts.touch).abs() > CLEAR_SKIN * h;
        self.shapes.iter().all(far)
    }

    /// Fills the bodies, the room and a little beyond it.
    fn free_points(&self, fixed: &[DVec3], out: &mut Vec<(DVec3, Node)>) {
        let [lo, hi] = self.room.bounds();
        let more = DVec3::splat(BEYOND * (hi - lo).max_element().max(self.room.radius));
        let size = |p: DVec3| self.sizes.at(p);
        let grid = spread(lo - more, hi + more, &[0, 1, 2], &size);
        let tree = PointTree::new(fixed);
        let mut jitter = Jitter::new();
        for p in grid {
            let h = size(p);
            let q = p + jitter.next() * (SHIFT * h);
            if tree.nearest(q).is_none_or(|(_, d)| d > CLEAR * h) && self.off_skins(q, h) {
                let node = self.node(q, &[]);
                out.push((q, node));
            }
        }
    }

    pub fn check_stop(&self) -> Result<(), MeshError> {
        match self.opts.stop {
            Some(stop) if stop() => Err(MeshError::Stopped),
            _ => Ok(()),
        }
    }

    /// The tetrahedra of `points`, from nothing.
    fn make(&mut self, points: Vec<(DVec3, Node)>) -> Result<(), MeshError> {
        if points.len() > self.opts.max_nodes {
            return Err(MeshError::TooManyNodes(self.opts.max_nodes));
        }
        let places: Vec<DVec3> = points.iter().map(|p| p.0).collect();
        let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        for p in &places {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        self.dt = Delaunay::new(lo, hi);
        self.nodes = Vec::with_capacity(points.len());
        let mut points: Vec<Option<(DVec3, Node)>> = points.into_iter().map(Some).collect();
        // Those on surfaces first: of two in one place the later one goes.
        let (first, then): (Vec<usize>, Vec<usize>) = morton_order(&places)
            .into_iter()
            .partition(|i| points[*i].as_ref().is_some_and(|p| p.1.fixed));
        for (n, i) in first.into_iter().chain(then).enumerate() {
            if n % 4096 == 0 {
                self.check_stop()?;
            }
            if let Some((p, node)) = points[i].take() {
                self.insert(p, node)?;
            }
        }
        Ok(())
    }

    /// Adds a point; `false` when there is one already.
    pub fn insert(&mut self, p: DVec3, node: Node) -> Result<bool, MeshError> {
        match self.dt.insert(p, crate::delaunay::NONE) {
            Ok(_) => {
                self.nodes.push(node);
                Ok(true)
            }
            Err(InsertError::Duplicate(v)) => {
                if v >= SUPER {
                    let own = &mut self.nodes[(v - SUPER) as usize];
                    for f in node.faces {
                        if !own.faces.contains(&f) {
                            own.faces.push(f);
                        }
                    }
                }
                Ok(false)
            }
            Err(InsertError::Outside) => Err(MeshError::Recovery(
                "a point could not be brought into the mesh".into(),
            )),
        }
    }

    pub fn run(mut self) -> Result<SpaceMesh, MeshError> {
        for _ in 0..MOVES {
            self.repair()?;
            let points = self.moved();
            self.make(points)?;
        }
        self.repair()?;
        self.finish()
    }

    /// The numbers of the points of tet `t`; `None` when it is gone or at the
    /// box around everything.
    pub fn tet(&self, t: usize) -> Option<[usize; 4]> {
        let t = &self.dt.tets[t];
        (t.alive && t.v.iter().all(|v| *v >= SUPER)).then(|| t.v.map(|v| (v - SUPER) as usize))
    }

    pub fn at(&self, node: usize) -> DVec3 {
        self.dt.pts[node + SUPER as usize]
    }

    /// All points, the free ones in the middle of the elements around them.
    fn moved(&self) -> Vec<(DVec3, Node)> {
        let count = self.nodes.len();
        let (mut sum, mut weight) = (vec![DVec3::ZERO; count], vec![0.0; count]);
        for t in 0..self.dt.tets.len() {
            let Some(v) = self.tet(t) else { continue };
            let p = v.map(|v| self.at(v));
            let volume = (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]).abs();
            let middle = (p[0] + p[1] + p[2] + p[3]) * 0.25;
            for v in v {
                sum[v] += middle * volume;
                weight[v] += volume;
            }
        }
        let fixed: Vec<DVec3> = (0..count)
            .filter(|i| self.nodes[*i].fixed)
            .map(|i| self.at(i))
            .collect();
        let tree = PointTree::new(&fixed);
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let (node, p) = (&self.nodes[i], self.at(i));
            // Those beyond the room hold its outside in place.
            let beyond = node.sides.last().is_some_and(|s| *s > 0);
            if node.fixed || beyond || weight[i] <= 0.0 {
                out.push((p, node.clone()));
                continue;
            }
            let q = sum[i] / weight[i];
            let near = tree.nearest(q).map_or(f64::INFINITY, |n| n.1);
            let h = self.sizes.at(q);
            if near > CLEAR_MOVED * h && self.off_skins(q, h) {
                let node = self.node(q, &[]);
                out.push((q, node));
            }
        }
        out
    }
}
