// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin walls on their way: what their triangles and folds remember, the
//! forces they answer with, and the step they allow. Design:
//! `docs/design/walls-in-a-blow.md`.

use crate::bodies::{Bodies, State};
use crate::bond::Follower;
use crate::joints;
use crate::result::Fields;
use crate::skin::Skin;
use crate::thin::{least, with};
use crate::vec3::V3;
use crate::{parallel, ImpactError, MostStress, Study, Wall};
use glam::DVec3;
use kangal_field::{gauss, larger};
use kangal_sheet::{Hinge, Joint, Memory, Metal, Patch};
use std::collections::BTreeMap;

/// Two triangles go on into each other when their planes differ by less than 45
/// degrees; else a hinge joins them.
const SMOOTH: f64 = 0.7;
/// The longest step over the time a wave needs across a triangle that is large
/// against its thickness. The true limit was 1.6 times that or more on all
/// meshes looked at.
const SHARE: f64 = 0.7;

/// The side of a triangle that cannot turn: a node on it, and the direction
/// across it in the drawn wall.
type Still = (u32, DVec3);

struct Cell {
    patch: Patch,
    thickness: f64,
    /// Height over the middle and share, mm.
    points: Vec<[f64; 2]>,
    memory: Vec<Memory>,
    /// Of each point, beside the logarithmic strain.
    stress: Vec<V3>,
    still: [Option<Still>; 3],
    /// `None`: crushed in this step.
    forces: Option<[DVec3; 6]>,
    elastic: f64,
    /// What plastic flow took in this step, and in all.
    taken: f64,
    work: f64,
    /// The largest equivalent stress over the thickness, now and ever with its
    /// time.
    even: f64,
    most: [f64; 2],
}

struct Fold {
    hinge: Hinge,
    work: f64,
}

/// Where the wall ends on something else.
pub(crate) struct End {
    pub joint: Joint,
    pub work: f64,
}

struct Sheet {
    /// Its first node over all bodies, and how many it has.
    first: usize,
    nodes: usize,
    metal: Metal,
    /// The last plastic strain its curve speaks of.
    end: Option<f64>,
    cells: Vec<Cell>,
    folds: Vec<Fold>,
    ends: Vec<End>,
}

/// All walls of a study.
pub(crate) struct Walls {
    all: Vec<Sheet>,
    /// The number of the first one among all bodies.
    first: usize,
    threads: usize,
}

/// What they told in a step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Told {
    pub elastic: f64,
    /// A triangle that was pressed to nothing: body and triangle.
    pub crushed: Option<[usize; 2]>,
}

fn place(bodies: &Bodies, state: &State, n: usize) -> DVec3 {
    DVec3::from_array(bodies.at(state, n))
}

/// The way from a side to the corner across it, square to the side.
fn away(a: DVec3, b: DVec3, corner: DVec3) -> Option<DVec3> {
    let along = (b - a).try_normalize()?;
    let off = corner - a;
    (off - off.dot(along) * along).try_normalize()
}

impl Cell {
    /// The places the triangle is laid through.
    fn around(&self, at: &dyn Fn(u32) -> DVec3) -> [DVec3; 6] {
        std::array::from_fn(|k| {
            let own = at(self.patch.nodes[k]);
            let still = k.checked_sub(3).and_then(|i| self.still[i]);
            still.map_or(own, |(on, across)| {
                own - 2.0 * (own - at(on)).dot(across) * across
            })
        })
    }

