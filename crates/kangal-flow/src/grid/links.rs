// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts of all cells and how they touch: each other, walls, openings
//! and the sides of the box.

use super::closing::Closing;
use super::cutting::{cut_with, is_same, whole, Cut, Part, Seen, Skinned};
use super::distances::Distances;
use super::halving::{Beside, Halved, Key};
use super::polyhedron::Patch;
use super::rims::Rims;
use super::sheets::{Asked, Sheets, BLOCK};
use super::tips::Tip;
use crate::parallel::{self, TO_WALL};
use crate::region::{Opening, Thin, Walls};
use crate::{FlowError, Place};
use glam::DVec3;

/// What the region is made of, besides the cells.
pub(super) struct Work<'a> {
    pub walls: &'a Rims<'a>,
    pub openings: &'a [Opening],
    pub solid: bool,
    /// The region lies inside a part: at the outer sides it has leaked.
    pub inside: bool,
    /// Sides that end the region all the same: those of a slab, and the axis of a ring.
    pub closed: [bool; 6],
}

/// Two parts of the same kind with a common face.
#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    pub from: u32,
    pub to: u32,
    /// Towards `to`, as `from` sees it.
    pub patch: Patch,
    pub far: Far,
    /// The cell whose side the patch was cut from, and the side.
    pub cell: u32,
    pub side: u8,
    /// Which of the two triangles of that side.
    pub triangles: [bool; 2],
}

/// Where the second part of two that touch is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Far {
    Here,
    /// At the other end of a flow that repeats, this far away.
    Step(DVec3),
    /// At the low angle of a ring; the first is at the high one.
    Turn,
}

/// Where a part ends.
#[derive(Clone, Copy, Debug)]
pub(super) struct End {
    pub part: u32,
    pub place: Place,
    /// Out of the part.
    pub patch: Patch,
    /// The solid that touches the fluid there.
    pub behind: Option<u32>,
    /// The side and triangle of the cell of the part it closes; `None`: it was cut into
    /// the cell.
    pub closes: Option<(u8, u8)>,
}

#[derive(Default)]
pub(super) struct Linked {
    pub parts: Vec<Part>,
    /// Volume of the whole cell each part comes from.
    pub cell: Vec<f64>,
    pub links: Vec<Link>,
    pub ends: Vec<End>,
    /// Parts that reach the outer sides of a region that should be closed.
    pub outside: Vec<u32>,
    /// Walls between corners of cells, and those that are lost.
    pub sheets: Sheets,
    pub thin: Vec<Thin>,
    /// Ends beside the rim of an opening where neither it nor a wall is.
    pub shut: Vec<u32>,
    /// The first part of each cell.
    pub first: Vec<u32>,
    /// Cells left whole or empty: what their corners say was not asked.
    pub uncut: Vec<bool>,
    pub tips: Vec<Tip>,
    /// Pieces of openings with another one within a cell: the end, its opening, the other.
    pub borders: Vec<(u32, u32, u32)>,
    /// The corners of the pieces of walls, by their ends, where flat cells may stand on the
    /// walls; and the ends below which they do.
    pub rims: Vec<(u32, Vec<DVec3>)>,
    pub raised: Vec<bool>,
}

/// Operations to cut a cell, roughly.
const TO_CUT: usize = 10_000;

