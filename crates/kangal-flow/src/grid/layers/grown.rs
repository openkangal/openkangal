// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat cells of the columns as cells of the mesh: their volumes, what they share with
//! each other and with the cubes, and where they end.

use super::super::assemble::NONE;
use super::super::links::Linked;
use super::super::polyhedron::Patch;
use super::columns::{patch, ring, Behind, Columns, Shape, FLAT};
use crate::mesh::{Bound, Face, Flat, Mesh};
use crate::Place;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// A side of a column that looks back by more than this turns its cells over: the cosine.
const BACK: f64 = -0.1;
/// An area that is less than this part of what its pieces have together is none.
const NOTHING: f64 = 1e-10;

/// Which cells the pieces belong to.
pub(super) struct Owners<'a> {
    /// The column of each piece, and the cube above it.
    pub column: &'a [u32],
    pub core: &'a [u32],
    /// How many layers the lowest cell of each column holds; `None`: all of the column is a
    /// part of the cubes above.
    pub lowest: &'a [Option<usize>],
}

/// The flat cells, with the parts of columns that belong to the cubes above.
pub(super) struct Grown {
    /// The number of the first; those before are cubes.
    first: usize,
    /// Volume, and volume times middle.
    pub volume: Vec<f64>,
    moment: Vec<DVec3>,
    across: Vec<DVec3>,
    /// The column of each cell, and the cells of each column.
    column: Vec<u32>,
    columns: Vec<[u32; 2]>,
    /// Between two cells, the lower number first, towards the second.
    faces: BTreeMap<(u32, u32), Patch>,
    /// Those that lead to the other end of a flow that repeats, this far away.
    around: Vec<(u32, u32, Patch, DVec3)>,
    bounds: BTreeMap<(u32, Place), Vec<Patch>>,
    /// What the cubes get: volume, and volume times middle.
    given: BTreeMap<u32, (f64, DVec3)>,
}

impl Grown {
    /// `first`: how many cubes there are.
    pub fn new(
        columns: &Columns,
        linked: &Linked,
        shapes: &[Shape],
        own: &Owners,
        levels: &[f64],
        first: usize,
    ) -> Grown {
        let layers = levels.len() - 1;
        let mut out = Grown {
            first,
            volume: Vec::new(),
            moment: Vec::new(),
            across: Vec::new(),
            column: Vec::new(),
            columns: Vec::new(),
            faces: BTreeMap::new(),
            around: Vec::new(),
            bounds: BTreeMap::new(),
            given: BTreeMap::new(),
        };
        // The number of the lowest cell of each column.
        let mut base = vec![NONE; own.lowest.len()];
        for (c, low) in own.lowest.iter().enumerate() {
            let Some(low) = low else { continue };
            let from = (first + out.column.len()) as u32;
            base[c] = from;
            let count = layers + 1 - low;
            out.column.resize(out.column.len() + count, c as u32);
            out.columns.push([from, from + count as u32]);
        }
        let n = out.column.len();
        out.volume = vec![0.0; n];
        out.moment = vec![DVec3::ZERO; n];
        // The cell that has this layer of a piece.
        let cell = |piece: usize, layer: usize| {
            let c = own.column[piece] as usize;
            match own.lowest[c] {
                Some(low) => base[c] + (layer + 1).saturating_sub(low) as u32,
                None => own.core[piece],
            }
        };
        // The loops at the lower and the upper side of each cell.
        let mut sides = vec![[DVec3::ZERO; 2]; n];
        for (i, shape) in shapes.iter().enumerate() {
            let piece = &columns.pieces[i];
            let place = linked.ends[piece.end as usize].place;
            out.bound(cell(i, 0), place, shape.loops[0]);
            for (k, (volume, moment)) in shape.cells.iter().enumerate() {
                let me = cell(i, k);
                match (me as usize).checked_sub(first) {
                    Some(at) => {
                        out.volume[at] += volume;
                        out.moment[at] += *moment;
                        if k == 0 || cell(i, k - 1) != me {
                            sides[at][0] += shape.loops[k].area;
                        }
                        if k + 1 == layers || cell(i, k + 1) != me {
                            sides[at][1] += shape.loops[k + 1].area;
                        }
                    }
                    None => {
                        let given = out.given.entry(me).or_default();
                        given.0 += volume;
                        given.1 += *moment;
                    }
                }
                let above = if k + 1 == layers {
                    own.core[i]
                } else {
                    cell(i, k + 1)
                };
                // The loops look at the wall.
                out.face(me, above, shape.loops[k + 1].turned());
            }
            for ((a, b), behind) in ring(&piece.rim).zip(&piece.behind) {
                // Each side between two is looked at once.
                let is_twin = match behind {
                    Behind::Nothing => true,
                    Behind::Piece(other) => *other as usize <= i,
                    Behind::Around(_, by) => by.element_sum() > 0.0,
                    Behind::Side(_) => false,
                };
                if is_twin {
                    continue;
                }
                for k in 0..layers {
                    let (low, high) = (levels[k], levels[k + 1]);
                    let side = patch(&[
                        columns.corner(a, high),
                        columns.corner(b, high),
                        columns.corner(b, low),
                        columns.corner(a, low),
                    ]);
                    let me = cell(i, k);
                    match *behind {
                        Behind::Piece(other) => out.face(me, cell(other as usize, k), side),
                        Behind::Side(s) => out.bound(me, Place::Side(s), side),
                        Behind::Around(other, by) => {
                            if side.size() > NOTHING * side.sizes() {
                                out.around.push((me, cell(other as usize, k), side, by));
                            }
                        }
                        Behind::Nothing => {}
                    }
                }
            }
        }
        out.across = (sides.iter().zip(&out.volume))
            .map(|([low, high], volume)| {
                let way = (*low + *high) * -0.5;
                way * (volume / way.length_squared().max(f64::MIN_POSITIVE))
            })
            .collect();
        out
    }

