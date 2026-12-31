// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field on the far sides of a cell, told from that on the near ones: the
//! same but for the phase. The two meshes need not be alike. What an edge or a
//! triangle of the far side has is read off the near side, as
//! `kangal_field::edge` lays a known field on them; where the meshes are
//! alike that is the same number. The two of a triangle come from the curl
//! alone: so a gradient on the near side is one on the far side. Read off the
//! field itself, meshes that do not meet gave gradients a curl, and those waves
//! that are none stood beside the true ones.

use super::Cell;
use crate::matrices::GONE;
use crate::pattern::pattern;
use crate::waves::Waves;
use crate::WaveError;
use faer::c64;
use kangal_field::edge::{triangle_functions, EdgeOrder, FlatTriangle, MOST_ON_FACE};
use kangal_field::tet::TRIANGLE;
use kangal_field::vec3::{dot, sub, V3};
use kangal_field::TET_FACES;
use kangal_linsolve::Csr;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Points and weights on 0 to 1, right up to the fifth power.
const LINE: [(f64, f64); 3] = [
    (0.112_701_665_379_258_31, 5.0 / 18.0),
    (0.5, 4.0 / 9.0),
    (0.887_298_334_620_741_7, 5.0 / 18.0),
];
/// Two places nearer than this part of the cell are one.
const SAME: f64 = 1e-6;
/// Parts of a function smaller than this come from rounding.
const NONE: f64 = 1e-9;

/// Steps of the cell along its first and its second side.
type Steps = [i8; 2];
/// Unknowns of the near sides with what each counts for, for the value and
/// for the gradient of an edge, or for both values of a face.
type Read = BTreeMap<(usize, Steps), [f64; 2]>;

/// A triangle on the outside of the cell.
#[derive(Clone, Debug)]
pub(super) struct Outer {
    pub nodes: [u32; 3],
    pub corners: [V3; 3],
    pub flat: FlatTriangle,
    /// Its functions in the space.
    pub ids: [usize; MOST_ON_FACE],
}

/// All triangles at which the space for waves ends, with the element.
pub(super) fn outside(waves: &Waves) -> Result<Vec<(Outer, usize)>, WaveError> {
    let mut at: HashMap<[u32; 3], Option<([u32; 3], usize)>> = HashMap::new();
    for (t, v) in waves.surfaces.tets.iter().enumerate() {
        for f in TET_FACES {
            let nodes = f.map(|i| v[i]);
            let key = crate::surfaces::rising(nodes);
            // One seen twice is inside.
            at.entry(key)
                .and_modify(|e| *e = None)
                .or_insert(Some((nodes, t)));
        }
    }
    let mut all: Vec<_> = at.into_values().flatten().collect();
    all.sort_unstable();
    let bad = || WaveError::BadMesh("a face on the outside has no area".into());
    let made = |(nodes, t): ([u32; 3], usize)| -> Result<(Outer, usize), WaveError> {
        let corners = nodes.map(|v| waves.model.mesh.nodes[v as usize]);
        let own = Outer {
            nodes,
            corners,
            flat: FlatTriangle::of(corners).ok_or_else(bad)?,
            ids: waves.system.space.of_face(nodes).ok_or_else(bad)?,
        };
        Ok((own, t))
    };
    all.into_iter().map(made).collect()
}

/// A near side: 0 stands across X, 1 across Y.
struct Near {
    axis: usize,
    all: Vec<Outer>,
    /// Which of them reach into each piece of a grid over the side.
    low: [f64; 2],
    step: [f64; 2],
    count: [usize; 2],
    bins: Vec<Vec<u32>>,
}

/// The two numbers of a place on a side across `axis`.
fn flat_place(axis: usize, p: V3) -> [f64; 2] {
    [p[1 - axis], p[2]]
}

impl Outer {
    /// The three coordinates of a place in the plane of the triangle.
    fn bary(&self, p: V3) -> V3 {
        [0, 1, 2].map(|i| {
            let other = self.corners[(i + 1) % 3];
            dot(self.flat.gradient[i], sub(p, other))
        })
    }
}

