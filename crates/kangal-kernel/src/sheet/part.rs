// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet part: its records and the folded solid built from them.

use super::cut_over::Shapes;
use super::wound::wound;
use super::*;

impl SheetPart {
    pub(super) fn wall(&self, w: usize) -> Result<&Wall, SheetError> {
        self.walls.get(w).ok_or(SheetError::UnknownWall(w))
    }

    /// Checks every index the records hold (the fields are public, so a
    /// part may come from anywhere): at least one wall, every wall's loops
    /// with one edge per point, every bend's walls and edges present. The
    /// operations call it first, so a bad record is an error, never a panic.
    pub fn validate(&self) -> Result<(), SheetError> {
        self.params.validate()?;
        if !self.offset.is_finite() {
            return Err(SheetError::BadValue("the sheet offset is not finite"));
        }
        self.wall(0)?;
        for wall in &self.walls {
            for l in std::iter::once(&wall.region.outer).chain(&wall.region.holes) {
                let ok = match l.kind {
                    LoopKind::Chain => {
                        !l.points.is_empty()
                            && l.segs.len() == l.points.len()
                            && l.points.iter().all(|q| q.is_finite())
                    }
                    LoopKind::Circle { center, radius } => {
                        l.points.len() >= 3 && center.is_finite() && radius.is_finite()
                    }
                };
                if !ok {
                    return Err(SheetError::BadValue(
                        "a wall profile's edges do not match its points",
                    ));
                }
            }
        }
        let edges = |w: usize| match self.walls[w].region.outer.kind {
            LoopKind::Chain => self.walls[w].region.outer.segs.len(),
            LoopKind::Circle { .. } => 0,
        };
        for b in &self.bends {
            for (wall, edge) in [(b.parent, b.edge), (b.child, b.child_edge)] {
                self.wall(wall)?;
                if edge >= edges(wall) {
                    return Err(SheetError::UnknownEdge(EdgeRef { wall, edge }));
                }
            }
        }
        Ok(())
    }

    /// Has wall `w` no width? Such a wall stands where a bend begins or ends
    /// without anything straight beside it; it makes no solid.
    pub fn is_bare(&self, w: usize) -> bool {
        let outer = self.walls.get(w).map(|w| &w.region.outer);
        outer.is_some_and(|o| {
            let n = o.points.len();
            let round = (0..n).map(|i| o.points[i].distance(o.points[(i + 1) % n]));
            o.kind == LoopKind::Chain && o.exact_area().abs() <= LINEAR * round.sum::<f64>()
        })
    }

    /// The length of a straight edge; 0 where there is none.
    pub fn edge_length(&self, edge: EdgeRef) -> f64 {
        let points = self
            .walls
            .get(edge.wall)
            .map(|w| w.region.outer.points.as_slice())
            .unwrap_or_default();
        match points.get(edge.edge) {
            Some(a) => a.distance(points[(edge.edge + 1) % points.len()]),
            None => 0.0,
        }
    }

    /// Whether edge `edge` of wall `wall` carries a bend.
    pub fn is_bent(&self, edge: EdgeRef) -> bool {
        self.bends.iter().any(|b| {
            (b.parent == edge.wall && b.edge == edge.edge)
                || (b.child == edge.wall && b.child_edge == edge.edge)
        })
    }

    /// The frame of bend `i`.
    pub(crate) fn bend_frame(&self, i: usize) -> BendFrame {
        let b = &self.bends[i];
        BendFrame::new(&self.walls[b.parent], b, self.offset)
    }

