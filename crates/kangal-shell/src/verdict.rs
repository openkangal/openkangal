// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a result at rest can be trusted: balance, what is left of the
//! equations, whether the elements are small enough, and what the theory leaves
//! out for this model.
//!
//! The elements are judged by their energy (Zienkiewicz and Zhu, 1987): the
//! strains of neighbours are averaged at their common corners, and the energy
//! of what the elements lack to that stands for their error.

use crate::element::Frame;
use crate::model::{Model, ShellError};
use crate::parts::Parts;
use crate::rest::Rest;
use crate::smooth::Smooth;
use glam::{DMat3, DVec3};
use kangal_linsolve::SolveError;
use std::fmt;

/// Above these a result is remarked on.
const ROUNDING: f64 = 1e-6;
const COARSE: f64 = 0.1;
/// Shells that take less than this part of the work of the loads move as a stiff
/// body, on springs for one: their strains are rounding, without an error to tell.
const STILL: f64 = 1e-12;
/// Radians: beyond it the change of the shape changes the answer.
const TURNED: f64 = 0.1;
/// The part of the stress in a beam that its twist makes.
const TWISTED: f64 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub enum Remark {
    /// Loads and supports do not cancel; their rest over their size.
    Unbalanced(f64),
    /// What is left of the equations over the loads.
    Inexact(f64),
    /// The estimated error of the shells' energy, as a part of it.
    Coarse(f64),
    /// The largest turn, radians.
    LargeTurn(f64),
    /// A beam with an open section carries a torque. How far it twists hangs on
    /// what its ends do to the warping of its section, which the user has to say.
    OpenTwist {
        beam: usize,
        /// From the centroid to where a force does not twist the section.
        centre: f64,
    },
}

