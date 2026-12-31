// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the sizes of the parts do to a distance or an angle between two bodies that
//! hold each other by relations (docs/design/tolerance-chain.md, "In space").
//!
//! With the relations `F(x, q) = 0` and the measured `g(x, q)`, `x` the sizes and `q` the
//! places: `dg = (g_x - lᵀ F_x) dx`, where `F_qᵀ l = g_qᵀ` is solved once. `F_x` and
//! `g_x` come from two states of the design for each size, one below and one above.
//! Beyond the straight line the places are solved anew.

use crate::linalg::Qrcp;
use crate::rigid::{cross, dot, norm, scale, sub, turned_target, unit};
use crate::rigid::{At, Bases, Pose, Relation, Rigid, RigidOptions, Through, V3};
use crate::rigid_jacobian::{rows, Row};
use crate::rigid_numbers::{alike, numbers};

/// What is measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gauge {
    /// How far `to` lies from the plane `from`, along its normal.
    Along { from: Through, to: At },
    /// The angle between two directions, 0 to a half turn, rad.
    Angle { a: (usize, V3), b: (usize, V3) },
}

/// Under this sine two directions have no angle that grows one way.
const FLAT: f64 = 1e-3;

impl Gauge {
    pub fn value(&self, poses: &[Pose]) -> f64 {
        match *self {
            Gauge::Along { from, to } => {
                let n = unit(poses[from.0].direction(from.2));
                dot(n, sub(poses[to.0].point(to.1), poses[from.0].point(from.1)))
            }
            Gauge::Angle { a, b } => {
                let da = poses[a.0].direction(a.1);
                let db = poses[b.0].direction(b.1);
                norm(cross(da, db)).atan2(dot(da, db))
            }
        }
    }

    /// The way it is measured along; across both directions for an angle.
    pub(crate) fn way(&self, poses: &[Pose]) -> V3 {
        match *self {
            Gauge::Along { from, .. } => unit(poses[from.0].direction(from.2)),
            Gauge::Angle { a, b } => cross(poses[a.0].direction(a.1), poses[b.0].direction(b.1)),
        }
    }

    /// Its derivative by the places of the bodies; `None` where it has none.
    pub(crate) fn gradient(&self, poses: &[Pose]) -> Option<Row> {
        // No joint on a curve is measured here.
        let none = crate::track::Curves::default();
        let mut out: Vec<Row> = Vec::new();
        let by = match *self {
            Gauge::Along { from, to } => {
                let same = Relation::PointPlane {
                    a: to,
                    b: from,
                    d: 0.0,
                };
                rows(&same, &none, poses, None, &mut out);
                1.0
            }
            Gauge::Angle { a, b } => {
                rows(
                    &Relation::Cosine { a, b, cos: 0.0 },
                    &none,
                    poses,
                    None,
                    &mut out,
                );
                let sin = self.value(poses).sin();
                if sin < FLAT {
                    return None;
                }
                -1.0 / sin
            }
        };
        let row = out.pop()?.into_iter();
        Some(
            row.map(|(b, t, w)| (b, scale(t, by), scale(w, by)))
                .collect(),
        )
    }

    fn numbers(&mut self) -> Vec<&mut f64> {
        match self {
            Gauge::Along { from, to } => {
                let all = from.1.iter_mut().chain(from.2.iter_mut());
                all.chain(to.1.iter_mut()).collect()
            }
            Gauge::Angle { a, b } => a.1.iter_mut().chain(b.1.iter_mut()).collect(),
        }
    }
}

/// A design: its relations and what is measured in it.
#[derive(Clone, Debug)]
pub struct State {
    pub relations: Vec<(Relation, u32)>,
    pub gauge: Gauge,
}

/// A size and the design with it smaller and larger by `step`.
#[derive(Clone, Debug)]
pub struct Varied {
    pub step: f64,
    pub states: [State; 2],
}

/// Why there is no chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoChain {
    /// The relations let this body move so that the measured changes.
    Free(usize),
    /// Two directions that are parallel: their angle has no sign.
    Flat,
    /// A size changes what the relations are, not only their numbers.
    Other(usize),
}

/// A place further along the numbers of a design for a size: what is added to
/// number `at` for `s` steps is `s * first + s² * second`.
#[derive(Clone, Copy, Debug)]
struct Bend {
    at: usize,
    first: f64,
    second: f64,
}

/// A chain ready to be asked.
#[derive(Clone, Debug)]
pub struct Chain {
    rigid: Rigid,
    gauge: Gauge,
    /// The directions the residuals are measured along, now, with what they lie
    /// across.
    bases: Bases,
    across: Vec<Option<V3>>,
    qr: Qrcp,
    kept: Vec<usize>,
    steps: Vec<f64>,
    bends: Vec<Vec<Bend>>,
    options: RigidOptions,
    /// The measured now.
    pub value: f64,
    /// How much it grows with each size.
    pub slopes: Vec<f64>,
}

