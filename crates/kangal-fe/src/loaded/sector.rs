// SPDX-License-Identifier: AGPL-3.0-or-later
//! One sector of a wheel that stands for the whole: `count` equal pieces
//! around an axis.
//!
//! Any motion of the wheel is a sum of waves around it. In a wave of the
//! nodal diameter `h` sector `j` moves as `a cos(h j t) - b sin(h j t)` in its
//! own turned axes, `t = 2 pi / count`. So two copies of the sector, `a` and
//! `b`, hold all of the wave, and their two cut faces are tied:
//!
//! `a(high) = R (c a(low) - s b(low))`, `b(high) = R (s a(low) + c b(low))`
//!
//! with `c, s` of the angle `h t` and `R` the turn by one sector. For `h = 0`
//! (every sector the same) and `h = count / 2` (neighbours opposite) `s` is
//! zero and one copy is enough.

use super::LoadedError;
use crate::conditions::vector::{cross, dot, scale, sub};
use crate::conditions::{Axis, Springs};
use crate::coupling::{cut_equations, ConstraintSet, Held, Transform};
use crate::elements::solids;
use crate::slide::{node_axes, Axes};
use crate::{FeError, Problem};
use kangal_field::{ElementSearch, Mesh};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// A piece of a wheel.
#[derive(Clone, Copy, Debug)]
pub struct Sector<'a> {
    pub mesh: &'a Mesh,
    /// Material, restraints and loads of this piece; the others have the
    /// same.
    pub problem: &'a Problem,
    /// Beds and springs this piece rests on; they turn with it.
    pub springs: Option<&'a Springs>,
    pub axis: Axis,
    /// How many pieces make the wheel.
    pub count: usize,
    /// The node sets of the two cut faces: a turn about the axis by one piece,
    /// right-handed, brings the low one onto the high one.
    pub low: &'a [String],
    pub high: &'a [String],
}

/// Where a node of one cut face lies on the other, turned one.
pub(super) type Weights = Vec<(u32, f64)>;

/// The two cut faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Low,
    High,
}

/// A node this close to another, as a part of the size of an element, is the
/// same one.
const SAME: f64 = 1e-4;
/// Further from the low face than this part of an element: the faces are not
/// the two sides of one cut.
const APART: f64 = 0.15;