    fn follow(&mut self, metal: &Metal, at: &[DVec3; 6], time: f64) {
        let before: Vec<V3> = self.memory.iter().map(|m| m.flowed).collect();
        // The thickness stays that of the drawing in the arm of the bending: one
        // that follows the strain would do work that no force of this triangle
        // gives.
        let pushed = (self.patch).push(metal, &self.points, at, 1.0, &mut self.memory);
        self.forces = pushed.as_ref().map(|p| p.forces);
        let Some(pushed) = pushed else { return };
        (self.elastic, self.taken, self.even) = (0.0, 0.0, 0.0);
        let each = self.points.iter().zip(&self.memory).zip(&before);
        for ((layer, old), ((point, memory), before)) in
            pushed.layers.iter().zip(&mut self.stress).zip(each)
        {
            let volume = self.patch.area * point[1];
            for k in 0..3 {
                let kept = layer.strain[k] - memory.flowed[k];
                self.elastic += 0.5 * volume * layer.stress[k] * kept;
                let mean = 0.5 * (layer.stress[k] + old[k]);
                self.taken += volume * mean * (memory.flowed[k] - before[k]);
            }
            *old = layer.stress;
            self.even = larger(self.even, metal.yields.even_stress(&layer.stress).0);
        }
        self.work += self.taken;
        if self.even > self.most[0] {
            self.most = [self.even, time];
        }
    }

    /// The point through the thickness with the largest equivalent stress.
    fn worst(&self, metal: &Metal) -> usize {
        let even = |s: &V3| metal.yields.even_stress(s).0;
        let all = self.stress.iter().map(even).enumerate();
        all.max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |m| m.0)
    }

    /// The stress there in space, `xx yy zz yz xz xy`.
    fn in_space(&self, metal: &Metal, at: &[DVec3; 6]) -> [f64; 6] {
        let Some([one, two]) = self.patch.axes(at) else {
            return [0.0; 6];
        };
        let [xx, yy, xy] = self.stress[self.worst(metal)];
        let of = |i: usize, j: usize| {
            xx * one[i] * one[j] + yy * two[i] * two[j] + xy * (one[i] * two[j] + two[i] * one[j])
        };
        [of(0, 0), of(1, 1), of(2, 2), of(1, 2), of(0, 2), of(0, 1)]
    }

    fn plastic(&self) -> f64 {
        self.memory.iter().map(|m| m.plastic).fold(0.0, larger)
    }

    /// The mean over the thickness.
    fn mean_plastic(&self) -> f64 {
        let each = self.memory.iter().zip(&self.points);
        each.map(|(m, p)| m.plastic * p[1]).sum::<f64>() / self.thickness
    }
}

/// The smallest height of a triangle.
fn height([a, b, c]: [DVec3; 3]) -> f64 {
    let twice = (b - a).cross(c - a).length();
    let long = [b - a, c - b, a - c].map(DVec3::length);
    twice / long.into_iter().fold(0.0, larger)
}

