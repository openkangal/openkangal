// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two shifted grids of cubes, the corners of one the centres of the other,
//! and the tetrahedra between them: twelve for every cube, all alike. The
//! skin cuts their edges; a corner that a cut comes too near to is moved
//! onto it (Labelle, "Tetrahedral mesh generation with good dihedral angles
//! using point lattices", UCB/EECS-2007-104, chapter 3).
//!
//! Design: `docs/design/mesh-in-any-case.md`.

use crate::{HashMap, MeshError, MeshOptions};
use glam::DVec3;
use kangal_field::TET_EDGES;
use kangal_voxel::threads;

/// A cut nearer to a corner than this part of a long edge, or of a short one,
/// moves the corner. With these no element can have an angle between its
/// sides below 9.3 or above 161.6 degrees.
const NEAR_LONG: f64 = 0.24999;
const NEAR_SHORT: f64 = 0.41189;
/// Halvings of an edge until its cut is known to a millionth.
const HALVINGS: usize = 21;
/// Points in a piece of work.
const PIECE: usize = 1024;

/// What is inside.
pub(super) trait Level: Sync {
    /// 1 inside, -1 outside, 0 within `tiny` of the skin.
    fn sign(&self, p: DVec3, tiny: f64) -> i8;
}

/// `n` cubes of side `h` along each axis, from `low`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lattice {
    pub low: DVec3,
    pub h: f64,
    pub n: [usize; 3],
}

impl Lattice {
    /// Around the box from `low` to `high`, its middle in the middle of it.
    pub fn around(low: DVec3, high: DVec3, h: f64) -> Lattice {
        let n = (high - low).to_array().map(|x| (x / h).ceil() as usize + 3);
        let half = DVec3::from(n.map(|n| n as f64)) * (h / 2.0);
        Lattice {
            low: (low + high) / 2.0 - half,
            h,
            n,
        }
    }

    fn corners(&self) -> usize {
        self.n.iter().map(|n| n + 1).product()
    }

    pub fn points(&self) -> usize {
        self.corners() + self.n.iter().product::<usize>()
    }

    fn corner(&self, [i, j, k]: [usize; 3]) -> u32 {
        (i + (self.n[0] + 1) * (j + (self.n[1] + 1) * k)) as u32
    }

    fn centre(&self, [i, j, k]: [usize; 3]) -> u32 {
        (self.corners() + i + self.n[0] * (j + self.n[1] * k)) as u32
    }

    /// The place of a point in half steps: all even for a corner, all odd for
    /// the centre of a cube.
    pub fn steps(&self, id: u32) -> [usize; 3] {
        let id = id as usize;
        let apart = |i: usize, a: usize, b: usize| [i % a, i / a % b, i / a / b];
        match id.checked_sub(self.corners()) {
            None => apart(id, self.n[0] + 1, self.n[1] + 1).map(|x| 2 * x),
            Some(c) => apart(c, self.n[0], self.n[1]).map(|x| 2 * x + 1),
        }
    }

    pub fn place(&self, id: u32) -> DVec3 {
        self.low + DVec3::from(self.steps(id).map(|x| x as f64)) * (self.h / 2.0)
    }

    /// Every tetrahedron: a pair of neighbouring centres and an edge of the
    /// square between them.
    pub fn tets(&self, mut each: impl FnMut([u32; 4])) {
        for axis in 0..3 {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut last = self.n;
            last[axis] -= 1;
            for k in 0..last[2] {
                for j in 0..last[1] {
                    for i in 0..last[0] {
                        let here = [i, j, k];
                        let mut next = here;
                        next[axis] += 1;
                        let square = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[p, q]| {
                            let mut c = next;
                            c[a] += p;
                            c[b] += q;
                            self.corner(c)
                        });
                        let (m, n) = (self.centre(here), self.centre(next));
                        for s in 0..4 {
                            each([m, n, square[s], square[(s + 1) % 4]]);
                        }
                    }
                }
            }
        }
    }
}

/// Where the skin crosses an edge of the lattice.
struct Cut {
    ends: [u32; 2],
    at: DVec3,
    gone: bool,
}

/// The lattice with its cuts.
pub(super) struct Cutting {
    pub lattice: Lattice,
    pub signs: Vec<i8>,
    /// The points that were moved onto the skin.
    moved: HashMap<u32, DVec3>,
    cuts: Vec<Cut>,
    of: HashMap<(u32, u32), u32>,
}

/// The edge between two points, whichever comes first.
fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