impl Sector<'_> {
    /// How many copies the wave with `h` nodal diameters needs.
    pub(super) fn copies(&self, h: usize) -> usize {
        if h == 0 || 2 * h == self.count {
            1
        } else {
            2
        }
    }

    /// The largest number of nodal diameters.
    pub fn most_diameters(&self) -> usize {
        self.count / 2
    }

    pub(super) fn check(&self, h: usize) -> Result<(), LoadedError> {
        solids(self.mesh)?;
        if self.count < 2 {
            return Err(LoadedError::BadInput("the number of sectors"));
        }
        if h > self.most_diameters() {
            return Err(LoadedError::BadInput("the number of nodal diameters"));
        }
        Ok(())
    }

    /// `v` turned about the axis by one sector.
    pub(super) fn turned(&self, v: [f64; 3]) -> [f64; 3] {
        turn(v, self.axis.direction, TAU / self.count as f64)
    }

    fn nodes(&self, sets: &[String]) -> Result<Vec<u32>, LoadedError> {
        let mut out = Vec::new();
        for set in sets {
            let own = self.mesh.node_sets.get(set);
            out.extend(own.ok_or_else(|| FeError::UnknownSet(set.clone()))?);
        }
        out.sort_unstable();
        out.dedup();
        if out.is_empty() {
            return Err(LoadedError::BadInput("a cut face without nodes"));
        }
        Ok(out)
    }

    /// One sector on: a node of the low face comes onto the high one.
    pub(super) fn step(&self) -> f64 {
        TAU / self.count as f64
    }

    /// `p` turned about the axis by `angle`.
    fn moved(&self, p: [f64; 3], angle: f64) -> [f64; 3] {
        let out = turn(sub(p, self.axis.point), self.axis.direction, angle);
        [0, 1, 2].map(|k| out[k] + self.axis.point[k])
    }

    /// For every node of the cut face `side` where it lies on the other one.
    pub(super) fn meet(&self, side: Side) -> Result<Vec<(u32, Weights)>, LoadedError> {
        let (low, high) = (self.nodes(self.low)?, self.nodes(self.high)?);
        let (own, other, back) = match side {
            Side::High => (high, low, -self.step()),
            Side::Low => (low, high, self.step()),
        };
        let search = ElementSearch::new(self.mesh)
            .map_err(|_| LoadedError::BadInput("the mesh of the sector"))?;
        let mut is_other = vec![false; self.mesh.nodes.len()];
        other.iter().for_each(|&n| is_other[n as usize] = true);
        let mut out = Vec::with_capacity(own.len());
        for n in own {
            let p = self.moved(self.mesh.nodes[n as usize], back);
            let place = search.nearest_on_skin(p).ok_or(FeError::BadReference)?;
            let (_, conn) = search.element(place.element);
            let at = |c: u32| self.mesh.nodes[c as usize];
            let away = |a: [f64; 3], b: [f64; 3]| dot(sub(a, b), sub(a, b)).sqrt();
            let size = away(at(conn[0]), at(conn[1]));
            if place.distance > APART * size {
                return Err(LoadedError::BadInput(
                    "the cut faces of the sector: a turn by one sector does not bring one onto \
                     the other",
                ));
            }
            let twin = conn
                .iter()
                .find(|&&c| is_other[c as usize] && away(at(c), p) < SAME * size);
            let weights = match twin {
                Some(&c) => vec![(c, 1.0)],
                None => search
                    .weights(&place)
                    .filter(|w| w.1.abs() > 1e-9)
                    .collect(),
            };
            out.push((n, weights));
        }
        Ok(out)
    }

    /// The equations of supports and cut faces for the wave `h`, resolved.
    pub(super) fn transform(&self, h: usize) -> Result<Transform, LoadedError> {
        let (nodes, copies) = (self.mesh.nodes.len(), self.copies(h));
        let mut set = ConstraintSet::default();
        let axes = node_axes(self.problem)?;
        self.hold(copies, &axes, &mut set)?;
        let cut = set.group("Cut faces");
        let wave = Wave::new(self, h);
        for (terms, prefer) in self.cut(&axes)? {
            for copy in 0..copies {
                let own = wave.terms(&terms, copy);
                set.relate(cut, own, 0.0, wave.prefer(&prefer, copy));
            }
        }
        let name = |f: usize| format!("node {}, {}", f / 3 % nodes, ["x", "y", "z"][f % 3]);
        Ok(set.resolve(3 * nodes * copies, &name)?)
    }

    /// How the cut faces hold together: terms, and the freedoms that should
    /// follow. Freedoms from `3 * nodes` on are those of the nodes
    /// moving with the next sector.
    fn cut(&self, axes: &BTreeMap<u32, Axes>) -> Result<Vec<CutRow>, LoadedError> {
        let nodes = self.mesh.nodes.len();
        let met = self.meet(Side::High)?;
        // A node on the axis is its own neighbour, whatever the meshes.
        let on_axis = |(n, w): &&(u32, Weights)| matches!(w[..], [(c, _)] if c == *n);
        // Every node has its twin, on both faces: of a coarse one lying on
        // the nodes of a finer one the finer has more.
        let single = met.iter().all(|m| m.1.len() == 1);
        let alike = single && met.len() == self.nodes(self.low)?.len();
        let averages = if alike {
            Vec::new()
        } else {
            let turned = self.mesh.nodes.iter().map(|&p| self.moved(p, self.step()));
            let mut held = self.held_directions(axes);
            let bound = met.iter().filter(on_axis);
            held.extend(bound.map(|m| (m.0 as usize, AXES.to_vec())));
            let next: Vec<_> = (held.iter())
                .map(|(n, along)| (n + nodes, along.iter().map(|&v| self.turned(v)).collect()))
                .collect();
            held.extend(next);
            cut_equations(self.mesh, [self.low, self.high], turned.collect(), held)?
        };
        let points = met.iter().filter(|m| alike || on_axis(m));
        let mut out: Vec<CutRow> = Vec::new();
        for (n, weights) in points {
            for i in 0..3 {
                let own = 3 * *n as usize + i;
                let from = |&(c, w): &(u32, f64)| (3 * (nodes + c as usize) + i, -w);
                let terms = std::iter::once((own, 1.0)).chain(weights.iter().map(from));
                out.push((terms.collect(), vec![own]));
            }
        }
        out.extend(averages.into_iter().map(|e| (e.terms, e.prefer)));
        Ok(out)
    }

    /// The directions supports hold nodes along.
    fn held_directions(&self, axes: &BTreeMap<u32, Axes>) -> Held {
        let turned = axes.iter().map(|(&n, a)| (n, a.rows[..a.blocked].to_vec()));
        let mut held: Held = turned.map(|(n, rows)| (n as usize, rows)).collect();
        for r in &self.problem.restraints {
            if !axes.contains_key(&r.node) {
                let along = AXES[usize::from(r.dof.min(2))];
                let list = held.entry(r.node as usize).or_default();
                if !list.contains(&along) {
                    list.push(along);
                }
            }
        }
        held
    }

    /// The restraints of the problem on every copy; enforced displacements
    /// count as zero.
    fn hold(
        &self,
        copies: usize,
        axes: &BTreeMap<u32, Axes>,
        set: &mut ConstraintSet,
    ) -> Result<(), LoadedError> {
        let nodes = self.mesh.nodes.len();
        let group = set.group("Supports");
        let mut used = vec![false; nodes];
        for &c in self.mesh.blocks.iter().flat_map(|b| &b.conn) {
            used[c as usize] = true;
        }
        for copy in 0..copies {
            let at = |n: u32| 3 * (copy * nodes + n as usize);
            for r in &self.problem.restraints {
                if r.node as usize >= nodes || r.dof > 2 {
                    return Err(FeError::BadReference.into());
                }
                if !axes.contains_key(&r.node) {
                    let f = at(r.node) + r.dof as usize;
                    set.relate(group, vec![(f, 1.0)], 0.0, vec![f]);
                }
            }
            for (&n, own) in axes {
                if n as usize >= nodes {
                    return Err(FeError::BadReference.into());
                }
                for row in &own.rows[..own.blocked] {
                    let terms = (0..3).map(|k| (at(n) + k, row[k])).filter(|t| t.1 != 0.0);
                    set.relate(
                        group,
                        terms.collect(),
                        0.0,
                        (0..3).map(|k| at(n) + k).collect(),
                    );
                }
            }
            for n in (0..nodes as u32).filter(|&n| !used[n as usize]) {
                (0..3).for_each(|k| set.fix(group, at(n) + k, 0.0));
            }
        }
        Ok(())
    }
}