impl Rigid {
    /// The direction the basis of relation `r` lies across.
    fn axis_of(r: &Relation, poses: &[Pose]) -> Option<V3> {
        match *r {
            Relation::PointLine { b, .. } => Some(unit(poses[b.0].direction(b.2))),
            Relation::Parallel { b, .. } => Some(unit(poses[b.0].direction(b.1))),
            Relation::Turned { b, axis, angle, .. } => Some(turned_target(poses, b, axis, angle)),
            _ => None,
        }
    }

    /// Which equations place the bodies: each unless those of earlier relations say
    /// the same. With other sizes two that held the same contradict each other, so
    /// one of them alone may count.
    fn counting(&self, options: &RigidOptions) -> Vec<bool> {
        let poses = self.poses();
        let (_, _, jt) = self.linearise(&self.bases(&poses), options.length.max(1e-9));
        let mut taken = vec![false; jt.len()];
        let mut known: Vec<Vec<f64>> = Vec::new();
        for (row, taken) in jt.iter().zip(&mut taken) {
            let size = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
            let own = size(row);
            if own < 1e-12 {
                continue;
            }
            let mut left = row.clone();
            // Twice: what rounding left of the first time goes.
            for _ in 0..2 {
                for k in &known {
                    let f: f64 = k.iter().zip(&left).map(|(a, b)| a * b).sum();
                    left.iter_mut().zip(k).for_each(|(l, k)| *l -= f * k);
                }
            }
            let rest = size(&left);
            if rest > 1e-7 * own {
                left.iter_mut().for_each(|v| *v /= rest);
                known.push(left);
                *taken = true;
            }
        }
        taken
    }
}

/// `row` over the unknowns of `rigid`, turns as ways of a point `length` off.
pub(crate) fn flat(rigid: &Rigid, row: &Row, length: f64) -> Vec<f64> {
    let (cols, n) = rigid.columns();
    let mut out = vec![0.0; n];
    for (body, t, w) in row {
        let Some(c) = cols[*body] else { continue };
        for k in 0..3 {
            out[c + k] += t[k];
            out[c + 3 + k] += w[k] / length;
        }
    }
    out
}

impl Chain {
    /// The chain of `gauge` between the bodies of `rigid`, whose relations hold now,
    /// for the sizes `varied`.
    pub fn new(
        rigid: Rigid,
        gauge: Gauge,
        varied: &[Varied],
        options: &RigidOptions,
    ) -> Result<Chain, NoChain> {
        let length = options.length.max(1e-9);
        let poses = rigid.poses();
        let bases = rigid.bases(&poses);
        let across: Vec<Option<V3>> = (rigid.relations.iter())
            .map(|(r, _)| Rigid::axis_of(r, &poses))
            .collect();
        let (_, _, jt) = rigid.linearise(&bases, length);
        let kept: Vec<usize> = {
            let counts = rigid.counting(options);
            (0..jt.len()).filter(|i| counts[*i]).collect()
        };
        let (_, n) = rigid.columns();
        let columns: Vec<Vec<f64>> = kept.iter().map(|i| jt[*i].clone()).collect();
        let qr = Qrcp::with_tolerance(n, &columns, 1e-9);
        let gradient = gauge.gradient(&poses).ok_or(NoChain::Flat)?;
        let wanted = flat(&rigid, &gradient, length);
        let (weights, rest) = qr.nearest(&wanted);
        let size = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        if size(&rest) > 1e-7 * size(&wanted).max(1.0 / length) {
            return Err(NoChain::Free(freest(&rigid, &rest)));
        }
        let mut out = Chain {
            value: gauge.value(&poses),
            rigid,
            gauge,
            bases,
            across,
            qr,
            kept,
            steps: varied.iter().map(|v| v.step).collect(),
            bends: Vec::new(),
            options: *options,
            slopes: Vec::new(),
        };
        for (i, v) in varied.iter().enumerate() {
            let [low, high] = &v.states;
            let parted = |s: &State| {
                let same = s.relations.len() == out.rigid.relations.len()
                    && (s.relations.iter().zip(&out.rigid.relations))
                        .all(|(a, b)| alike(&a.0, &b.0));
                let measured = std::mem::discriminant(&s.gauge) == std::mem::discriminant(&gauge);
                !(same && measured)
            };
            if parted(low) || parted(high) {
                return Err(NoChain::Other(i));
            }
            let miss = [low, high].map(|s| out.missed(&s.relations, &poses));
            let own: f64 = (out.kept.iter().zip(&weights))
                .map(|(e, l)| l * (miss[1][*e] - miss[0][*e]))
                .sum();
            let measured = high.gauge.value(&poses) - low.gauge.value(&poses);
            out.slopes.push((measured - own) / (2.0 * v.step));
            out.bends.push(out.bend(low, high));
        }
        Ok(out)
    }

    /// The equations of `relations` at `poses`, along the directions of now carried
    /// over to theirs.
    fn missed(&self, relations: &[(Relation, u32)], poses: &[Pose]) -> Vec<f64> {
        let rigid = Rigid {
            bodies: self.rigid.bodies.clone(),
            relations: relations.to_vec(),
            curves: self.rigid.curves.clone(),
        };
        let (mut r, mut owner) = (Vec::new(), Vec::new());
        rigid.residuals(poses, &self.carried(relations, poses), &mut r, &mut owner);
        r
    }

