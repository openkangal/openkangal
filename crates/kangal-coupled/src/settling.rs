// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ground whose water has to go out before it settles (M. A. Biot; equations and the
//! closed layer after A. Merxhani, An introduction to linear poroelasticity). The
//! movements bend inside an element and the pressure is straight there: alike they
//! would give false waves of pressure.

use crate::error::CoupledError;
use crate::held::{check_loose, forces, Load, Movements, Stand, Sum};
use crate::mesh::{Mesh, Side, CORNERS, FOUR};
use crate::strained::{stiffness, strain};
use crate::system::System;
use crate::tensor::{isotropic, times, Six};
use crate::Stopped;
use kangal_field::vec3::{dot, norm, V3};

/// A ground with water in its pores.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// MPa, of the ground without its water.
    pub young: f64,
    pub poisson: f64,
    /// Permeability over the weight of the water, mm⁴/(N·s).
    pub lets: f64,
    /// 1/MPa: what the pores take up beside giving way.
    pub storage: f64,
    /// The share of the pressure of the water that carries (Biot).
    pub share: f64,
}

impl Ground {
    /// MPa, held at the sides.
    fn held(&self) -> f64 {
        let nu = self.poisson;
        self.young * (1.0 - nu) / ((1.0 + nu) * (1.0 - 2.0 * nu))
    }

    /// How fast a pressure spreads, mm²/s.
    pub fn spreads(&self) -> f64 {
        self.lets / (self.storage + self.share * self.share / self.held())
    }