impl Sheet {
    fn new(wall: &Wall, first: usize, ends: &joints::Ends) -> Result<Sheet, ImpactError> {
        const FLAT: ImpactError = ImpactError::Input("a triangle of a wall has no area");
        let (metal, end) = wall.metal()?;
        let at = |n: u32| DVec3::from_array(wall.points[n as usize]);
        let global = |n: u32| first as u32 + n;
        let mut beside: BTreeMap<[u32; 2], Vec<(usize, usize)>> = BTreeMap::new();
        for (e, t) in wall.triangles.iter().enumerate() {
            for i in 0..3 {
                let (a, b) = (t[(i + 1) % 3], t[(i + 2) % 3]);
                beside.entry([a.min(b), a.max(b)]).or_default().push((e, i));
            }
        }
        // Of each side of each triangle the corner across it on the other side.
        let mut next = vec![[None; 3]; wall.triangles.len()];
        let mut folds = Vec::new();
        for ([a, b], own) in &beside {
            let corner = |&(e, i): &(usize, usize)| wall.triangles[e][i];
            let mut ways = Vec::with_capacity(own.len());
            for side in own {
                ways.push(away(at(*a), at(*b), at(corner(side))).ok_or(FLAT)?);
            }
            // The two that go on into each other best.
            let mut best: Option<(f64, usize, usize)> = None;
            for i in 0..own.len() {
                for j in i + 1..own.len() {
                    let even = -ways[i].dot(ways[j]);
                    if even > SMOOTH && best.is_none_or(|b| even > b.0) {
                        best = Some((even, i, j));
                    }
                }
            }
            if let Some((_, i, j)) = best {
                next[own[i].0][own[i].1] = Some(corner(&own[j]));
                next[own[j].0][own[j].1] = Some(corner(&own[i]));
            }
            let (one, two) = best.map_or((0, 0), |b| (b.1, b.2));
            for k in (0..own.len()).filter(|k| *k != one && *k != two) {
                let nodes = [*a, *b, corner(&own[one]), corner(&own[k])];
                let h = wall.thickness[own[one].0].min(wall.thickness[own[k].0]);
                let hinge = Hinge::new(nodes.map(global), &nodes.map(at), h, &metal);
                folds.push(Fold {
                    hinge: hinge.ok_or(FLAT)?,
                    work: 0.0,
                });
            }
        }
        let mut joined = Vec::new();
        for ([a, b], own) in &beside {
            let corners = own.iter().map(|&(e, i)| global(wall.triangles[e][i]));
            let corners: Vec<u32> = corners.collect();
            if let Some((corner, on)) = ends.of([global(*a), global(*b)], &corners) {
                let thickness = own.iter().map(|o| wall.thickness[o.0]);
                let nodes = [global(*a), global(*b), corner];
                let least = thickness.fold(f64::INFINITY, f64::min);
                let joint = Joint::new(nodes, on, &|n| ends.place(n), least, &metal);
                joined.push(End {
                    joint: joint.ok_or(FLAT)?,
                    work: 0.0,
                });
            }
        }
        let mut still = vec![[None; 3]; wall.triangles.len()];
        for [a, b] in &wall.still {
            let Some([(e, i)]) = beside.get(&[*a.min(b), *a.max(b)]).map(Vec::as_slice) else {
                return Err(ImpactError::Input(
                    "a side of a wall that cannot turn must be one of its outer sides",
                ));
            };
            let corner = wall.triangles[*e][*i];
            let across = away(at(*a), at(*b), at(corner)).ok_or(FLAT)?;
            next[*e][*i] = Some(corner);
            still[*e][*i] = Some((global(*a), across));
        }
        let rule = gauss(wall.layers);
        let mut cells = Vec::with_capacity(wall.triangles.len());
        for (e, t) in wall.triangles.iter().enumerate() {
            let nodes: [u32; 6] = std::array::from_fn(|k| match k.checked_sub(3) {
                None => t[k],
                Some(i) => next[e][i].unwrap_or(t[i]),
            });
            let has = next[e].map(|n| n.is_some());
            let places: [DVec3; 6] = std::array::from_fn(|k| {
                let own = at(nodes[k]);
                let behind = k.checked_sub(3).and_then(|i| still[e][i]);
                behind.map_or(own, |(on, across): Still| {
                    own - 2.0 * (own - at(on - first as u32)).dot(across) * across
                })
            });
            let patch = Patch::drawn(nodes.map(global), has, &places).ok_or(FLAT)?;
            let thickness = wall.thickness[e];
            cells.push(Cell {
                patch,
                thickness,
                points: rule
                    .iter()
                    .map(|p| p.map(|v| 0.5 * thickness * v))
                    .collect(),
                memory: vec![Memory::default(); wall.layers],
                stress: vec![[0.0; 3]; wall.layers],
                still: still[e],
                forces: None,
                elastic: 0.0,
                taken: 0.0,
                work: 0.0,
                even: 0.0,
                most: [0.0; 2],
            });
        }
        Ok(Sheet {
            first,
            nodes: wall.points.len(),
            metal,
            end,
            cells,
            folds,
            ends: joined,
        })
    }