impl Near {
    fn new(axis: usize, all: Vec<Outer>) -> Near {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in all.iter().flat_map(|t| &t.corners) {
            for (k, v) in flat_place(axis, *p).into_iter().enumerate() {
                low[k] = low[k].min(v);
                high[k] = high[k].max(v);
            }
        }
        let along = ((all.len() as f64 / 2.0).sqrt().ceil() as usize).max(1);
        let count = [along; 2];
        let step = [0, 1].map(|k| ((high[k] - low[k]) / along as f64).max(f64::MIN_POSITIVE));
        let mut out = Near {
            axis,
            all: Vec::new(),
            low,
            step,
            count,
            bins: vec![Vec::new(); along * along],
        };
        for (i, t) in all.iter().enumerate() {
            let own = t.corners.map(|p| flat_place(axis, p));
            for b in out.around(&own) {
                out.bins[b].push(i as u32);
            }
        }
        out.all = all;
        out
    }

    /// The pieces of the grid the box around some places reaches into.
    fn around(&self, places: &[[f64; 2]]) -> Vec<usize> {
        let range = |k: usize| {
            let of = |v: f64| {
                let own = (v - self.low[k]) / self.step[k];
                own.clamp(0.0, self.count[k] as f64 - 1.0) as usize
            };
            let all = places.iter().map(|p| p[k]);
            let (from, to) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                (a.min(v), b.max(v))
            });
            let little = SAME * self.step[k];
            of(from - little)..=of(to + little)
        };
        let (first, second) = (range(0), range(1));
        second
            .flat_map(|j| first.clone().map(move |i| (i, j)))
            .map(|(i, j)| i + self.count[0] * j)
            .collect()
    }

    fn candidates(&self, places: &[V3]) -> Vec<u32> {
        let own: Vec<_> = places.iter().map(|p| flat_place(self.axis, *p)).collect();
        let mut out: Vec<u32> = (self.around(&own).into_iter())
            .flat_map(|b| self.bins[b].iter().copied())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The triangle a place is in, and where.
    fn find(&self, p: V3) -> Option<(&Outer, V3)> {
        let least = |l: &V3| l.iter().fold(f64::INFINITY, |m, v| m.min(*v));
        let all = self.candidates(&[p]).into_iter().map(|i| {
            let t = &self.all[i as usize];
            (t, t.bary(p))
        });
        all.max_by(|a, b| least(&a.1).total_cmp(&least(&b.1)))
            .filter(|(_, l)| least(l) > -1e3 * SAME)
    }

    /// The triangles a straight way goes through, each with the part of it
    /// inside; `None` when some of it is in none.
    fn pieces(&self, a: V3, b: V3) -> Option<Vec<(&Outer, [f64; 2])>> {
        let mut parts: Vec<(&Outer, [f64; 2])> = Vec::new();
        for i in self.candidates(&[a, b]) {
            let t = &self.all[i as usize];
            let (from, to) = (t.bary(a), t.bary(b));
            let (mut lo, mut hi) = (0.0f64, 1.0f64);
            for k in 0..3 {
                let (own, change) = (from[k] + SAME, to[k] - from[k]);
                if change.abs() < 1e-12 {
                    if own < 0.0 {
                        hi = -1.0;
                    }
                } else if change > 0.0 {
                    lo = lo.max(-own / change);
                } else {
                    hi = hi.min(-own / change);
                }
            }
            if hi > lo {
                parts.push((t, [lo, hi]));
            }
        }
        let mut out = Vec::new();
        let mut at = 0.0;
        while at < 1.0 - 10.0 * SAME {
            let there = parts.iter().filter(|(_, r)| r[0] <= at + 10.0 * SAME);
            let (t, r) = there.max_by(|a, b| a.1[1].total_cmp(&b.1[1]))?;
            if r[1] <= at + SAME {
                return None;
            }
            // The last piece ends where the way does.
            let to = if r[1] > 1.0 - 10.0 * SAME { 1.0 } else { r[1] };
            out.push((*t, [at, to]));
            at = to;
        }
        Some(out)
    }
}

/// Which side of the cell something is on.
#[derive(Clone, Copy, PartialEq)]
enum Far {
    /// The far one across X.
    X,
    /// That across Y.
    Y,
}

struct Reader<'a> {
    cell: &'a Cell,
    order: EdgeOrder,
    /// Across X and across Y.
    near: [Near; 2],
}

fn mismatch() -> WaveError {
    let why = "what stands at one side of the cell is not there at the other, so the pattern does \
               not go on";
    WaveError::BadMesh(why.into())
}