    fn check(&self) -> Result<(), CoupledError> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let good = above(self.young)
            && self.poisson >= 0.0
            && self.poisson < 0.5
            && above(self.lets)
            && self.storage >= 0.0
            && self.storage.is_finite()
            && self.share > 0.0
            && self.share <= 1.0;
        match good {
            true => Ok(()),
            false => Err(CoupledError::bad("the values of the ground cannot be used")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SettlingModel {
    pub mesh: Mesh,
    /// Of each body.
    pub ground: Vec<Ground>,
    pub stands: Vec<Stand>,
    /// They come at time 0 and stay.
    pub loads: Vec<Load>,
    /// Sides the water leaves through without a pressure.
    pub drained: Vec<Side>,
}

/// The ground at one time.
#[derive(Clone, Debug, Default)]
pub struct Settled {
    /// s.
    pub time: f64,
    /// mm, at the nodes.
    pub moved: Vec<V3>,
    /// Of the water above what it was, MPa, at the corners of the mesh.
    pub pressure: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Settling {
    pub steps: Vec<Settled>,
    /// What the ground itself carries at the end, MPa, at the corners of each
    /// element.
    pub carried: Vec<[Six; 4]>,
    /// A first step shorter than this gives a pressure that swings beside the
    /// drained sides, s.
    pub least_step: f64,
}

/// The height of the elements on the drained sides squared over how fast the
/// pressure spreads.
fn least_step(model: &SettlingModel) -> f64 {
    let mesh = &model.mesh;
    let mut sides: Vec<[u32; 3]> = (model.drained.iter())
        .map(|s| {
            let mut own = [s[0], s[1], s[2]];
            own.sort_unstable();
            own
        })
        .collect();
    sides.sort_unstable();
    let mut most = 0.0;
    for (t, own) in mesh.tets.iter().enumerate() {
        for face in kangal_field::TET_FACES {
            let mut corners = face.map(|k| own[k]);
            corners.sort_unstable();
            if sides.binary_search(&corners).is_err() {
                continue;
            }
            let area = norm(mesh.area(&[corners[0], corners[1], corners[2], 0, 0, 0]));
            let height = 3.0 * mesh.element(t).volume / area;
            let ground = &model.ground[mesh.body[t] as usize];
            most = kangal_field::larger(most, height * height / (6.0 * ground.spreads()));
        }
    }
    most
}

/// Values of an element: movements, then the pressure at its corners.
const OWN: usize = 34;

fn on(mesh: &Mesh, t: usize) -> [u32; OWN] {
    let from = 3 * mesh.nodes.len() as u32;
    let own = mesh.tets[t];
    std::array::from_fn(|i| match i < 30 {
        true => 3 * own[i / 3] + (i % 3) as u32,
        false => from + own[i - 30],
    })
}

/// What an element does to its values at once, and per second: the stiffness with
/// the water in it, and the way of the water.
fn matrices(mesh: &Mesh, t: usize, ground: &Ground) -> [Vec<f64>; 2] {
    let e = mesh.element(t);
    let law = isotropic(ground.young, ground.poisson);
    let stiff = stiffness(mesh, t, &law);
    let mut out = [vec![0.0; OWN * OWN], vec![0.0; OWN * OWN]];
    for i in 0..30 {
        out[0][i * OWN..i * OWN + 30].copy_from_slice(&stiff[i * 30..(i + 1) * 30]);
    }
    for l in &FOUR {
        for (a, g) in e.gradients(l).into_iter().enumerate() {
            for (k, g) in g.into_iter().enumerate() {
                for (q, n) in l.iter().enumerate() {
                    let c = 0.25 * e.volume * ground.share * g * n;
                    out[0][(3 * a + k) * OWN + 30 + q] -= c;
                    out[0][(30 + q) * OWN + 3 * a + k] -= c;
                }
            }
        }
    }
    for q in 0..4 {
        for r in 0..4 {
            let at = (30 + q) * OWN + 30 + r;
            let both = if q == r { 2.0 } else { 1.0 };
            out[0][at] -= ground.storage * e.volume * both / 20.0;
            out[1][at] -= ground.lets * e.volume * dot(e.slopes[q], e.slopes[r]);
        }
    }
    out
}

/// The ground from the moment the loads come until `end` s, in `steps` even steps:
/// the first one backwards, the others with the two states before (order 2).
pub fn settling(
    model: &SettlingModel,
    end: f64,
    steps: usize,
    stopped: Stopped,
) -> Result<Settling, CoupledError> {
    let mesh = &model.mesh;
    if mesh.body.iter().any(|b| *b as usize >= model.ground.len()) {
        return Err(CoupledError::bad("an element is in no body"));
    }
    model.ground.iter().try_for_each(Ground::check)?;
    if !(end > 0.0 && end.is_finite()) || steps == 0 {
        return Err(CoupledError::bad("the end time or the number of steps"));
    }
    let mut is_dry = vec![false; mesh.corners()];
    for s in &model.drained {
        s[..3].iter().for_each(|n| is_dry[*n as usize] = true);
    }
    let (piece, pieces) = mesh.pieces(|_| true);
    let is_drained = |p: usize| (0..is_dry.len()).any(|n| is_dry[n] && piece[n] as usize == p);
    if !(0..pieces).all(is_drained) {
        return Err(CoupledError::bad(
            "the water has no way out: add Drained Faces to every body, or join the bodies",
        ));
    }
    let moved = Movements::new(mesh, &model.stands, false)?;
    let (mut of, mut count) = (moved.of, moved.count);
    for dry in &is_dry {
        of.push(match dry {
            true => Sum::default(),
            false => {
                count += 1;
                Sum::of(count - 1)
            }
        });
    }
    let elements: Vec<Vec<u32>> = (0..mesh.tets.len()).map(|t| on(mesh, t).to_vec()).collect();
    let system = System::new(of, count, &elements)?;
    let (mut held, mut flows) = (system.numbers(), system.numbers());
    for (t, on) in elements.iter().enumerate() {
        if t % 1024 == 0 && stopped() {
            return Err(CoupledError::Stopped);
        }
        let own = matrices(mesh, t, &model.ground[mesh.body[t] as usize]);
        system.add(&mut held, on, &own[0]);
        system.add(&mut flows, on, &own[1]);
    }
    let applied = forces(mesh, &model.loads)?;
    let nodes = 3 * mesh.nodes.len();
    let mut pushed = applied.clone();
    pushed.resize(system.of.len(), 0.0);
    let pushed = system.gathered(&pushed);
    let step = end / steps as f64;
    let factor = |a: f64| {
        let each = held.values.iter().zip(&flows.values);
        let values: Vec<f64> = each.map(|(k, f)| k + step / a * f).collect();
        system.factor_real(&values, stopped)
    };
    let mut out = Settling {
        least_step: least_step(model),
        ..Settling::default()
    };
    // All the values of the last two states.
    let mut last = [vec![0.0; system.of.len()], vec![0.0; system.of.len()]];
    let mut ready = factor(1.0)?;
    for n in 1..=steps {
        if stopped() {
            return Err(CoupledError::Stopped);
        }
        let a = if n == 1 { 1.0 } else { 1.5 };
        if n == 2 {
            ready = factor(a)?;
        }
        let from: Vec<f64> = (last[0].iter().zip(&last[1]))
            .map(|(x, y)| if n == 1 { *x } else { (2.0 * x - 0.5 * y) / a })
            .collect();
        // What the water had taken up.
        let mut known = vec![0.0; system.of.len()];
        for (t, on) in elements.iter().enumerate() {
            let own = &matrices(mesh, t, &model.ground[mesh.body[t] as usize])[0];
            for q in 30..OWN {
                let row = own[q * OWN..(q + 1) * OWN].iter().zip(on);
                known[on[q] as usize] += row.map(|(k, b)| k * from[*b as usize]).sum::<f64>();
            }
        }
        let mut right = system.gathered(&known);
        for ((r, p), given) in right.iter_mut().zip(&pushed).zip(&held.right) {
            *r += p + given;
        }
        let x = system.spread(&ready.solve_real(&right)?, true);
        out.steps.push(Settled {
            time: step * n as f64,
            moved: x[..nodes]
                .chunks_exact(3)
                .map(|c| [c[0], c[1], c[2]])
                .collect(),
            pressure: x[nodes..].to_vec(),
        });
        last = [x, std::mem::take(&mut last[0])];
    }
    let end = &last[0];
    let mut missing: Vec<f64> = applied.iter().map(|f| -f).collect();
    for (t, on) in elements.iter().enumerate() {
        let own = &matrices(mesh, t, &model.ground[mesh.body[t] as usize])[0];
        for i in 0..30 {
            let row = own[i * OWN..(i + 1) * OWN].iter().zip(on);
            missing[on[i] as usize] += row.map(|(k, b)| k * end[*b as usize]).sum::<f64>();
        }
    }
    check_loose(&moved.loose, &missing, &applied)?;
    if let Some(s) = out.steps.last() {
        let carried = (0..mesh.tets.len()).map(|t| {
            let ground = &model.ground[mesh.body[t] as usize];
            let law = isotropic(ground.young, ground.poisson);
            CORNERS.map(|l| times(&law, &strain(mesh, t, &l, &s.moved)))
        });
        out.carried = carried.collect();
    }
    Ok(out)
}
