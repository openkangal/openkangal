// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part leaves its plate (docs/design/additive.md, "Off the plate"):
//! what plate and supports held is let go, at once or cut by cut, and the
//! part springs into a shape in which its stresses are balanced. Where it is
//! bent back so far that it yields again, it does; then the order of the cuts
//! counts.

use crate::build::{Filled, Sum, TOLERANCE};
use crate::plastic::Yield;
use crate::{Built, Grid, PrintError, State};
use glam::{DMat3, DVec3};
use kangal_topology::elastic::{ElasticError, Force, Hold, Model, Solver};

/// Forces under this part of the largest are rounding.
const NOTHING: f64 = 1e-9;
/// What a cut held is let go in these parts of what is left, so that what
/// yields on the way is seen: a quarter of the whole each.
const PARTS: [f64; 4] = [0.25, 1.0 / 3.0, 0.5, 1.0];

/// What still holds the part.
#[derive(Clone, Debug, PartialEq)]
pub enum Stays {
    /// Nothing: it is cut off all round.
    Nothing,
    /// These nodes of the grid stay where the plate has them.
    At(Vec<usize>),
}

/// What is cut first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// Plate and supports are gone in one go.
    #[default]
    AtOnce,
    /// The supports come off while the part stands on its plate.
    SupportsFirst,
    /// Part and supports come off the plate together.
    PlateFirst,
}

/// The side the blade comes from, and in how many cuts it goes through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blade {
    /// Along x (0) or y (1) of the printer.
    pub axis: usize,
    /// From the far end back.
    pub back: bool,
    pub cuts: usize,
}

/// How the part comes off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cut {
    pub order: Order,
    /// `None`: the plate lets go everywhere at once.
    pub blade: Option<Blade>,
}

/// The part cut off, its supports taken away.
#[derive(Clone, Debug, PartialEq)]
pub struct Released {
    /// Measured from the shape it was to have; cut off all round it lies as
    /// near to that as it can.
    pub state: State,
    /// How far each node went on its own when the part was cut, mm.
    pub sprung: Vec<DVec3>,
    /// By which part of the yield the worst stress stayed over it.
    pub over: f64,
    /// The forces the part has on its nodes.
    pub(crate) inner: Vec<DVec3>,
}

/// One cut: what is left, and what holds it afterwards.
struct Stage {
    with_supports: bool,
    held: Held,
}

enum Held {
    /// These nodes of the plate.
    Plate(Vec<usize>),
    /// Nothing but what stays for good.
    Free,
}

/// How much of cubes touches each node.
pub(crate) fn weights(model: &Model, share: &[f32]) -> Vec<f64> {
    let mut out = vec![0f64; model.node_count()];
    for (e, v) in share.iter().enumerate().filter(|(_, v)| **v > 0.0) {
        for n in model.corner_nodes(e) {
            out[n] += f64::from(*v);
        }
    }
    out
}

/// What holds a body for good once it is cut off.
pub(crate) fn holds(
    model: &Model,
    is_there: &[f64],
    stays: &Stays,
) -> Result<Vec<Hold>, PrintError> {
    let Stays::At(held) = stays else {
        return Ok(three_points(model, is_there));
    };
    let own = held.iter().copied();
    let nodes: Vec<usize> = own
        .filter(|n| is_there.get(*n).is_some_and(|v| *v > 0.0))
        .collect();
    if nodes.is_empty() {
        return Err(PrintError::Value("what stays on the plate"));
    }
    Ok(vec![Hold {
        nodes,
        axes: [true; 3],
    }])
}