impl Reader<'_> {
    /// How many cells to go back along X so that `p`, seen from the near side
    /// across Y, lies in the cell.
    fn turned(&self, x: f64) -> f64 {
        ((x - self.cell.low[0]) / self.cell.sides[0]).floor()
    }

    /// The place on a near side with the same field but for the phase, for
    /// places about `middle`.
    fn image(&self, far: Far, middle: V3) -> (V3, Steps) {
        match far {
            Far::X => ([-self.cell.sides[0], 0.0, 0.0], [1, 0]),
            Far::Y => {
                let n = self.turned(middle[0] - self.cell.shift);
                let along = -self.cell.shift - n * self.cell.sides[0];
                ([along, -self.cell.sides[1], 0.0], [n as i8, 1])
            }
        }
    }

    /// The parts of a way that go to different cells.
    fn cuts(&self, far: Far, a: V3, b: V3) -> Vec<f64> {
        let mut out = vec![0.0, 1.0];
        let across = b[0] - a[0];
        if far == Far::Y && across.abs() > SAME * self.cell.sides[0] {
            let seam = self.cell.low[0] + self.cell.shift;
            let at = (seam - a[0]) / across;
            if at > SAME && at < 1.0 - SAME {
                out.insert(1, at);
            }
        }
        out
    }

    fn near(&self, far: Far) -> &Near {
        &self.near[usize::from(far == Far::Y)]
    }

    /// What the edge from `a` to `b` has: its value, and its gradient's.
    fn edge(&self, far: Far, a: V3, b: V3) -> Result<Read, WaveError> {
        let at = |s: f64| [0, 1, 2].map(|k| a[k] + s * (b[k] - a[k]));
        let way = sub(b, a);
        let mut out = Read::new();
        for w in self.cuts(far, a, b).windows(2) {
            let (move_by, steps) = self.image(far, at(0.5 * (w[0] + w[1])));
            let there = |s: f64| {
                let p = at(s);
                [0, 1, 2].map(|k| p[k] + move_by[k])
            };
            let near = self.near(far);
            let pieces = near.pieces(there(w[0]), there(w[1])).ok_or_else(mismatch)?;
            for (t, [from, to]) in pieces {
                let part = (to - from) * (w[1] - w[0]);
                for (g, weight) in LINE {
                    let s = w[0] + (w[1] - w[0]) * (from + g * (to - from));
                    let f = triangle_functions(self.order, t.nodes, &t.flat, &t.bary(there(s)));
                    for (id, v) in t.ids.iter().zip(f.value).take(self.order.on_face()) {
                        let own = weight * part * dot(v, way);
                        let to = out.entry((*id, steps)).or_default();
                        to[0] += own;
                        to[1] += 3.0 * (1.0 - 2.0 * s) * own;
                    }
                }
            }
        }
        out.retain(|_, v| v.iter().any(|v| v.abs() > NONE));
        Ok(out)
    }

    /// What the face of a triangle has beside its edges: the two values with
    /// the least square of what is left of the curl. The edges give an even
    /// curl, the two of the face none on the whole, so the edges do not count.
    fn face(&self, far: Far, t: &Outer) -> Result<Read, WaveError> {
        let mut m = [[0.0; 2]; 2];
        let mut side = Read::new();
        for (l, w) in split(2) {
            let g = triangle_functions(self.order, t.nodes, &t.flat, &l);
            let p = [0, 1, 2].map(|k| (0..3).map(|c| l[c] * t.corners[c][k]).sum::<f64>());
            for i in 0..2 {
                for j in 0..2 {
                    m[i][j] += w * g.curl[3 + i] * g.curl[3 + j];
                }
            }
            let (move_by, steps) = self.image(far, p);
            let there = [0, 1, 2].map(|k| p[k] + move_by[k]);
            let (near, l) = self.near(far).find(there).ok_or_else(mismatch)?;
            let f = triangle_functions(self.order, near.nodes, &near.flat, &l);
            // Both look out of the cell, so one way about is the other's back.
            let same = dot(t.flat.normal, near.flat.normal);
            // The gradients, which come last, have no curl.
            for (id, v) in near.ids.iter().zip(f.curl).take(5) {
                let to = side.entry((*id, steps)).or_default();
                for i in 0..2 {
                    to[i] += w * g.curl[3 + i] * v * same;
                }
            }
        }
        let whole = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        for v in side.values_mut() {
            let [a, b] = *v;
            *v = [
                (m[1][1] * a - m[0][1] * b) / whole,
                (m[0][0] * b - m[1][0] * a) / whole,
            ];
        }
        side.retain(|_, v| v.iter().any(|v| v.abs() > NONE));
        Ok(side)
    }
}

