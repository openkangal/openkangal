// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refuses what cannot be computed on a slice, with the name of what is wrong.

use super::{Extent, SliceModel};
use crate::check::{action, material};
use crate::{FaceAction, HeatError, Strength};

type Checked = Result<(), HeatError>;

pub(super) fn check(model: &SliceModel) -> Checked {
    let mesh = match model.extent.is_round() {
        true => model.mesh.check_round(),
        false => model.mesh.check(),
    };
    mesh.map_err(|fault| HeatError::BadValue(format!("the slice: {fault}; so it")))?;
    let count = model.mesh.body_count();
    if model.bodies.len() < count {
        return Err(HeatError::BadReference(format!(
            "the material of body {}",
            model.bodies.len()
        )));
    }
    if let Extent::Thick(all) = &model.extent {
        let good = all.iter().all(|t| *t > 0.0 && t.is_finite());
        if all.len() != model.bodies.len() || !good {
            return Err(HeatError::BadValue("the thickness of the bodies".into()));
        }
    }
    let mut bodies = model.bodies.iter();
    bodies.try_for_each(|b| material(&b.name, &b.material))?;
    for c in &model.conditions {
        let there = |l: &String| model.mesh.sides.get(l).is_some_and(|s| !s.is_empty());
        if let Some(line) = c.lines.iter().find(|l| !there(l)) {
            let words = format!("{}: the line {line}", c.name);
            return Err(HeatError::BadReference(words));
        }
        if c.lines.is_empty() {
            return Err(HeatError::BadReference(format!("{}: a line", c.name)));
        }
        action(&c.name, &c.action)?;
        match &c.action {
            FaceAction::Temperature(t) if !t.all(|t| t >= 0.0) => {
                return Err(HeatError::BadValue(format!("{}: its temperature", c.name)));
            }
            FaceAction::Temperature(_)
            | FaceAction::Flow(_)
            | FaceAction::Flux(_)
            | FaceAction::Convection { .. }
            | FaceAction::Radiation { .. } => {}
            FaceAction::ConvectionOver(_)
            | FaceAction::NaturalConvection { .. }
            | FaceAction::TemperatureBy(..)
            | FaceAction::FluxBy(..)
            | FaceAction::Spot(_)
            | FaceAction::Stream(_)
            | FaceAction::ConvectionBy(_) => {
                let words = format!("{}: on a slice this kind of heat", c.name);
                return Err(HeatError::BadValue(words));
            }
        }
    }
    for s in &model.sources {
        if s.bodies.is_empty() || s.bodies.iter().any(|b| *b >= count) {
            return Err(HeatError::BadReference(format!("{}: a body", s.name)));
        }
        let good = match &s.strength {
            Strength::PerVolume(a) | Strength::Total(a) => a.is_usable(),
            // Not for a slice.
            Strength::ByTemperature(_) => false,
            Strength::AtNodes(all) => {
                let fits = |q: &Vec<f64>| q.len() == model.mesh.nodes.len();
                matches!(all.as_slice(), [one] if fits(one) && one.iter().all(|q| q.is_finite()))
            }
        };
        if !good {
            return Err(HeatError::BadValue(format!("{}: its strength", s.name)));
        }
    }
    Ok(())
}
