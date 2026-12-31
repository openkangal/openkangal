// SPDX-License-Identifier: AGPL-3.0-or-later
//! Something that wanders into the bodies, as moisture into plastics (after J. Crank).
//! Where two materials meet the content jumps; what is even across is how full
//! each is, so that is what is found.

mod coarse;

pub use coarse::coarse;

use crate::error::CoupledError;
use crate::held::Sum;
use crate::mesh::{Mesh, Side};
use crate::system::System;
use crate::tensor::Six;
use crate::Stopped;
use kangal_field::vec3::dot;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soaks {
    /// How fast it spreads, mm²/s.
    pub spreads: f64,
    /// The most it takes up, as a share.
    pub most: f64,
    /// Strain for a share of 1.
    pub swells: f64,
}

impl Soaks {
    /// Of a body that takes nothing up, as one of metal.
    pub const NOTHING: Soaks = Soaks {
        spreads: 0.0,
        most: 0.0,
        swells: 0.0,
    };
}

#[derive(Clone, Debug)]
pub struct MoistureModel {
    pub mesh: Mesh,
    /// Of each body.
    pub bodies: Vec<Soaks>,
    /// How full everything is at the start, 0 to 1.
    pub start: f64,
    /// Sides kept so full.
    pub wet: Vec<(Vec<Side>, f64)>,
}

#[derive(Clone, Debug, Default)]
pub struct Soaked {
    /// s.
    pub time: f64,
    /// How full it is, at the corners of the mesh.
    pub full: Vec<f64>,
    /// The share times the volume of each body, mm³.
    pub taken: Vec<f64>,
}

/// The two stages of a step: order 2, and what is infinitely fast is forgotten.
const STAGE: f64 = 1.0 - std::f64::consts::FRAC_1_SQRT_2;