    fn face(&mut self, from: u32, to: u32, patch: Patch) {
        if from == to || patch.sizes() == 0.0 {
            return;
        }
        if from < to {
            self.faces.entry((from, to)).or_default().add(&patch);
        } else {
            let patch = patch.turned();
            self.faces.entry((to, from)).or_default().add(&patch);
        }
    }

    fn bound(&mut self, cell: u32, place: Place, patch: Patch) {
        if patch.size() <= NOTHING * patch.sizes() {
            return;
        }
        let list = self.bounds.entry((cell, place)).or_default();
        let unit = patch.area.normalize();
        match list
            .iter_mut()
            .find(|p| p.area.normalize().dot(unit) > FLAT)
        {
            Some(p) => p.add(&patch),
            None => list.push(patch),
        }
    }

    fn middle(&self, cubes: &[DVec3], cell: u32) -> DVec3 {
        match (cell as usize).checked_sub(self.first) {
            Some(i) => self.moment[i] / self.volume[i],
            None => cubes[cell as usize],
        }
    }

    /// The columns with a cell that has no volume or lies behind one of its own sides;
    /// `cubes`: the middles of those.
    pub fn turned_over(&self, cubes: &[DVec3]) -> BTreeSet<u32> {
        let good = |v: &f64| *v > 0.0 && v.is_finite();
        let mut out: BTreeSet<u32> = (self.volume.iter().zip(&self.column))
            .filter(|(v, _)| !good(v))
            .map(|(_, c)| *c)
            .collect();
        let of = |cell: u32| {
            let i = (cell as usize).checked_sub(self.first)?;
            Some((self.column[i], self.volume[i]))
        };
        for ((a, b), patch) in &self.faces {
            let columns = [of(*a), of(*b)];
            if (columns.iter().flatten()).any(|(c, _)| out.contains(c)) {
                continue;
            }
            let step = self.middle(cubes, *b) - self.middle(cubes, *a);
            let ahead = step.dot(patch.area);
            let whole = step.length() * patch.area.length();
            let own = match columns {
                [Some(a), Some(b)] if a.0 == b.0 => (ahead <= 0.0).then_some(a.0),
                // Most sides are hardly any beside the length of the cells: only one that
                // clearly looks back counts.
                _ if ahead >= BACK * whole || patch.size() < 0.1 * patch.sizes() => None,
                [Some(a), Some(b)] => Some(if a.1 < b.1 { a.0 } else { b.0 }),
                [a, b] => a.or(b).map(|c| c.0),
            };
            out.extend(own);
        }
        out
    }

    pub fn put_into(self, mesh: &mut Mesh) {
        // Cubes that got a part of a column have their middle elsewhere now.
        let mut moved: BTreeMap<u32, DVec3> = BTreeMap::new();
        for (cell, (volume, moment)) in &self.given {
            let i = *cell as usize;
            let before = mesh.centre[i];
            let all = mesh.volume[i] + volume;
            mesh.centre[i] = (before * mesh.volume[i] + *moment) / all;
            mesh.volume[i] = all;
            moved.insert(*cell, mesh.centre[i] - before);
        }
        if !moved.is_empty() {
            let by = |cell: u32| moved.get(&cell).copied().unwrap_or(DVec3::ZERO);
            for f in &mut mesh.faces {
                f.start -= by(f.from);
                f.end -= by(f.to);
            }
            for b in &mut mesh.bounds {
                b.offset -= by(b.cell);
            }
        }
        mesh.volume.extend_from_slice(&self.volume);
        let middles = self.moment.iter().zip(&self.volume).map(|(m, v)| *m / *v);
        mesh.centre.extend(middles);
        mesh.fluid = mesh.volume.len();
        for ((from, to), patch) in &self.faces {
            if patch.size() <= NOTHING * patch.sizes() {
                continue;
            }
            let at = patch.centre();
            mesh.faces.push(Face {
                from: *from,
                to: *to,
                area: patch.area,
                start: at - mesh.centre[*from as usize],
                end: at - mesh.centre[*to as usize],
            });
        }
        for (from, to, patch, by) in &self.around {
            let at = patch.centre();
            mesh.faces.push(Face {
                from: *from,
                to: *to,
                area: patch.area,
                start: at - mesh.centre[*from as usize],
                end: at + *by - mesh.centre[*to as usize],
            });
        }
        for ((cell, place), list) in &self.bounds {
            for patch in list {
                mesh.bounds.push(Bound {
                    cell: *cell,
                    place: *place,
                    area: patch.area,
                    offset: patch.centre() - mesh.centre[*cell as usize],
                });
            }
        }
        mesh.flat = Flat {
            first: self.first,
            across: self.across,
            columns: self.columns,
        };
    }
}