    /// The straight wall edge whose side face holds the segment from `a`
    /// to `b` running along the edge (a rim of the side face, or any line
    /// on it parallel to the edge): how a picked solid edge is found among
    /// the records.
    pub fn edge_at(&self, a: DVec3, b: DVec3) -> Option<EdgeRef> {
        // Like every lookup, a part whose records do not hold together
        // answers nothing rather than an edge of a broken profile.
        if self.validate().is_err() {
            return None;
        }
        let t = self.params.thickness;
        let dir = (b - a).try_normalize()?;
        for (w, wall) in self.walls.iter().enumerate() {
            let outer = &wall.region.outer;
            if outer.kind != LoopKind::Chain {
                continue;
            }
            let n = outer.points.len();
            let normal = wall.plane.normal();
            for i in 0..n {
                if outer.segs.get(i) != Some(&Seg::Line) {
                    continue;
                }
                // Both long edges of a bare wall lie on each other.
                let bent = EdgeRef { wall: w, edge: i };
                if self.is_bare(w) && self.is_bent(bent) {
                    continue;
                }
                let (pa, pb) = (outer.points[i], outer.points[(i + 1) % n]);
                let len = pa.distance(pb);
                let e2 = (pb - pa) / len;
                let e3 = wall.plane.x * e2.x + wall.plane.y * e2.y;
                if dir.cross(e3).length() > 1e-6 {
                    continue;
                }
                let on = |p: DVec3| {
                    let q = wall.plane.project(p);
                    let z = (p - wall.plane.origin).dot(normal);
                    let along = (q - pa).dot(e2);
                    (q - pa).perp_dot(e2).abs() < LINEAR
                        && (-LINEAR..=len + LINEAR).contains(&along)
                        && (self.offset - LINEAR..=self.offset + t + LINEAR).contains(&z)
                };
                if on(a) && on(b) {
                    return Some(EdgeRef { wall: w, edge: i });
                }
            }
        }
        None
    }

    /// The record that planar face `face` of `solid` (this part's folded
    /// solid) lies on, decided at a point inside the face, so walls that
    /// share a plane (coplanar caps, aligned sides) are told apart by where
    /// the face is, not only by its plane. `None` for a face that is not
    /// planar, not in `solid`, or on no record.
    pub fn planar_face_record(&self, solid: &Solid, face: FaceId) -> Option<SheetFace> {
        let f = solid.faces.get(face)?;
        let Surface::Plane(plane) = &f.surface else {
            return None;
        };
        let n = if f.reversed {
            -plane.normal()
        } else {
            plane.normal()
        };
        let ch = FaceChart::new(&solid.vertices, &solid.edges, f).ok()?;
        let uv = interior_uv(&ch.polys, metric(&ch.surface, (ch.lo + ch.hi) / 2.0))?;
        self.record_at(ch.surface.eval(uv), n)
    }

    /// The record whose planar face holds the point `p` with normal `n`
    /// (either sense): a wall cap whose region holds `p`, a side face whose
    /// edge runs abreast of `p` within the wall's thickness, or a bend end
    /// whose annular section holds `p`. `p` should lie inside the face, not
    /// on its boundary, where neighbouring records meet.
    pub fn record_at(&self, p: DVec3, n: DVec3) -> Option<SheetFace> {
        if self.validate().is_err() {
            return None;
        }
        let parallel = |a: DVec3, b: DVec3| a.cross(b).length() < PARAM;
        let t = self.params.thickness;
        let (h0, h1) = (self.offset, self.offset + t);
        for (w, wall) in self.walls.iter().enumerate() {
            let plane = &wall.plane;
            let normal = plane.normal();
            let h = (p - plane.origin).dot(normal);
            if parallel(n, normal) {
                let top = (h - h1).abs() < LINEAR;
                if top || (h - h0).abs() < LINEAR {
                    let outer = wall.region.outer.outline();
                    let holes = cutout::hole_outlines(wall);
                    let q = plane.project(p);
                    if flat::in_outline(&outer, &holes, q) && !self.in_stamp(w, q) {
                        return Some(SheetFace::Cap { wall: w, top });
                    }
                }
                continue;
            }
            if !(h0 - LINEAR..=h1 + LINEAR).contains(&h) {
                continue;
            }
            let q = plane.project(p);
            // The edge of loop `l` whose side face holds the point.
            let edge_of = |l: &Loop| -> Option<usize> {
                if l.kind != LoopKind::Chain {
                    return None;
                }
                let m = l.points.len();
                (0..m).find(|&i| {
                    let (a, b) = (l.points[i], l.points[(i + 1) % m]);
                    let Some(e2) = (b - a).try_normalize() else {
                        return false;
                    };
                    let o = DVec2::new(e2.y, -e2.x);
                    let s3 = plane.x * o.x + plane.y * o.y;
                    let along = (q - a).dot(e2);
                    l.segs[i] == Seg::Line
                        && parallel(n, s3)
                        && (q - a).dot(o).abs() < LINEAR
                        && (-LINEAR..=a.distance(b) + LINEAR).contains(&along)
                })
            };
            let rings = std::iter::once(&wall.region.outer).chain(&wall.region.holes);
            for (ring, l) in rings.enumerate() {
                if let Some(edge) = edge_of(l) {
                    return Some(SheetFace::Side {
                        wall: w,
                        ring,
                        edge,
                    });
                }
            }
            if let Some(face) = cutout::cut_face(w, &wall.cuts, edge_of) {
                return Some(face);
            }
        }
        for (k, bend) in self.bends.iter().enumerate() {
            if !parallel(n, bend.axis_dir) {
                continue;
            }
            let (phi, r, along) = self.bend_frame(k).locate(p);
            let in_section = (-PARAM..=bend.angle + PARAM).contains(&phi)
                && (bend.radius - LINEAR..=bend.radius + bend.thickness + LINEAR).contains(&r);
            if !in_section {
                continue;
            }
            if along.abs() < LINEAR {
                return Some(SheetFace::BendEnd { bend: k, end: 0 });
            }
            if (along - bend.length()).abs() < LINEAR {
                return Some(SheetFace::BendEnd { bend: k, end: 1 });
            }
        }
        None
    }