/// Points of a triangle cut into 4 pieces `times` over.
pub(super) fn split(times: usize) -> Vec<(V3, f64)> {
    let mut all = vec![[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]];
    for _ in 0..times {
        let four = |c: &[V3; 3]| {
            let middle = |i: usize, j: usize| [0, 1, 2].map(|k| 0.5 * (c[i][k] + c[j][k]));
            let (ab, bc, ca) = (middle(0, 1), middle(1, 2), middle(2, 0));
            [[c[0], ab, ca], [ab, c[1], bc], [ca, bc, c[2]], [ab, bc, ca]]
        };
        all = all.iter().flat_map(four).collect();
    }
    let part = 1.0 / all.len() as f64;
    let points = all.iter().flat_map(|c| {
        TRIANGLE.iter().map(move |(l, w)| {
            let at = [0, 1, 2].map(|k| (0..3).map(|i| l[i] * c[i][k]).sum());
            (at, w * part)
        })
    });
    points.collect()
}

/// Every unknown as a sum of those that are left.
pub(super) struct Twins {
    /// How many are left.
    pub count: usize,
    /// Of each unknown where its parts begin.
    start: Vec<usize>,
    parts: Vec<(u32, Steps, f64)>,
}

impl Twins {
    pub fn new(waves: &Waves, cell: &Cell, outside: &[(Outer, usize)]) -> Result<Twins, WaveError> {
        let (system, mesh) = (&waves.system, waves.model.mesh);
        let little = SAME * cell.sides[0].max(cell.sides[1]);
        let on = |axis: usize, at: f64| -> Vec<Outer> {
            let there = |t: &Outer| t.corners.iter().all(|p| (p[axis] - at).abs() < little);
            let all = outside.iter().map(|(t, _)| t);
            all.filter(|t| there(*t)).cloned().collect()
        };
        let low = [0, 1].map(|k| on(k, cell.low[k]));
        let high = [0, 1].map(|k| on(k, cell.low[k] + cell.sides[k]));
        let area = |all: &[Outer]| all.iter().map(|t| t.flat.area).sum::<f64>();
        for k in 0..2 {
            let (a, b) = (area(&low[k]), area(&high[k]));
            if !(a > 0.0) || (a - b).abs() > 1e-5 * a {
                return Err(mismatch());
            }
        }
        let [across_x, across_y] = low;
        let reader = Reader {
            cell,
            order: system.space.order,
            near: [Near::new(0, across_x), Near::new(1, across_y)],
        };
        // Of every unknown of a far side what it is made of.
        let mut made: HashMap<u32, Vec<(u32, Steps, f64)>> = HashMap::new();
        let mut keep = |id: usize, read: &Read, which: usize| {
            let there = read.iter().filter_map(|((from, steps), v)| {
                let place = system.place[*from];
                (place != GONE && v[which].abs() > NONE).then_some((place, *steps, v[which]))
            });
            let own = system.place[id];
            if own != GONE {
                made.entry(own).or_insert_with(|| there.collect());
            }
        };
        let gradients = system.space.size() - system.space.edges.len();
        for (far, side) in [(Far::Y, &high[1]), (Far::X, &high[0])] {
            let mut edges: HashSet<usize> = HashSet::new();
            for t in side {
                for id in &t.ids[..3] {
                    if !edges.insert(*id) {
                        continue;
                    }
                    let [a, b] = system.space.edges[*id].map(|v| mesh.nodes[v as usize]);
                    let read = reader.edge(far, a, b)?;
                    // Metal that reaches the near side makes the field 0 at the
                    // far one too; metal at the far one alone would have to
                    // hold what is free there.
                    let there = |from: usize| system.place[from] != GONE;
                    let held = !there(*id);
                    if held
                        && read
                            .iter()
                            .any(|((from, _), v)| there(*from) && v[0].abs() > 1e-3)
                    {
                        return Err(mismatch());
                    }
                    keep(*id, &read, 0);
                    if system.space.order.on_face() == MOST_ON_FACE {
                        keep(gradients + *id, &read, 1);
                    }
                }
                if system.space.order.on_face() > 3 {
                    let read = reader.face(far, t)?;
                    keep(t.ids[3], &read, 0);
                    keep(t.ids[4], &read, 1);
                }
            }
        }
        Twins::numbered(system.count, &made)
    }