impl Cutting {
    pub fn new(
        level: &impl Level,
        lattice: Lattice,
        opts: &MeshOptions,
    ) -> Result<Cutting, MeshError> {
        let tiny = 1e-9 * lattice.h;
        let mut signs = vec![0i8; lattice.points()];
        // In parts, so that Cancel is heard.
        for (part, own) in signs.chunks_mut(64 * PIECE).enumerate() {
            opts.check_stop()?;
            let from = part * 64 * PIECE;
            threads::pieces(own, PIECE, |n, piece| {
                for (i, s) in piece.iter_mut().enumerate() {
                    let id = (from + n * PIECE + i) as u32;
                    *s = level.sign(lattice.place(id), tiny);
                }
            });
        }
        let mut out = Cutting {
            lattice,
            signs,
            moved: HashMap::default(),
            cuts: Vec::new(),
            of: HashMap::default(),
        };
        out.cut(level, opts)?;
        out.warp();
        Ok(out)
    }

    /// Finds the place on every edge with one end inside and one outside.
    fn cut(&mut self, level: &impl Level, opts: &MeshOptions) -> Result<(), MeshError> {
        let (signs, of) = (&self.signs, &mut self.of);
        let mut edges: Vec<[u32; 2]> = Vec::new();
        self.lattice.tets(|t| {
            let own = t.map(|v| signs[v as usize]);
            if own.iter().all(|s| *s >= 0) || own.iter().all(|s| *s <= 0) {
                return;
            }
            for (i, j) in TET_EDGES {
                if own[i] * own[j] < 0 {
                    of.entry(key(t[i], t[j])).or_insert_with(|| {
                        edges.push([t[i].min(t[j]), t[i].max(t[j])]);
                        edges.len() as u32 - 1
                    });
                }
            }
        });
        for part in edges.chunks(16 * PIECE) {
            opts.check_stop()?;
            let found = kangal_geom::parallel::map(part.len().div_ceil(PIECE), |n| {
                let own = &part[n * PIECE..((n + 1) * PIECE).min(part.len())];
                own.iter()
                    .map(|e| self.crossing(level, *e))
                    .collect::<Vec<_>>()
            });
            let found = found.into_iter().flatten();
            self.cuts.extend(part.iter().zip(found).map(|(e, at)| Cut {
                ends: *e,
                at,
                gone: false,
            }));
        }
        Ok(())
    }

    fn crossing(&self, level: &impl Level, [a, b]: [u32; 2]) -> DVec3 {
        let (from, to) = (self.lattice.place(a), self.lattice.place(b));
        let side = self.signs[a as usize];
        let (mut near, mut far) = (0.0, 1.0);
        for _ in 0..HALVINGS {
            let middle = 0.5 * (near + far);
            match level.sign(from.lerp(to, middle), 1e-9 * self.lattice.h) {
                0 => return from.lerp(to, middle),
                s if s == side => near = middle,
                _ => far = middle,
            }
        }
        from.lerp(to, 0.5 * (near + far))
    }

    /// Moves the points with a cut too near onto the nearest of them, which takes
    /// all their cuts away.
    fn warp(&mut self) {
        let mut at: Vec<(u32, u32)> = Vec::with_capacity(2 * self.cuts.len());
        for (c, cut) in self.cuts.iter().enumerate() {
            at.extend(cut.ends.map(|v| (v, c as u32)));
        }
        at.sort_unstable();
        for own in at.chunk_by(|a, b| a.0 == b.0) {
            let v = own[0].0;
            let here = self.lattice.place(v);
            let mut best: Option<(f64, DVec3)> = None;
            for &(_, c) in own {
                let cut = &self.cuts[c as usize];
                if cut.gone {
                    continue;
                }
                let [a, b] = cut.ends;
                let length = self.lattice.place(a).distance(self.lattice.place(b));
                let near = if self.is_long(a, b) {
                    NEAR_LONG
                } else {
                    NEAR_SHORT
                };
                let d = cut.at.distance(here);
                if d < near * length && best.is_none_or(|b| d < b.0) {
                    best = Some((d, cut.at));
                }
            }
            if let Some((_, to)) = best {
                self.moved.insert(v, to);
                self.signs[v as usize] = 0;
                for &(_, c) in own {
                    self.cuts[c as usize].gone = true;
                }
            }
        }
    }

    /// Does the edge run along an axis, from corner to corner or from centre to
    /// centre? The others run from a corner to a centre.
    pub fn is_long(&self, a: u32, b: u32) -> bool {
        let first = self.lattice.corners() as u32;
        (a < first) == (b < first)
    }

    /// The number of the cut between `a` and `b`, counted after the points.
    pub fn between(&self, a: u32, b: u32) -> u32 {
        self.lattice.points() as u32 + self.of[&key(a, b)]
    }

    /// The place of a point or cut.
    pub fn place(&self, id: u32) -> DVec3 {
        match (id as usize).checked_sub(self.lattice.points()) {
            Some(cut) => self.cuts[cut].at,
            None => (self.moved.get(&id).copied()).unwrap_or_else(|| self.lattice.place(id)),
        }
    }
}