    fn carried(&self, relations: &[(Relation, u32)], poses: &[Pose]) -> Bases {
        let known = self.bases.iter().zip(&self.across);
        let one = |((r, _), (basis, was)): (&(Relation, u32), (&Option<(V3, V3)>, &Option<V3>))| {
            let ((e1, e2), was) = ((*basis)?, (*was)?);
            let now = Rigid::axis_of(r, poses)?;
            // The shortest turn from the one direction to the other.
            let k = cross(was, now);
            let by = 1.0 / (1.0 + dot(was, now)).max(1e-9);
            let turn = |e: V3| {
                let first = cross(k, e);
                let second = scale(cross(k, first), by);
                std::array::from_fn(|i| e[i] + first[i] + second[i])
            };
            Some((turn(e1), turn(e2)))
        };
        relations.iter().zip(known).map(one).collect()
    }

    /// Every number of the relations and of what is measured, in one list.
    fn listed(relations: &mut [(Relation, u32)], gauge: &mut Gauge) -> Vec<f64> {
        let all = relations.iter_mut().flat_map(|(r, _)| numbers(r));
        all.chain(gauge.numbers()).map(|v| *v).collect()
    }

    fn bend(&self, low: &State, high: &State) -> Vec<Bend> {
        let of = |relations: &[(Relation, u32)], mut gauge: Gauge| {
            Self::listed(&mut relations.to_vec(), &mut gauge)
        };
        let now = of(&self.rigid.relations, self.gauge);
        let low = of(&low.relations, low.gauge);
        let high = of(&high.relations, high.gauge);
        let each = now.iter().zip(low.iter().zip(&high)).enumerate();
        let changed = each.filter(|(_, (n, (l, h)))| *l != *n || *h != *n);
        changed
            .map(|(at, (n, (l, h)))| Bend {
                at,
                first: (h - l) / 2.0,
                second: (h + l) / 2.0 - n,
            })
            .collect()
    }

    /// The measured with every size off by `offsets`, the bodies placed anew; `None`:
    /// they cannot be.
    pub fn solved(&self, offsets: &[f64]) -> Option<f64> {
        let mut rigid = self.rigid.clone();
        let mut gauge = self.gauge;
        {
            let of_relations = rigid.relations.iter_mut().flat_map(|(r, _)| numbers(r));
            let mut all: Vec<&mut f64> = of_relations.chain(gauge.numbers()).collect();
            for ((bends, step), offset) in self.bends.iter().zip(&self.steps).zip(offsets) {
                let s = offset / step;
                for b in bends {
                    *all[b.at] += s * b.first + s * s * b.second;
                }
            }
        }
        let length = self.options.length.max(1e-9);
        let (cols, _) = rigid.columns();
        let mut newer: Option<Qrcp> = None;
        let mut before = f64::INFINITY;
        for _ in 0..40 {
            let poses = rigid.poses();
            let missed = self.missed(&rigid.relations, &poses);
            let own: Vec<f64> = self.kept.iter().map(|i| -missed[*i]).collect();
            let most = own.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            if !most.is_finite() {
                return None;
            }
            if most <= self.options.tolerance.max(1e-11) * 10.0 {
                return Some(gauge.value(&poses)).filter(|v| v.is_finite());
            }
            // The equations of now do as long as they bring it down quickly.
            if most > 0.1 * before {
                let bases = self.carried(&rigid.relations, &poses);
                let (_, _, jt) = rigid.linearise(&bases, length);
                let columns: Vec<Vec<f64>> = self.kept.iter().map(|i| jt[*i].clone()).collect();
                let (_, n) = rigid.columns();
                newer = Some(Qrcp::with_tolerance(n, &columns, 1e-9));
            }
            before = most;
            let step = newer.as_ref().unwrap_or(&self.qr).min_norm_solve(&own);
            let next = rigid.poses_at(&step, &cols, length);
            for (body, p) in rigid.bodies.iter_mut().zip(next) {
                body.pose = p;
            }
        }
        None
    }

    /// What one solution costs, about: for a limit on how many are made.
    pub fn work(&self) -> usize {
        let (_, n) = self.rigid.columns();
        (3 * n * self.kept.len()).max(1000)
    }
}

/// The body with the largest part in the motion `way`.
pub(crate) fn freest(rigid: &Rigid, way: &[f64]) -> usize {
    let (cols, _) = rigid.columns();
    let part =
        |c: &Option<usize>| c.map_or(0.0, |c| way[c..c + 6].iter().map(|v| v * v).sum::<f64>());
    let parts: Vec<f64> = cols.iter().map(part).collect();
    let best = (0..parts.len()).max_by(|a, b| parts[*a].total_cmp(&parts[*b]));
    best.unwrap_or(0)
}

#[cfg(test)]
#[path = "rigid_chain_tests.rs"]
mod tests;