impl fmt::Display for Remark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Remark::Unbalanced(v) => {
                write!(f, "loads and supports differ by {v:.1e} of their size")
            }
            Remark::Inexact(v) => write!(f, "the equations are met only to {v:.1e}"),
            Remark::Coarse(v) => write!(
                f,
                "the shell elements are too large: about {:.0} % error in the energy norm",
                100.0 * v
            ),
            Remark::LargeTurn(v) => write!(
                f,
                "the shape turns by up to {:.0} degrees: a linear solution is no longer enough",
                v.to_degrees()
            ),
            Remark::OpenTwist { beam, centre } => {
                write!(
                    f,
                    "beam {beam} has an open section and is twisted: how far depends on \
                     whether its ends can warp, so check what is said about them"
                )?;
                if *centre > 0.0 {
                    write!(
                        f,
                        ", or load it through its shear centre, {centre:.1} from the centroid"
                    )?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Verdict {
    pub unbalanced: f64,
    pub remainder: f64,
    /// The estimated error of all shells in the energy norm, as a part of it.
    pub error: f64,
    /// The part of `error²` that each shell element has: where to refine.
    pub shells: Vec<f64>,
    pub remarks: Vec<Remark>,
}

impl Verdict {
    pub fn is_good(&self) -> bool {
        self.remarks.is_empty()
    }
}

/// A symmetric tensor in the surface from `11, 22` and twice `12`.
fn tensor(frame: &Frame, v: &[f64]) -> DMat3 {
    let [a, b, _] = *frame;
    let outer = |p: DVec3, q: DVec3| DMat3::from_cols(p * q.x, p * q.y, p * q.z);
    outer(a, a) * v[0] + outer(b, b) * v[1] + (outer(a, b) + outer(b, a)) * (0.5 * v[2])
}

fn in_frame(frame: &Frame, t: &DMat3) -> [f64; 3] {
    let [a, b, _] = *frame;
    [a.dot(*t * a), b.dot(*t * b), 2.0 * a.dot(*t * b)]
}

/// The estimated `error²` of each shell element and the energy of all.
fn errors(model: &Model, rest: &Rest, all: &Parts) -> Result<(Vec<f64>, f64), ShellError> {
    let smooth = Smooth::new(model, &rest.shells);
    // Stretch and curvature.
    let mut mean = vec![[DMat3::ZERO; 2]; smooth.shared.len()];
    for (own, state) in smooth.corners.iter().zip(&rest.shells) {
        for (a, n) in own.iter().enumerate().take(state.corners()) {
            let here = state.corner(a);
            let by = 1.0 / smooth.shared[*n as usize].count;
            for (k, mean) in mean[*n as usize].iter_mut().enumerate() {
                *mean += tensor(&here.frame, &here.strains[3 * k..3 * k + 3]) * by;
            }
        }
    }
    let mut energy = 0.0;
    let mut out = Vec::with_capacity(model.shells.len());
    for (n, (own, state)) in smooth.corners.iter().zip(&rest.shells).enumerate() {
        let c = &all.stiffness[model.shells[n].layers];
        let element = model.element(n, all)?;
        let mut error = 0.0;
        for (s, station) in state.stations.iter().zip(&element.stations) {
            let mut off = [0.0; 8];
            for k in 0..2 {
                let even: DMat3 = (0..element.corners)
                    .map(|a| mean[own[a] as usize][k] * station.shares[a])
                    .fold(DMat3::ZERO, |sum, m| sum + m);
                let even = in_frame(&s.frame, &even);
                for i in 0..3 {
                    off[3 * k + i] = even[i] - s.strains[3 * k + i];
                }
            }
            let work = |e: &[f64; 8]| -> f64 {
                station.weight * c.forces(e).iter().zip(e).map(|(f, e)| f * e).sum::<f64>()
            };
            error += work(&off);
            energy += work(&s.strains);
        }
        out.push(error);
    }
    Ok((out, energy))
}

impl Model {
    /// Judges a result of [`Model::rest`] for this model.
    pub fn judge(&self, rest: &Rest) -> Result<Verdict, ShellError> {
        let stiffness = Parts::new(self)?;
        let (mut shells, energy) = errors(self, rest, &stiffness)?;
        let mut sum: f64 = shells.iter().sum();
        // Both are twice an energy.
        if sum + energy <= STILL * 2.0 * rest.energy.abs() {
            sum = 0.0;
            shells.fill(0.0);
        }
        let error = if sum > 0.0 || sum.is_nan() {
            (sum / (sum + energy)).sqrt()
        } else {
            0.0
        };
        let turn = rest.largest_turn();
        let left = rest.unbalanced + rest.remainder + error + turn;
        if left.is_nan() {
            return Err(ShellError::Solve(SolveError::NoConvergence(left)));
        }
        if sum > 0.0 {
            shells.iter_mut().for_each(|e| *e /= sum);
        }
        let mut remarks = Vec::new();
        if rest.unbalanced > ROUNDING {
            remarks.push(Remark::Unbalanced(rest.unbalanced));
        }
        if rest.remainder > ROUNDING {
            remarks.push(Remark::Inexact(rest.remainder));
        }
        if error > COARSE {
            remarks.push(Remark::Coarse(error));
        }
        if turn > TURNED {
            remarks.push(Remark::LargeTurn(turn));
        }
        for (n, (beam, forces)) in self.beams.iter().zip(&rest.beams).enumerate() {
            let s = &self.bars[beam.bar].section;
            let open = s.twist < 0.1 * (s.second[0] + s.second[1]);
            let own = forces.twist_stress(s, 0.0).max(forces.twist_stress(s, 1.0));
            let all = forces.von_mises(s, 0.0).max(forces.von_mises(s, 1.0));
            if open && own > TWISTED * all {
                let [y, z] = s.shear_centre;
                remarks.push(Remark::OpenTwist {
                    beam: n,
                    centre: y.hypot(z),
                });
            }
        }
        Ok(Verdict {
            unbalanced: rest.unbalanced,
            remainder: rest.remainder,
            error,
            shells,
            remarks,
        })
    }
}