    /// The elastic energy now; the forces are taken off `force`.
    fn take(
        &mut self,
        (bodies, state): (&Bodies, &State),
        (time, threads): (f64, usize),
        force: &mut [V3],
    ) -> Result<f64, usize> {
        let at = |n: u32| place(bodies, state, n as usize);
        let metal = &self.metal;
        let mut nothing = vec![(); self.cells.len()];
        let lists = (&mut self.cells[..], &mut nothing[..]);
        parallel::each(threads, lists, [1, 1], |_, cell, _| {
            let around = cell[0].around(&at);
            cell[0].follow(metal, &around, time);
        });
        let mut give = |n: u32, by: DVec3| {
            let own = &mut force[n as usize];
            own.iter_mut().zip(by.to_array()).for_each(|(f, b)| *f -= b);
        };
        let mut elastic = 0.0;
        for (e, cell) in self.cells.iter().enumerate() {
            let forces = cell.forces.ok_or(e)?;
            elastic += cell.elastic;
            for (k, f) in forces.into_iter().enumerate() {
                let still = k.checked_sub(3).and_then(|i| cell.still[i]);
                match still {
                    // The mirror stands where the side is.
                    Some((on, across)) => {
                        let back = 2.0 * f.dot(across) * across;
                        give(cell.patch.nodes[k], f - back);
                        give(on, back);
                    }
                    None => give(cell.patch.nodes[k], f),
                }
            }
        }
        for fold in &mut self.folds {
            let around = fold.hinge.nodes.map(at);
            // A triangle without an area was told above.
            let Some(own) = fold.hinge.push(metal, &around) else {
                continue;
            };
            elastic += own.elastic;
            fold.work += own.taken;
            for (n, f) in fold.hinge.nodes.into_iter().zip(own.forces) {
                give(n, f);
            }
        }
        for end in &mut self.ends {
            let Some(own) = end.joint.push(metal, &at) else {
                continue;
            };
            elastic += own.elastic;
            end.work += own.taken;
            own.forces.into_iter().for_each(|(n, f)| give(n, f));
        }
        Ok(elastic)
    }

    fn corners(&self, bodies: &Bodies, state: &State, cell: &Cell) -> [DVec3; 3] {
        [0, 1, 2].map(|k| place(bodies, state, cell.patch.nodes[k] as usize))
    }

    /// The longest step each triangle allows alone.
    fn steps<'a>(&'a self, bodies: &'a Bodies, state: &'a State) -> impl Iterator<Item = f64> + 'a {
        let sound = (self.metal.stiffness()[0] / self.metal.density).sqrt();
        self.cells.iter().map(move |cell| {
            let height = height(self.corners(bodies, state, cell));
            let flat = SHARE / (1.0 + (cell.thickness / height).powi(2)).sqrt();
            flat * height / sound
        })
    }

    /// Puts to `quick` what the folds and joints add to the square of the
    /// frequency of each node, by its mass.
    fn hurry(&self, bodies: &Bodies, state: &State, quick: &mut [f64]) {
        let at = |n: u32| place(bodies, state, n as usize);
        let mass = |n: u32| bodies.mass[n as usize];
        for fold in &self.folds {
            let nodes = fold.hinge.nodes;
            let own = fold.hinge.quickness(&nodes.map(at), nodes.map(mass));
            nodes
                .iter()
                .zip(own)
                .for_each(|(n, q)| quick[*n as usize] += q);
        }
        for end in &self.ends {
            for (n, row) in end.joint.rows(&at) {
                quick[n as usize] += row / mass(n);
            }
        }
    }

    fn fields(&self, bodies: &Bodies, state: &State) -> Fields {
        let at = |n: u32| place(bodies, state, n as usize);
        let mut stress = vec![[0.0; 6]; self.nodes];
        let mut strain = vec![0.0; self.nodes];
        let mut weight = vec![0.0; self.nodes];
        for cell in &self.cells {
            let own = cell.in_space(&self.metal, &cell.around(&at));
            let (area, plastic) = (cell.patch.area, cell.plastic());
            for n in &cell.patch.nodes[..3] {
                let n = *n as usize - self.first;
                (stress[n].iter_mut().zip(own)).for_each(|(s, v)| *s += area * v);
                strain[n] += area * plastic;
                weight[n] += area;
            }
        }
        for ((s, e), w) in stress.iter_mut().zip(&mut strain).zip(&weight) {
            s.iter_mut().for_each(|v| *v /= w);
            *e /= w;
        }
        // The folds: the largest beside them.
        let folds = self.folds.iter();
        let folds = folds.map(|f| ([f.hinge.nodes[0], f.hinge.nodes[1]], f.hinge.plastic()));
        let ends = self.ends.iter();
        let ends = ends.map(|e| ([e.joint.nodes[0], e.joint.nodes[1]], e.joint.plastic()));
        for (nodes, plastic) in folds.chain(ends) {
            for n in nodes {
                let own = &mut strain[n as usize - self.first];
                *own = larger(*own, plastic);
            }
        }
        let own = self.first..self.first + self.nodes;
        Fields {
            displacement: state.u[own.clone()].iter().flatten().copied().collect(),
            velocity: state.v[own].iter().flatten().copied().collect(),
            stress,
            plastic_strain: strain,
            whole: vec![true; self.cells.len()],
            turned: Vec::new(),
        }
    }
}