const AXES: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Terms of an equation, and the freedoms that should follow the others.
type CutRow = (Vec<(usize, f64)>, Vec<usize>);

/// How the next sector moves in a wave.
struct Wave {
    nodes: usize,
    copies: usize,
    /// Cosine and sine of the wave over one sector.
    c: f64,
    s: f64,
    /// Where the axis `k` turns to.
    turned: [[f64; 3]; 3],
}

impl Wave {
    fn new(sector: &Sector, h: usize) -> Wave {
        let copies = sector.copies(h);
        let (s, c) = match copies {
            1 => (0.0, if h == 0 { 1.0 } else { -1.0 }),
            _ => (h as f64 * sector.step()).sin_cos(),
        };
        Wave {
            nodes: sector.mesh.nodes.len(),
            copies,
            c,
            s,
            turned: AXES.map(|axis| sector.turned(axis)),
        }
    }

    /// The freedoms of one copy that `freedoms` of a row stand for: a node of
    /// the next sector may follow with any of its own.
    fn prefer(&self, freedoms: &[usize], copy: usize) -> Vec<usize> {
        let size = 3 * self.nodes;
        let own = freedoms.iter().filter(|&&f| f < size);
        let next = freedoms.iter().filter(|&&f| f >= size);
        let next = next.flat_map(|f| (0..self.copies).map(move |c| c * size + f - size));
        own.map(|f| copy * size + f).chain(next).collect()
    }

    /// The `terms` of a row of the cut faces for one copy, the nodes of the
    /// next sector said by those of this one.
    fn terms(&self, terms: &[(usize, f64)], copy: usize) -> Vec<(usize, f64)> {
        // The parts of the copies `a` and `b` in this one.
        let parts = [[self.c, -self.s], [self.s, self.c]][copy];
        let mut out: BTreeMap<usize, f64> = BTreeMap::new();
        for &(freedom, w) in terms {
            let (node, i) = (freedom / 3, freedom % 3);
            if node < self.nodes {
                *out.entry(3 * copy * self.nodes + freedom).or_insert(0.0) += w;
                continue;
            }
            let from = node - self.nodes;
            for (other, part) in parts.iter().enumerate().take(self.copies) {
                for (k, axis) in self.turned.iter().enumerate() {
                    let at = 3 * (other * self.nodes + from) + k;
                    *out.entry(at).or_insert(0.0) += w * part * axis[i];
                }
            }
        }
        out.into_iter().collect()
    }
}

/// `v` turned about the unit vector `a` by `angle`, right-handed.
pub(super) fn turn(v: [f64; 3], a: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    let (across, along) = (cross(a, v), scale(a, dot(a, v) * (1.0 - c)));
    [0, 1, 2].map(|k| c * v[k] + s * across[k] + along[k])
}

/// The displacement of piece `j` of the wheel for a wave with `h` nodal
/// diameters, `re` and `im` the two copies of the sector (three values per
/// node, `im` empty when there is one): turned to where the piece is.
pub fn of_piece(sector: &Sector, h: usize, j: usize, re: &[f64], im: &[f64]) -> Vec<f64> {
    let angle = TAU * j as f64 / sector.count as f64;
    let (s, c) = (h as f64 * angle).sin_cos();
    let mut out = Vec::with_capacity(re.len());
    for (n, a) in re.chunks_exact(3).enumerate() {
        let b = im.get(3 * n..3 * n + 3).unwrap_or(&[0.0; 3]);
        let v = [0, 1, 2].map(|k| c * a[k] - s * b[k]);
        out.extend(turn(v, sector.axis.direction, angle));
    }
    out
}
