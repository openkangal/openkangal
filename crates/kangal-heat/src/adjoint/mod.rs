// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a result of a steady state changes with the shape
//! (docs/design/adjoint.md, "Heat").
//!
//! With the balance `R(T, x) = 0` of the nodes at `x`, a result `J(T, x)`
//! and the adjoint `w` from `(-dR/dT)^T w = dJ/dT` (0 where the temperature
//! is given), `dJ/dx = (partial J)/(partial x) + (partial)/(partial x) w·R`.
//! `dR/dT` has all that follows the temperature: conductivity, films and
//! radiation. A conductivity that does so takes away the symmetry.

mod hottest;
mod mean;
mod shape;
mod tangent;

pub use hottest::{hottest, Hottest};
pub use mean::{mean, Mean};

use crate::equations::Equations;
use crate::model::{FaceAction, HeatModel, Strength};
use crate::steady::BEGINNING;
use crate::system::{Assembled, System};
use crate::{HeatError, SolveOptions};

/// How far the remainder falls.
const LEFT: f64 = 1e-11;

/// What of `model` changes with the shape in a way that is not followed; in
/// words that go on after "how".
pub fn not_followed(model: &HeatModel) -> Option<&'static str> {
    let joined = model.contacts.len() + model.rods.len() + model.enclosures.len();
    if model.bodies.len() != 1 || joined > 0 {
        return Some("the heat between bodies or surfaces that face each other");
    }
    if !model.bodies[0].mesh.blocks.iter().all(|b| b.ty.is_tet()) {
        return Some("the heat in a mesh with bricks, wedges or pyramids");
    }
    if !model.coats.is_empty() {
        return Some("the heat through thin layers");
    }
    if !model.switches.is_empty() {
        return Some("a load that is regulated by a temperature");
    }
    let warm = |s: &crate::HeatSource| matches!(s.strength, Strength::ByTemperature(_));
    if model.sources.iter().any(warm) {
        return Some("heat that follows the temperature");
    }
    let given = |s: &crate::HeatSource| matches!(s.strength, Strength::AtNodes(_));
    if model.sources.iter().any(given) {
        return Some("heat that another computation makes inside the body");
    }
    if !model.bodies[0].material.conductivity.is_straight() {
        return Some("a conductivity whose directions turn with the place");
    }
    (model.conditions.iter()).find_map(|c| match c.action {
        FaceAction::NaturalConvection { .. } => Some("a film of still air"),
        FaceAction::Spot(_) => Some("the heat of a moving spot"),
        FaceAction::Stream(_) => Some("a stream that grows warmer on its way"),
        FaceAction::ConvectionBy(_) | FaceAction::ConvectionOver(_) => {
            Some("a film that differs from place to place")
        }
        FaceAction::TemperatureBy(..) | FaceAction::FluxBy(..) => {
            Some("a temperature or a heat that differs from place to place")
        }
        FaceAction::Temperature(_)
        | FaceAction::Flow(_)
        | FaceAction::Flux(_)
        | FaceAction::Convection { .. }
        | FaceAction::Radiation { .. } => None,
    })
}

/// The change of a result with the place of each node through the
/// temperatures. `temperature`: the steady state of the one body of `model`;
/// `by_temperature`: how the result changes with it at each node.
pub fn by_place(
    model: &HeatModel,
    temperature: &[f64],
    by_temperature: &[f64],
    options: &SolveOptions,
) -> Result<Vec<[f64; 3]>, HeatError> {
    crate::check::check(model)?;
    if let Some(what) = not_followed(model) {
        return Err(HeatError::BadValue(what.into()));
    }
    let system = System::new(model, options.stopped)?;
    if [temperature.len(), by_temperature.len()] != [system.size(); 2] {
        return Err(HeatError::BadValue("the number of temperatures".into()));
    }
    let mut near = Assembled {
        matrix: Vec::new(),
        load: Vec::new(),
        couplings: Vec::new(),
    };
    system.assemble(BEGINNING, temperature, None, options.stopped, &mut near)?;
    let rest = tangent::rest(&system, temperature)?;
    let mut equations = Equations::new(&system.pattern, &system.holds, options)?;
    let weight = match rest {
        None => equations.solve(&near, by_temperature)?,
        Some(rest) => {
            let times = |x: &[f64], y: &mut [f64]| rest.matvec(x, y);
            equations.solve_with(&near.matrix, Some((&times, LEFT)), by_temperature)?
        }
    };
    if (options.stopped)() {
        return Err(HeatError::Stopped);
    }
    shape::by_place(&system, temperature, &weight)
}
