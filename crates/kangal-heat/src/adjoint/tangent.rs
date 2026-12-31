// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the rounds of the solution leave out of `-dR/dT`: they take
//! conductivity, films and emissivity as they are at the temperatures so far.

use crate::error::HeatError;
use crate::model::{Conductivity, FaceAction};
use crate::steady::BEGINNING;
use crate::system::System;
use crate::vec3::{add, dot, V3};
use crate::STEFAN_BOLTZMANN;
use kangal_field::tet::Tet;
use kangal_linsolve::{Coo, Csr};

/// The change per K of the matrix of the material times `slope`.
fn conducted(law: &Conductivity, t: f64, slope: V3, at: V3) -> V3 {
    let mut out = [0.0; 3];
    match law {
        Conductivity::Same(c) => add(&mut out, c.slope(t), slope),
        Conductivity::Along { values, .. } | Conductivity::Round { values, .. } => {
            for (axis, value) in law.axes(at).iter().flatten().zip(values) {
                add(&mut out, value.slope(t) * dot(*axis, slope), *axis);
            }
        }
    }
    out
}

/// How the heat a condition brings changes with the temperature of the
/// surface through its coefficient alone, mW/(mm²·K).
fn through_coefficient(action: &FaceAction, t: f64) -> f64 {
    match action {
        FaceAction::Convection { film, around } => {
            film.slope(BEGINNING, t) * (around.at(BEGINNING) - t)
        }
        FaceAction::Radiation { emissivity, around } => {
            let whole = around.at(BEGINNING).powi(4) - t.powi(4);
            emissivity.slope(BEGINNING, t) * STEFAN_BOLTZMANN * whole
        }
        _ => 0.0,
    }
}

fn follows(action: &FaceAction) -> bool {
    match action {
        FaceAction::Convection { film: by, .. } | FaceAction::Radiation { emissivity: by, .. } => {
            by.follows_temperature()
        }
        _ => false,
    }
}

/// The rest, with rows and columns changed over; none: nothing is left out.
pub(super) fn rest(system: &System, t: &[f64]) -> Result<Option<Csr>, HeatError> {
    let body = &system.model.bodies[0];
    let law = &body.material.conductivity;
    let acting = system.model.conditions.iter().zip(&system.surfaces);
    let mut acting = acting.filter(|(c, _)| follows(&c.action)).peekable();
    if law.is_constant() && acting.peek().is_none() {
        return Ok(None);
    }
    let mut out = Coo::new(system.size(), system.size());
    let block = &body.mesh.blocks[0];
    for e in 0..block.len() {
        if law.is_constant() {
            break;
        }
        let (tet, conn) = (Tet::of(&body.mesh, e), block.element(e));
        for (l, w) in law.rule(&tet) {
            let p = tet.at(l).ok_or_else(|| HeatError::BadElement {
                body: body.name.clone(),
                element: e,
            })?;
            let (mut slope, mut warm) = ([0.0; 3], 0.0);
            for (a, n) in conn.iter().enumerate() {
                add(&mut slope, t[*n as usize], p.gradient[a]);
                warm += p.n[a] * t[*n as usize];
            }
            let flux = conducted(law, warm, slope, tet.place(l));
            for (a, i) in conn.iter().enumerate() {
                let own = w * p.volume * dot(p.gradient[a], flux);
                for (b, j) in conn.iter().enumerate() {
                    out.push(*j as usize, *i as usize, own * p.n[b]);
                }
            }
        }
    }
    for (c, (faces, _)) in acting {
        for f in faces {
            let warm = f.pick(t);
            for p in &f.points {
                let own = -p.area * through_coefficient(&c.action, p.value(&warm));
                for (a, i) in f.nodes().iter().enumerate() {
                    for (b, j) in f.nodes().iter().enumerate() {
                        out.push(*j as usize, *i as usize, own * p.n[a] * p.n[b]);
                    }
                }
            }
        }
    }
    Ok(Some(out.to_csr()))
}