impl Grid {
    /// The nodes of the grid on the faces `tris` of the part.
    pub fn nodes_on(&self, tris: &[[DVec3; 3]]) -> Vec<usize> {
        let step = 0.45 * self.frame.cell;
        let [nx, ny, nz] = self.frame.dims;
        let most = DVec3::new(nx as f64, ny as f64, nz as f64);
        let mut out = Vec::new();
        for t in tris {
            let [a, b, c] = t.map(|p| (self.there(p) - self.frame.origin) / self.frame.cell);
            let long = (b - a).length().max((c - a).length()) * self.frame.cell;
            let n = (long / step).ceil().max(1.0) as usize;
            for i in 0..=n {
                for j in 0..=n - i {
                    let (s, t) = (i as f64 / n as f64, j as f64 / n as f64);
                    let p = (a + (b - a) * s + (c - a) * t).round();
                    let p = p.clamp(DVec3::ZERO, most);
                    let [x, y, z] = p.to_array().map(|v| v as usize);
                    out.push(x + (nx + 1) * (y + (ny + 1) * z));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

impl Cut {
    /// The cuts through the plate under a body with these nodes on it: what
    /// each leaves held, `kept` always.
    fn through(&self, grid: &Grid, is_there: &[f64], kept: &[usize]) -> Vec<Vec<usize>> {
        let Some(blade) = self.blade else {
            return Vec::new();
        };
        let [nx, ny, _] = grid.frame.dims;
        let place = |n: usize| match blade.axis {
            0 => n % (nx + 1),
            _ => n / (nx + 1),
        };
        let level = (nx + 1) * (ny + 1);
        let on: Vec<usize> = (0..level).filter(|n| is_there[*n] > 0.0).collect();
        let (Some(lo), Some(hi)) = (
            on.iter().map(|n| place(*n)).min(),
            on.iter().map(|n| place(*n)).max(),
        ) else {
            return Vec::new();
        };
        let mut out: Vec<Vec<usize>> = Vec::new();
        for i in 1..blade.cuts {
            let way = (hi - lo) as f64 * i as f64 / blade.cuts as f64;
            let is_left = |n: &usize| match blade.back {
                false => place(*n) as f64 > lo as f64 + way,
                true => (place(*n) as f64) < hi as f64 - way,
            };
            let left: Vec<usize> = on
                .iter()
                .copied()
                .filter(|n| is_left(n) || kept.contains(n))
                .collect();
            // One row of nodes is a hinge: it goes with the last cut.
            let first = left.first().map(|n| place(*n));
            if left.iter().all(|n| Some(place(*n)) == first) {
                break;
            }
            if out.last().is_none_or(|before| before.len() > left.len()) {
                out.push(left);
            }
        }
        out
    }
}

impl Built {
    /// Cuts the part of `grid` off in one go.
    pub fn release(
        &self,
        grid: &Grid,
        stays: &Stays,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Released, PrintError> {
        self.release_by(grid, stays, &Cut::default(), stopped)
    }

    /// Cuts the part of `grid` off as `cut` says.
    pub fn release_by(
        &self,
        grid: &Grid,
        stays: &Stays,
        cut: &Cut,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Released, PrintError> {
        let loose = grid.loose();
        if loose > 1 {
            return Err(PrintError::Loose(loose));
        }
        let model = Model::new(grid.frame);
        let is_part = weights(&model, &grid.part);
        let has_supports = self.whole.is_some();
        let all = grid.laid(grid.part.len());
        let is_there = weights(&model, &all);
        let kept: &[usize] = match stays {
            Stays::Nothing => &[],
            Stays::At(nodes) => nodes,
        };
        let stage = |with_supports: bool| {
            move |held: Vec<usize>| Stage {
                with_supports,
                held: Held::Plate(held),
            }
        };
        let mut stages = Vec::new();
        match cut.order {
            Order::AtOnce => {}
            Order::SupportsFirst => {
                if has_supports {
                    let level = (grid.frame.dims[0] + 1) * (grid.frame.dims[1] + 1);
                    let on = (0..level).filter(|n| is_part[*n] > 0.0).collect::<Vec<_>>();
                    // A part that only hangs in its supports has no foot.
                    if !on.is_empty() {
                        stages.push(stage(false)(on));
                    }
                }
                stages.extend(
                    cut.through(grid, &is_part, kept)
                        .into_iter()
                        .map(stage(false)),
                );
            }
            Order::PlateFirst => {
                let cuts = cut.through(grid, &is_there, kept);
                stages.extend(cuts.into_iter().map(stage(has_supports)));
                if has_supports {
                    stages.push(Stage {
                        with_supports: true,
                        held: Held::Free,
                    });
                }
            }
        }
        stages.push(Stage {
            with_supports: false,
            held: Held::Free,
        });
        let in_parts = cut.order != Order::AtOnce && self.yields.is_some();
        let mut sum = Sum {
            state: self.last.clone(),
            inner: self.inner.clone(),
            whole: self.whole.clone(),
        };
        let mut over = 0f64;
        for stage in stages {
            let (share, on) = match stage.with_supports {
                true => (&all, &is_there),
                false => (&grid.part, &is_part),
            };
            if !stage.with_supports {
                sum.whole = None;
                // The supports are gone.
                for (stress, part) in sum.state.stress.iter_mut().zip(&grid.part) {
                    if *part == 0.0 {
                        *stress = [0.0; 6];
                    }
                }
            }
            let mut model = Model::new(grid.frame);
            model.holds = match stage.held {
                Held::Plate(nodes) => vec![Hold {
                    nodes,
                    axes: [true; 3],
                }],
                Held::Free => holds(&model, on, stays)?,
            };
            let body = Filled {
                part: &grid.part,
                laid: stage.with_supports.then_some(&all[..]),
                share,
            };
            over = over.max(self.let_go(&mut sum, &model, body, on, in_parts, stopped)?);
        }
        let mut state = sum.state;
        let before = state.moved.iter().zip(&self.last.moved);
        let sprung = before.map(|(now, then)| *now - *then).collect();
        only_part(&model, &is_part, stays, &mut state.moved);
        Ok(Released {
            state,
            sprung,
            over,
            inner: sum.inner,
        })
    }

    /// The body goes where its inner forces take it with the holds of
    /// `model`. By which part of the yield the worst stress stays over it.
    fn let_go(
        &self,
        sum: &mut Sum,
        model: &Model,
        body: Filled,
        on: &[f64],
        in_parts: bool,
        stopped: &dyn Fn() -> bool,
    ) -> Result<f64, PrintError> {
        let solver = Solver::new(model, &[self.material])?;
        let shares = [body.share.to_vec()];
        let mut ready = solver.prepare(&shares, stopped)?;
        let most = self.inner.iter().fold(0f64, |m, f| m.max(f.length()));
        let parts: &[f64] = if in_parts { &PARTS } else { &[1.0] };
        let mut over = 0.0;
        for part in parts {
            let inner = match body.laid {
                Some(_) => sum.whole.as_ref().unwrap_or(&sum.inner),
                None => &sum.inner,
            };
            let own = inner.iter().enumerate();
            let force = Force {
                on: own
                    .filter(|(n, f)| on[*n] > 0.0 && f.length() > NOTHING * most)
                    .map(|(n, f)| (n, -*f * *part))
                    .collect(),
            };
            match ready.solve(&force, None, TOLERANCE, stopped) {
                Ok(u) => sum.follow(&solver, body, &u),
                // It had no stress in it.
                Err(ElasticError::NoForce) => break,
                Err(e) => return Err(e.into()),
            }
            if let Some(yields) = self.yields {
                let own = |e: usize| -> Option<Yield> { (body.share[e] > 0.0).then_some(yields) };
                over = sum.settle(&mut ready, &solver, body, &own, stopped)?;
            }
        }
        Ok(over)
    }
}

/// What is no part has no way; cut off all round the part is laid back.
pub(crate) fn only_part(model: &Model, is_part: &[f64], stays: &Stays, moved: &mut [DVec3]) {
    for (moved, part) in moved.iter_mut().zip(is_part) {
        if *part == 0.0 {
            *moved = DVec3::ZERO;
        }
    }
    if *stays == Stays::Nothing {
        lay_back(model, is_part, moved);
    }
}

/// Three nodes of the part, far from each other, that hold it as a whole and
/// against nothing else.
fn three_points(model: &Model, is_part: &[f64]) -> Vec<Hold> {
    // Corners of cubes that are full, where there are some.
    let most = is_part.iter().copied().fold(0.0, kangal_field::larger);
    let good: Vec<usize> = (0..is_part.len())
        .filter(|n| is_part[*n] > 0.0 && is_part[*n] >= 0.12 * most)
        .collect();
    let farthest = |far: &dyn Fn(DVec3) -> f64| {
        let best = |a: &usize, b: &usize| far(model.node(*a)).total_cmp(&far(model.node(*b)));
        good.iter().copied().max_by(best).unwrap_or(0)
    };
    let a = farthest(&|p| -(p.x + p.y + p.z));
    let from = model.node(a);
    let b = farthest(&|p| (p - from).length());
    let along = (model.node(b) - from).normalize_or(DVec3::X);
    let c = farthest(&|p| (p - from).cross(along).length());
    let side = (model.node(c) - from).cross(along);
    // `b` may not turn about the two axes most square to the line, `c` not
    // about the line itself.
    let biggest = |d: DVec3| {
        let d = d.abs().to_array();
        (0..3).fold(0, |m, i| if d[i] > d[m] { i } else { m })
    };
    let own = biggest(along);
    let mut second = [true; 3];
    second[own] = false;
    // About the line, a node beside it moves along `side`.
    let mut third = [false; 3];
    third[biggest(side)] = true;
    vec![
        Hold {
            nodes: vec![a],
            axes: [true; 3],
        },
        Hold {
            nodes: vec![b],
            axes: second,
        },
        Hold {
            nodes: vec![c],
            axes: third,
        },
    ]
}

/// Takes the way and the turn of the part as a whole out of `moved` (least
/// squares, small turns).
fn lay_back(model: &Model, weight: &[f64], moved: &mut [DVec3]) {
    let all = || (0..weight.len()).filter(|n| weight[*n] > 0.0);
    let whole: f64 = all().map(|n| weight[n]).sum();
    let mean =
        |of: &dyn Fn(usize) -> DVec3| all().map(|n| of(n) * weight[n]).sum::<DVec3>() / whole;
    let middle = mean(&|n| model.node(n));
    let way = mean(&|n| moved[n]);
    let mut inertia = DMat3::ZERO;
    let mut turned = DVec3::ZERO;
    for n in all() {
        let r = model.node(n) - middle;
        inertia += weight[n]
            * (DMat3::from_diagonal(DVec3::splat(r.length_squared()))
                - DMat3::from_cols(r * r.x, r * r.y, r * r.z));
        turned += weight[n] * r.cross(moved[n] - way);
    }
    let turn = inertia.inverse() * turned;
    let turn = if turn.is_finite() { turn } else { DVec3::ZERO };
    for n in 0..weight.len() {
        if weight[n] > 0.0 {
            let r = model.node(n) - middle;
            moved[n] -= way + turn.cross(r);
        }
    }
}