    /// What is made of others that are made themselves, down to those that
    /// are left.
    fn numbered(
        count: usize,
        made: &HashMap<u32, Vec<(u32, Steps, f64)>>,
    ) -> Result<Twins, WaveError> {
        let mut number = vec![u32::MAX; count];
        let mut left = 0;
        for (i, n) in number.iter_mut().enumerate() {
            if !made.contains_key(&(i as u32)) {
                *n = left;
                left += 1;
            }
        }
        let mut out = Twins {
            count: left as usize,
            start: vec![0],
            parts: Vec::new(),
        };
        for i in 0..count as u32 {
            let mut own: Vec<(u32, Steps, f64)> = vec![(i, [0, 0], 1.0)];
            // From a far corner over a far side to a near one, and no further.
            for _ in 0..4 {
                if own.iter().all(|(j, ..)| !made.contains_key(j)) {
                    break;
                }
                let mut next: BTreeMap<(u32, Steps), f64> = BTreeMap::new();
                for (j, steps, by) in own {
                    match made.get(&j) {
                        None => *next.entry((j, steps)).or_default() += by,
                        Some(of) => {
                            for (k, more, v) in of {
                                let to = [steps[0] + more[0], steps[1] + more[1]];
                                *next.entry((*k, to)).or_default() += by * v;
                            }
                        }
                    }
                }
                own = next.into_iter().map(|((j, s), v)| (j, s, v)).collect();
            }
            for (j, steps, by) in own {
                let to = number[j as usize];
                if to == u32::MAX {
                    return Err(mismatch());
                }
                out.parts.push((to, steps, by));
            }
            out.start.push(out.parts.len());
        }
        Ok(out)
    }

    fn of(&self, i: usize) -> std::ops::Range<usize> {
        self.start[i]..self.start[i + 1]
    }

    /// The entries the equations of those that are left have.
    pub fn pattern(&self, waves: &Waves) -> Csr {
        let system = &waves.system;
        let n = system.space.order.count();
        let of = |t: usize| {
            let own = system.space.of_tet(t);
            let there = own[..n].iter().map(|i| system.place[*i]);
            let there = there.filter(|p| *p != GONE);
            let mut all: Vec<u32> = there
                .flat_map(|p| self.parts[self.of(p as usize)].iter().map(|v| v.0))
                .collect();
            all.sort_unstable();
            all.dedup();
            all
        };
        pattern(self.count, waves.surfaces.tets.len(), of)
    }

    /// The factor of every part when the phase falls by `falls` rad along each
    /// side of the cell.
    pub fn turned(&self, falls: [f64; 2]) -> Vec<c64> {
        let one = |(_, steps, by): &(u32, Steps, f64)| {
            let by_steps = f64::from(steps[0]) * falls[0] + f64::from(steps[1]) * falls[1];
            c64::new(0.0, -by_steps).exp() * *by
        };
        self.parts.iter().map(one).collect()
    }

    /// `Pᴴ A P`, with `A` as `values` on `full`, on the entries of `own`.
    pub fn joined(&self, full: &Csr, values: &[c64], turned: &[c64], own: &Csr) -> Vec<c64> {
        let mut out = vec![c64::default(); own.nnz()];
        for r in 0..full.nrows {
            for at in full.indptr[r]..full.indptr[r + 1] {
                let c = full.indices[at] as usize;
                for i in self.of(r) {
                    for j in self.of(c) {
                        let (row, column) = (self.parts[i].0, self.parts[j].0);
                        let to = own.position(row as usize, column as usize);
                        let to = to.expect("an entry of the pattern");
                        out[to] += turned[i].conj() * values[at] * turned[j];
                    }
                }
            }
        }
        out
    }

    /// Adds `value` for unknown `i` to a row over those that are left.
    pub fn row(&self, into: &mut [c64], i: usize, value: c64, turned: &[c64]) {
        for k in self.of(i) {
            into[self.parts[k].0 as usize] += value * turned[k];
        }
    }

    /// All unknowns from those that are left.
    pub fn all(&self, left: &[c64], turned: &[c64]) -> Vec<c64> {
        let of = |i: usize| -> c64 {
            let own = self
                .of(i)
                .map(|k| turned[k] * left[self.parts[k].0 as usize]);
            own.sum()
        };
        (0..self.start.len() - 1).map(of).collect()
    }
}