/// The states from 0 to `end` s. The steps grow evenly, since the first moments
/// change most.
pub fn moisture(
    model: &MoistureModel,
    end: f64,
    steps: usize,
    stopped: Stopped,
) -> Result<Vec<Soaked>, CoupledError> {
    let mesh = &model.mesh;
    let above = |v: f64| v > 0.0 && v.is_finite();
    let is_share = |v: f64| (0.0..=1.0).contains(&v);
    let good = |s: &Soaks| {
        *s == Soaks::NOTHING || above(s.spreads) && above(s.most) && s.swells.is_finite()
    };
    if mesh.body.iter().any(|b| *b as usize >= model.bodies.len())
        || !model.bodies.iter().all(good)
        || !is_share(model.start)
        || !model.wet.iter().all(|w| is_share(w.1))
    {
        return Err(CoupledError::bad("the values of what soaks cannot be used"));
    }
    if !above(end) || steps == 0 {
        return Err(CoupledError::bad("the end time or the number of steps"));
    }
    // Where nothing is taken up nothing changes.
    let mut given = vec![Some(model.start); mesh.corners()];
    for (t, b) in mesh.tets.iter().zip(&mesh.body) {
        if model.bodies[*b as usize].most > 0.0 {
            t[..4].iter().for_each(|n| given[*n as usize] = None);
        }
    }
    if given.iter().all(Option::is_some) {
        return Err(CoupledError::bad("no body takes moisture up"));
    }
    let mut is_wet = false;
    for (sides, full) in &model.wet {
        for n in sides.iter().flat_map(|s| &s[..3]) {
            is_wet |= given[*n as usize].is_none();
            given[*n as usize] = Some(*full);
        }
    }
    if !is_wet {
        return Err(CoupledError::bad("no face is wet: nothing comes in"));
    }
    let mut count = 0;
    // Of the speeds, which are 0 where it is given.
    let of = given.iter().map(|g| match g {
        Some(_) => Sum::default(),
        None => {
            count += 1;
            Sum::of(count - 1)
        }
    });
    let of: Vec<Sum> = of.collect();
    let elements: Vec<Vec<u32>> = mesh.tets.iter().map(|t| t[..4].to_vec()).collect();
    let system = System::new(of, count, &elements)?;
    // What the bodies take up stands at the nodes alone: so the first steps swing
    // least beside the wet faces.
    let (mut holds, mut spreads) = (system.numbers(), system.numbers());
    for (t, on) in elements.iter().enumerate() {
        let own = &model.bodies[mesh.body[t] as usize];
        let e = mesh.element(t);
        let (mut m, mut k) = ([0.0; 16], [0.0; 16]);
        for a in 0..4 {
            m[5 * a] = 0.25 * own.most * e.volume;
            for b in 0..4 {
                k[4 * a + b] = own.spreads * own.most * e.volume * dot(e.slopes[a], e.slopes[b]);
            }
        }
        system.add(&mut holds, on, &m);
        system.add(&mut spreads, on, &k);
    }
    let taken = |full: &[f64]| {
        let mut out = vec![0.0; model.bodies.len()];
        for (t, on) in elements.iter().enumerate() {
            let b = mesh.body[t] as usize;
            let mean: f64 = on.iter().map(|n| 0.25 * full[*n as usize]).sum();
            out[b] += model.bodies[b].most * mesh.element(t).volume * mean;
        }
        out
    };
    let mut full: Vec<f64> = given.iter().map(|g| g.unwrap_or(model.start)).collect();
    // What flows out of each node.
    let flows = |full: &[f64]| {
        let mut out = vec![0.0; full.len()];
        for (t, on) in elements.iter().enumerate() {
            let own = &model.bodies[mesh.body[t] as usize];
            let e = mesh.element(t);
            let mut slope = [0.0; 3];
            for (n, g) in on.iter().zip(e.slopes) {
                kangal_field::vec3::add(&mut slope, full[*n as usize], g);
            }
            for (n, g) in on.iter().zip(e.slopes) {
                out[*n as usize] -= own.spreads * own.most * e.volume * dot(slope, g);
            }
        }
        system.gathered(&out)
    };
    let mut out = vec![Soaked {
        time: 0.0,
        taken: taken(&vec![model.start; full.len()]),
        full: full.clone(),
    }];
    let time = |n: usize| end * (n as f64 / steps as f64).powi(2);
    for n in 1..=steps {
        if stopped() {
            return Err(CoupledError::Stopped);
        }
        let step = time(n) - time(n - 1);
        let each = holds.values.iter().zip(&spreads.values);
        let values: Vec<f64> = each.map(|(m, k)| m + STAGE * step * k).collect();
        let factor = system.factor_real(&values, stopped)?;
        let speed = |full: &[f64]| -> Result<Vec<f64>, CoupledError> {
            Ok(system.spread(&factor.solve_real(&flows(full))?, false))
        };
        let first = speed(&full)?;
        let on: Vec<f64> = (full.iter().zip(&first))
            .map(|(f, v)| f + (1.0 - STAGE) * step * v)
            .collect();
        let second = speed(&on)?;
        for ((full, f), v) in full.iter_mut().zip(&on).zip(&second) {
            *full = f + STAGE * step * v;
        }
        out.push(Soaked {
            time: time(n),
            taken: taken(&full),
            full: full.clone(),
        });
    }
    Ok(out)
}

/// The free strain at the corners of each element with `full` at its nodes.
pub fn swollen(model: &MoistureModel, full: &[f64]) -> Vec<[Six; 4]> {
    let each = model.mesh.tets.iter().zip(&model.mesh.body);
    let one = |(t, b): (&[u32; 10], &u32)| {
        let own = &model.bodies[*b as usize];
        std::array::from_fn(|k| {
            let more = own.most * (full[t[k] as usize] - model.start);
            let s = own.swells * more;
            [s, s, s, 0.0, 0.0, 0.0]
        })
    };
    each.map(one).collect()
}