    /// The wall solid of wall `w`.
    fn wall_solid(&self, w: usize) -> Result<Solid, SheetError> {
        let wall = &self.walls[w];
        let h0 = self.offset;
        let t = self.params.thickness;
        let plate = prism(&wall.plane, std::slice::from_ref(&wall.region), h0, h0 + t).0;
        cutout::subtract_cuts(plate, &wall.plane, wall.cuts.iter(), h0, t)
    }

    /// The folded solid: the walls and bends united, in the order they were
    /// made. Faces of different walls and bends that lie on one surface
    /// (the sides of a wall and of its bends, in one plane) stay separate
    /// faces with the bend limits between them, so each is
    /// named after its own record ([`SheetPart::planar_face_record`]).
    /// Passes [`check_solid`].
    pub fn solid(&self) -> Result<Solid, SheetError> {
        self.validate()?;
        if let Some(formed) = &self.formed {
            let plain = |w: &Wall| w.cuts.is_empty() && w.stamps.is_empty() && w.marks.is_empty();
            if self.walls.len() > 1 || !self.walls.iter().all(plain) {
                return Err(SheetError::Refused(
                    "a cone or a transition piece takes no further steps of the sheet",
                ));
            }
            check_solid(&formed.solid).map_err(SheetError::InvalidResult)?;
            return Ok(formed.solid.clone());
        }
        self.check_stamps()?;
        self.check_marks()?;
        let solid = match self.has_stamps() {
            true => self.stamped(self.with_openings().folded()?)?,
            false => self.folded()?,
        };
        let solid = self.engraved(solid)?;
        check_solid(&solid).map_err(SheetError::InvalidResult)?;
        Ok(solid)
    }

    /// The walls and bends united, without looking at the stamps.
    fn folded(&self) -> Result<Solid, SheetError> {
        let (h0, h1) = (self.offset, self.offset + self.params.thickness);
        Shapes {
            part: self,
            wall: &|w| self.wall_solid(w),
            bend: &|i| Ok(self.bend_frame(i).solid()),
            wall_left: &|w, left| Ok(prism(&self.walls[w].plane, left, h0, h1).0),
            bend_left: &|i, left| wound(&self.bends[i], &self.bend_frame(i), left),
        }
        .assemble()
    }

    /// The flat pattern.
    pub fn flat_pattern(&self) -> Result<FlatPattern, SheetError> {
        self.validate()?;
        FlatPattern::new(self)
    }
}