impl Linked {
    pub fn new(
        halved: &Halved,
        work: &Work,
        (sheets, asked): (Sheets, Asked),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Linked, FlowError> {
        let mut out = Linked {
            sheets,
            ..Linked::default()
        };
        let (closing, fine) = Closing::of(work.openings, work.walls, halved);
        let cuts = out.cut_all(halved, work, asked, (&closing, fine), stopped)?;
        let first: Vec<u32> = (cuts.iter())
            .scan(0, |n, c| {
                let me = *n;
                *n += c.parts.len() as u32;
                Some(me)
            })
            .collect();
        // Asked ahead on many threads: the face each piece of wall belongs to.
        let faces = parallel::ask(cuts.len(), TO_WALL / 4, |i| {
            let size = halved.extent(halved.cells[i]).1.length();
            let face = |w: &Skinned| face_of(work.walls, &w.patch, w.face, size);
            cuts[i].walls.iter().map(face).collect::<Vec<u32>>()
        });
        for (i, c) in cuts.iter().enumerate() {
            let size = halved.extent(halved.cells[i]).1;
            out.parts.extend_from_slice(&c.parts);
            out.cell.resize(out.parts.len(), size.element_product());
            out.skins((c, &faces[i]), first[i], work, &closing, size.length());
        }
        for (i, k) in halved.cells.iter().enumerate() {
            for side in 0..6 {
                out.across(halved, work, &cuts, &first, i, *k, side);
            }
        }
        out.first = first;
        out.thin = out.sheets.lost(halved, work.walls, &out.walled());
        Ok(out)
    }

    /// By cell: whether some of its fluid ends at a wall.
    fn walled(&self) -> Vec<bool> {
        let mut out = vec![false; self.first.len()];
        for e in self
            .ends
            .iter()
            .filter(|e| matches!(e.place, Place::Wall(_)))
        {
            let cell = self.first.partition_point(|f| *f <= e.part) - 1;
            out[cell] = true;
        }
        out
    }

    fn cut_all(
        &mut self,
        halved: &Halved,
        work: &Work,
        asked: Asked,
        (closing, fine): (&Closing, f64),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Cut>, FlowError> {
        let mut distances = Distances::new(halved, work.walls, closing, fine);
        distances.known = asked.corners;
        // Cells that were not cut, each with whether it is fluid.
        let mut uncut: Vec<(u32, bool)> = Vec::new();
        let mut out = Vec::with_capacity(halved.cells.len());
        let bent = halved.lines.bend.is_some();
        let rims = work.walls.raised().is_some();
        let sheets = &self.sheets;
        // Each cell is cut for itself, so a block of them on many threads.
        for (block, cells) in halved.cells.chunks(BLOCK).enumerate() {
            if stopped() {
                return Err(FlowError::Stopped);
            }
            // Where in `out` a cell to cut belongs, and the cell.
            let mut open: Vec<(usize, Key)> = Vec::new();
            for (i, k) in cells.iter().enumerate() {
                let i = block * BLOCK + i;
                let (middle, size) = halved.extent(*k);
                let half = 0.5 * size.length();
                let distance = asked.middle[i];
                let opened = closing.near(middle, half);
                let free = distance.abs() > half * (1.0 + 1e-6);
                let dry = |wet: bool| !wet || closing.behind(middle);
                if free && !opened && !work.solid && dry(distance > 0.0) {
                    uncut.push((i as u32, false));
                    out.push(Cut::default());
                } else if free && !opened && !bent {
                    uncut.push((i as u32, distance > 0.0));
                    out.push(whole(middle, size, distance > 0.0, Seen::of(k.at)));
                } else {
                    open.push((i, *k));
                    out.push(Cut::default());
                }
            }
            let keys: Vec<Key> = open.iter().map(|o| o.1).collect();
            distances.ready(&keys);
            let corners: Vec<_> = keys.iter().map(|k| distances.corners(*k)).collect();
            let cuts = parallel::ask(open.len(), TO_CUT, |n| {
                let ((i, k), mut corners) = (open[n], corners[n]);
                let size = halved.extent(k).1;
                let distance = asked.middle[i];
                let free = distance.abs() > 0.5 * size.length() * (1.0 + 1e-6);
                // Beside an opening the corners know the wall as it is farther inside. The
                // neighbours cut their sides by them, so what they say counts here too.
                let differs = corners.iter().any(|c| c.distance * distance < 0.0);
                if free && !differs {
                    // Its size is that of the bent cell only nearly.
                    corners.iter_mut().for_each(|c| c.distance = distance);
                }
                let walls = sheets.of(halved, k);
                cut_with(&corners, &walls, size, distance > 0.0, Seen::of(k.at), rims)
            });
            for ((i, _), cut) in open.into_iter().zip(cuts) {
                out[i] = cut;
            }
        }
        self.uncut = vec![false; out.len()];
        for i in recut(
            halved,
            (&mut distances, &self.sheets),
            uncut,
            &mut out,
            rims,
        ) {
            self.uncut[i as usize] = true;
        }
        Ok(out)
    }

    /// The walls and openings inside a cell.
    fn skins(
        &mut self,
        (c, faces): (&Cut, &[u32]),
        first: u32,
        work: &Work,
        closing: &Closing,
        size: f64,
    ) {
        for (wall, face) in c.walls.iter().zip(faces) {
            let Skinned {
                part,
                behind,
                patch,
                rim,
                ..
            } = wall;
            let behind = behind.map(|b| first + u32::from(b));
            let part = first + u32::from(*part);
            if !self.tip((part, patch, behind), work, closing, size) {
                if !rim.is_empty() {
                    self.rims.push((self.ends.len() as u32, rim.clone()));
                }
                self.ends.push(End {
                    part,
                    place: Place::Wall(*face),
                    patch: *patch,
                    behind,
                    closes: None,
                });
            }
        }
        for (part, patch) in &c.openings {
            let at = patch.centre();
            if self.tip((first + u32::from(*part), patch, None), work, closing, size) {
                continue;
            }
            let own = closing.whose(at, patch.area, size);
            // Close to a wall the piece is as good as on it.
            if own.is_none() && work.walls.nearest(at).distance.abs() > 0.2 * size {
                self.shut.push(self.ends.len() as u32);
            }
            let other = own.and_then(|own| closing.other(own, at, patch.area, size));
            if let (Some(a), Some(b)) = (own, other) {
                self.borders.push((self.ends.len() as u32, a, b));
            }
            self.ends.push(End {
                part: first + u32::from(*part),
                place: own.map_or_else(|| Place::Wall(work.walls.nearest(at).face), Place::Opening),
                patch: *patch,
                behind: None,
                closes: None,
            });
        }
    }

    /// What touches at a side of a cell. A side between two cells of one size
    /// is looked at once, from the lower one; one between unequal cells from
    /// the smaller.
    #[allow(clippy::too_many_arguments)]
    fn across(
        &mut self,
        halved: &Halved,
        work: &Work,
        cuts: &[Cut],
        first: &[u32],
        me: usize,
        k: Key,
        side: usize,
    ) {
        let (other, coarser) = match halved.beside(k, side) {
            Beside::Finer => return,
            Beside::Same(_) if side % 2 == 0 => return,
            Beside::Same(o) => (o as usize, false),
            Beside::Coarser(o) => (o as usize, true),
            Beside::Outside => return self.outer_side(work, &cuts[me], first[me], side),
        };
        let far_side = far(halved, k, halved.cells[other], side);
        let there = |patch| seen_there(halved, far_side, side, patch);
        let placed = |l: Link| placed(halved, l, side);
        let thin = !coarser && (cuts[me].thin || cuts[other].thin);
        if thin {
            let size = halved.extent(k).1;
            let link = |triangle, from, to, patch| Link {
                from: first[me] + u32::from(from),
                to: first[other] + u32::from(to),
                patch,
                far: far_side,
                cell: me as u32,
                side: side as u8,
                triangles: [triangle == 0, triangle == 1],
            };
            let mut links: Vec<Link> = Vec::new();
            for triangle in 0..2 {
                let mut twins: Vec<_> = cuts[other].open(side ^ 1, triangle).collect();
                for (a, patch) in cuts[me].open(side, triangle) {
                    let seen = there(patch);
                    let twin = twins.iter().position(|t| is_same(&t.1, &seen, size));
                    if let Some(twin) = twin {
                        let new = link(triangle, a, twins.swap_remove(twin).0, patch);
                        let known = |l: &&mut Link| (l.from, l.to) == (new.from, new.to);
                        match links.iter_mut().find(known) {
                            Some(l) => {
                                l.patch.add(&new.patch);
                                l.triangles[triangle] = true;
                            }
                            None => links.push(new),
                        }
                        continue;
                    }
                    let solid = cuts[other].sides[side ^ 1][triangle][1];
                    let behind = solid.map(|(b, _)| first[other] + u32::from(b));
                    let part = first[me] + u32::from(a);
                    self.close(work, part, patch, behind, (side, triangle));
                }
                for (b, patch) in twins {
                    let solid = cuts[me].sides[side][triangle][1];
                    let behind = solid.map(|(a, _)| first[me] + u32::from(a));
                    let part = first[other] + u32::from(b);
                    self.close(work, part, patch, behind, (side ^ 1, triangle));
                }
            }
            self.links.extend(links.into_iter().map(placed));
        }
        for medium in usize::from(thin)..1 + usize::from(work.solid) {
            let mut joined: Option<Link> = None;
            for triangle in 0..2 {
                let far = if coarser {
                    triangle_in_coarser(halved, k, side / 2, triangle)
                } else {
                    triangle
                };
                let mine = cuts[me].sides[side][triangle][medium];
                let twin = cuts[other].sides[side ^ 1][far][medium];
                match (mine, twin) {
                    (Some((a, patch)), Some((b, _))) => {
                        let (from, to) = (first[me] + u32::from(a), first[other] + u32::from(b));
                        match &mut joined {
                            Some(l) if l.from == from && l.to == to => {
                                l.patch.add(&patch);
                                l.triangles[triangle] = true;
                            }
                            _ => {
                                let link = Link {
                                    from,
                                    to,
                                    patch,
                                    far: far_side,
                                    cell: me as u32,
                                    side: side as u8,
                                    triangles: [triangle == 0, triangle == 1],
                                };
                                self.links.extend(joined.replace(link).map(placed));
                            }
                        }
                    }
                    // Fluid that ends exactly between two cells. The other
                    // medium is seen in its own turn, with the fluid.
                    (Some((a, patch)), None) if medium == 0 => {
                        let solid = cuts[other].sides[side ^ 1][far][1];
                        let behind = solid.map(|(b, _)| first[other] + u32::from(b));
                        self.close(
                            work,
                            first[me] + u32::from(a),
                            patch,
                            behind,
                            (side, triangle),
                        );
                    }
                    (None, Some((b, patch))) if medium == 0 && !coarser => {
                        let solid = cuts[me].sides[side][triangle][1];
                        let behind = solid.map(|(a, _)| first[me] + u32::from(a));
                        self.close(
                            work,
                            first[other] + u32::from(b),
                            patch,
                            behind,
                            (side ^ 1, far),
                        );
                    }
                    // Both cells see the same wall. Where it runs through the side of the
                    // larger one, a smaller one that has nothing open there only lies
                    // behind it; the wall lies on the side itself where all is open.
                    (None, Some((b, own))) if medium == 0 && is_full(halved, own, other, side) => {
                        // The smaller cell knows the size of the piece.
                        let solid = cuts[me].sides[side][triangle][1];
                        let patch = solid.map(|s| s.1).or(cuts[me].beyond[side][triangle]);
                        if let Some(p) = patch {
                            let behind = solid.map(|(a, _)| first[me] + u32::from(a));
                            self.close(
                                work,
                                first[other] + u32::from(b),
                                there(p).turned(),
                                behind,
                                (side ^ 1, far),
                            );
                        }
                    }
                    _ => {}
                }
            }
            self.links.extend(joined.map(placed));
        }
    }

    /// Ends the fluid at a piece between two cells: on an opening if it lies
    /// in one, else on the wall.
    fn close(
        &mut self,
        work: &Work,
        part: u32,
        patch: Patch,
        behind: Option<u32>,
        (side, triangle): (usize, usize),
    ) {
        let at = patch.centre();
        let reach = patch.size().sqrt();
        let opening = (work.openings.iter()).find(|o| {
            (at - o.through).dot(o.outward).abs() < 1e-6 * reach
                && patch.area.dot(o.outward) > 0.0
                && near_rim(o, at, reach)
        });
        self.ends.push(End {
            part,
            place: opening.map_or_else(
                || Place::Wall(work.walls.nearest(at).face),
                |o| Place::Opening(o.id),
            ),
            patch,
            behind: if opening.is_some() { None } else { behind },
            closes: Some((side as u8, triangle as u8)),
        });
    }

    fn outer_side(&mut self, work: &Work, c: &Cut, first: u32, side: usize) {
        for t in 0..2 {
            let solid = c.sides[side][t][1];
            for (part, patch) in c.open(side, t).chain(solid) {
                let part = first + u32::from(part);
                if work.inside && !work.closed[side] && self.parts[part as usize].fluid {
                    self.outside.push(part);
                }
                self.ends.push(End {
                    part,
                    place: Place::Side(side as u8),
                    patch,
                    behind: None,
                    closes: Some((side as u8, t as u8)),
                });
            }
        }
    }
}

/// The face a piece of wall in a cell of this size lies on. Of a thin wall the other side may
/// be nearer to its middle, so it is looked for from a little inside the fluid; `met`: the
/// face that was met there, for a gap too narrow for that.
fn face_of(walls: &dyn Walls, patch: &Patch, met: Option<u32>, size: f64) -> u32 {
    let at = patch.centre();
    let Some(met) = met else {
        return walls.nearest(at).face;
    };
    let inside = walls.nearest(at - patch.area.normalize_or_zero() * (0.05 * size));
    if inside.distance > 0.0 {
        inside.face
    } else {
        met
    }
}

/// Whether a piece of a triangle of the side of a cell is all of it.
fn is_full(halved: &Halved, patch: Patch, cell: usize, side: usize) -> bool {
    let size = halved.extent(halved.cells[cell]).1;
    let whole = 0.5 * size.element_product() / size[side / 2];
    // A bent cell has its size only nearly.
    let short = if halved.lines.bend.is_some() {
        1e-3
    } else {
        1e-9
    };
    patch.size() > whole * (1.0 - short)
}

/// Cuts those cells after all that a neighbour sees otherwise. Whole cells were not
/// asked at their corners; but a corner in the middle of a side of a larger cell has the
/// mean of the ends, and the skin of a wall may turn at once, so a corner can say more than
/// the middle. What a cell learns its neighbours have to know too, until all agree.
fn recut(
    halved: &Halved,
    (distances, sheets): (&mut Distances, &Sheets),
    mut uncut: Vec<(u32, bool)>,
    cuts: &mut [Cut],
    rims: bool,
) -> Vec<u32> {
    loop {
        let before = uncut.len();
        let differs = |(i, wet): (u32, bool)| {
            distances
                .known_corners(halved.cells[i as usize])
                .any(|c| (c.distance < 0.0) == wet && c.distance != 0.0 || wet && c.before < 0.0)
        };
        let (again, rest): (Vec<_>, Vec<_>) = uncut.into_iter().partition(|c| differs(*c));
        for (i, wet) in again {
            let k = halved.cells[i as usize];
            let (size, seen) = (halved.extent(k).1, Seen::of(k.at));
            let walls = sheets.of(halved, k);
            cuts[i as usize] = cut_with(&distances.corners(k), &walls, size, wet, seen, rims);
        }
        uncut = rest;
        if uncut.len() == before {
            return uncut.into_iter().map(|c| c.0).collect();
        }
    }
}

/// How the neighbour of a cell through a side lies to it.
fn far(halved: &Halved, k: Key, other: Key, side: usize) -> Far {
    let axis = side / 2;
    let lines = &halved.lines;
    let ends = |k: Key| {
        let low = lines.place(axis, k.level, k.at[axis]);
        (low, lines.place(axis, k.level, k.at[axis] + 1))
    };
    let (me, twin) = (ends(k), ends(other));
    let step = if side % 2 == 0 {
        twin.1 - me.0
    } else {
        twin.0 - me.1
    };
    if step.abs() < 1e-9 * (me.1 - me.0) {
        Far::Here
    } else if lines.bend.is_some() {
        Far::Turn
    } else {
        Far::Step(DVec3::AXES[axis] * step)
    }
}

/// A piece of the side of a cell where its neighbour sees it.
fn seen_there(halved: &Halved, far: Far, side: usize, patch: Patch) -> Patch {
    match (far, &halved.lines.bend) {
        (Far::Step(by), _) => Patch::flat(patch.area, patch.centre() + by),
        (Far::Turn, Some(b)) => b.across(patch, side % 2 == 0),
        _ => patch,
    }
}

/// A link found from the low angle of a ring, turned round: the first part is the
/// one at the high angle.
fn placed(halved: &Halved, l: Link, side: usize) -> Link {
    if l.far != Far::Turn || side % 2 == 1 {
        return l;
    }
    Link {
        from: l.to,
        to: l.from,
        patch: seen_there(halved, l.far, side, l.patch).turned(),
        ..l
    }
}

/// The triangle of the side of a twice as large neighbour in which a triangle
/// of a small cell lies.
fn triangle_in_coarser(halved: &Halved, k: Key, axis: usize, triangle: usize) -> usize {
    let u = usize::from(axis == 0);
    let v = 3 - axis - u;
    let keep = halved.lines.keep;
    if keep[u] || keep[v] {
        return triangle;
    }
    // Whether the small cell lies far from where the diagonal of the large one starts.
    // There it looks the other way, for the numbers of its own lines count.
    let Seen(large) = Seen::of(k.at.map(|a| a / 2));
    let far = |a: usize| (k.at[a] % 2 == 1) != large[a];
    match (far(u), far(v)) {
        (true, false) => 0,
        (false, true) => 1,
        (false, false) => triangle,
        (true, true) => 1 - triangle,
    }
}

/// Whether a point, put onto the plane of the opening, lies in it or within
/// `reach` of its rim.
fn near_rim(o: &Opening, p: DVec3, reach: f64) -> bool {
    let p = p - o.outward * (p - o.through).dot(o.outward);
    let x = o.outward.any_orthonormal_vector();
    let y = o.outward.cross(x);
    let mut inside = false;
    for rim in &o.rim {
        for (i, a) in rim.iter().enumerate() {
            let b = rim[(i + 1) % rim.len()];
            let along = b - *a;
            let t = ((p - *a).dot(along) / along.length_squared().max(1e-300)).clamp(0.0, 1.0);
            if (*a + along * t - p).length() <= reach {
                return true;
            }
            let (ay, by) = ((*a - p).dot(y), (b - p).dot(y));
            if (ay > 0.0) != (by > 0.0) {
                let (ax, bx) = ((*a - p).dot(x), (b - p).dot(x));
                if ax + (bx - ax) * ay / (ay - by) > 0.0 {
                    inside = !inside;
                }
            }
        }
    }
    inside
}