impl Walls {
    pub fn new(
        study: &Study,
        bodies: &Bodies,
        (skin, followers): (&Skin, &[Follower]),
        threads: Option<usize>,
    ) -> Result<Walls, ImpactError> {
        let mut all = Vec::with_capacity(study.walls.len());
        let ends = joints::Ends::new(bodies, skin, followers);
        for (wall, own) in study.walls.iter().zip(&bodies.sheets) {
            all.push(Sheet::new(wall, own.first, &ends)?);
        }
        let work = (study.walls.iter())
            .map(|w| w.triangles.len() * w.layers)
            .sum();
        Ok(Walls {
            all,
            first: study.bodies.len(),
            threads: parallel::threads(threads, work),
        })
    }

    /// Takes the forces of all walls off `force`, one for each node.
    pub fn take(&mut self, bodies: &Bodies, state: &State, time: f64, force: &mut [V3]) -> Told {
        let mut out = Told::default();
        for (w, sheet) in self.all.iter_mut().enumerate() {
            match sheet.take((bodies, state), (time, self.threads), force) {
                Ok(elastic) => out.elastic += elastic,
                Err(e) => {
                    out.crushed.get_or_insert([self.first + w, e]);
                }
            }
        }
        out
    }

    /// The first triangle that is strained beyond the curve of its wall.
    pub fn beyond(&self) -> Option<([usize; 2], [f64; 2])> {
        for (w, sheet) in self.all.iter().enumerate() {
            let Some(end) = sheet.end else { continue };
            for (e, cell) in sheet.cells.iter().enumerate() {
                let strain = cell.mean_plastic();
                if strain > end * (1.0 + 1e-9) {
                    return Some(([self.first + w, e], [strain, end]));
                }
            }
        }
        None
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The longest step each triangle of each wall allows alone.
    pub fn steps(&self, bodies: &Bodies, state: &State) -> Vec<Vec<f64>> {
        (self.all.iter())
            .map(|s| s.steps(bodies, state).collect())
            .collect()
    }

    /// See [`Sheet::hurry`].
    pub fn hurry(&self, bodies: &Bodies, state: &State, quick: &mut [f64]) {
        for sheet in &self.all {
            sheet.hurry(bodies, state, quick);
        }
    }

    fn with_steps<'a>(
        &'a self,
        steps: &'a [Vec<f64>],
    ) -> impl Iterator<Item = (&'a [u32], f64)> + 'a {
        let each = self.all.iter().zip(steps);
        let each = each.flat_map(|(sheet, own)| sheet.cells.iter().zip(own));
        each.map(|(cell, step)| (&cell.patch.nodes[..3], *step))
    }

    /// The square of the highest frequency of the triangles at each node.
    pub fn fastest(&self, steps: &[Vec<f64>], out: &mut [f64]) {
        for (nodes, step) in self.with_steps(steps) {
            for n in nodes {
                let q = &mut out[*n as usize];
                *q = larger(*q, 4.0 / (step * step));
            }
        }
    }

    /// The longest step with what springs bring to the nodes; `others`: that of
    /// everything else.
    pub fn longest(&self, steps: &[Vec<f64>], quick: &[f64], others: f64) -> f64 {
        self.with_steps(steps).fold(others, |out, (nodes, step)| {
            let most = nodes.iter().map(|n| quick[*n as usize]).fold(0.0, larger);
            least(out, with(step, most))
        })
    }

    /// The smallest height of a triangle.
    pub fn smallest(&self, bodies: &Bodies, state: &State) -> f64 {
        let each = self
            .all
            .iter()
            .flat_map(|s| (s.cells.iter()).map(move |c| height(s.corners(bodies, state, c))));
        each.fold(f64::INFINITY, f64::min)
    }

    /// How fast the corners of a triangle move against each other, as a part of
    /// its height by second: the largest.
    pub fn spread(&self, bodies: &Bodies, state: &State) -> f64 {
        let mut out = 0.0;
        for sheet in &self.all {
            for cell in &sheet.cells {
                let v = |k: usize| DVec3::from_array(state.v[cell.patch.nodes[k] as usize]);
                let far = larger((v(1) - v(0)).length(), (v(2) - v(0)).length());
                let height = height(sheet.corners(bodies, state, cell));
                out = larger(out, far / height);
            }
        }
        out
    }

    /// The triangle with the smallest height for its drawn one.
    pub fn flattest(&self, bodies: &Bodies, state: &State) -> Option<([usize; 2], f64)> {
        let each = self.all.iter().enumerate().flat_map(|(w, s)| {
            let of = move |(e, c): (usize, &Cell)| {
                let left = height(s.corners(bodies, state, c)) / c.patch.height;
                ([self.first + w, e], left)
            };
            s.cells.iter().enumerate().map(of)
        });
        each.min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The plastic work of each wall.
    pub fn plastic(&self) -> impl Iterator<Item = f64> + '_ {
        self.all.iter().map(|s| {
            let folds: f64 = s.folds.iter().map(|f| f.work).sum();
            let ends: f64 = s.ends.iter().map(|e| e.work).sum();
            s.cells.iter().map(|c| c.work).sum::<f64>() + folds + ends
        })
    }

    pub fn cells(&self) -> usize {
        self.all.iter().map(|s| s.cells.len()).sum()
    }

    /// The largest equivalent stress now with its body and triangle.
    pub fn largest(&self) -> (f64, [usize; 2]) {
        let mut out = (0.0, [0; 2]);
        for (w, sheet) in self.all.iter().enumerate() {
            for (e, cell) in sheet.cells.iter().enumerate() {
                if cell.even > out.0 {
                    out = (cell.even, [self.first + w, e]);
                }
            }
        }
        out
    }

    /// The largest over all steps, by wall and triangle.
    pub fn most(&self) -> impl Iterator<Item = Vec<MostStress>> + '_ {
        let of = |c: &Cell| MostStress {
            value: c.most[0],
            time: c.most[1],
        };
        (self.all.iter()).map(move |s| s.cells.iter().map(of).collect())
    }

    pub fn fields<'a>(
        &'a self,
        bodies: &'a Bodies,
        state: &'a State,
    ) -> impl Iterator<Item = Fields> + 'a {
        self.all.iter().map(move |s| s.fields(bodies, state))
    }
}
