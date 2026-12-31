// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the conditions of a case mean on each piece of the boundary.

use crate::mesh::{Bound, Mesh};
use crate::scheme::Cells;
use crate::{Case, Condition, Entering, FlowError, Motion, Place, Rule, Velocity, Wall};
use glam::DVec3;
use std::collections::BTreeMap;

/// What the flow meets at a piece of the boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Meets {
    /// Fluid sticks to it; its velocity.
    Wall(DVec3),
    Slip,
    /// The velocity is known.
    Velocity(DVec3),
    /// The static pressure is known.
    Pressure(f64),
    /// The pressure of the still surroundings is known.
    Open(f64),
}

impl Meets {
    /// Whether the pressure is known, so that the flow through it is free.
    pub fn is_free(self) -> bool {
        matches!(self, Meets::Pressure(_) | Meets::Open(_))
    }

    pub fn is_wall(self) -> bool {
        matches!(self, Meets::Wall(_))
    }

    /// Whether something can pass.
    pub fn is_opening(self) -> bool {
        self.is_free() || matches!(self, Meets::Velocity(_))
    }
}

/// The boundary with its conditions, piece by piece.
pub(crate) struct Edges {
    pub meets: Vec<Meets>,
    pub entering: Vec<Entering>,
    /// Where the pressure is known: how many times the dynamic pressure a grille
    /// there takes.
    pub loss: Vec<f64>,
    /// Where it is known on average only.
    pub mean: Vec<bool>,
}

impl Edges {
    pub fn new(mesh: &Mesh, cells: &Cells, case: &Case) -> Result<Edges, FlowError> {
        let areas = areas(&cells.bounds);
        for (place, _) in &case.conditions {
            let on_solid = || mesh.solid_bounds.iter().any(|b| b.place == *place);
            if !areas.contains_key(place) && !on_solid() {
                return Err(FlowError::UnknownPlace(*place));
            }
        }
        let mut meets = Vec::with_capacity(cells.bounds.len());
        let mut entering = Vec::with_capacity(cells.bounds.len());
        let mut loss = vec![0.0; cells.bounds.len()];
        let mut mean = vec![false; cells.bounds.len()];
        for (i, c, s) in cells.outer() {
            let b = &cells.bounds[i];
            let at = cells.centre[c] + b.offset;
            let (m, e) = match case.condition(b.place) {
                None => (without(b.place)?, Entering::default()),
                Some(Condition::Wall(w)) => (wall(w, case, at, s.unit), Entering::default()),
                Some(Condition::Symmetry) => (Meets::Slip, Entering::default()),
                Some(Condition::Velocity(v, e)) => (Meets::Velocity(velocity(v, at, s.unit)), *e),
                Some(Condition::VolumeFlow(q, e)) => {
                    (Meets::Velocity(-s.unit * (q / areas[&b.place])), *e)
                }
                Some(Condition::Pressure(p, e)) => (Meets::Pressure(*p), *e),
                Some(Condition::PressureBy(p, e)) => (Meets::Pressure((p.0)(at)), *e),
                Some(Condition::OpenAir(p, e)) => (Meets::Open(*p), *e),
                Some(Condition::Grille {
                    pressure,
                    loss: own,
                    entering,
                }) => {
                    loss[i] = *own;
                    (Meets::Open(*pressure), *entering)
                }
                Some(Condition::MeanPressure(p, e)) => {
                    mean[i] = true;
                    (Meets::Pressure(*p), *e)
                }
            };
            meets.push(m);
            entering.push(e);
        }
        let mut out = Edges {
            meets,
            entering,
            loss,
            mean,
        };
        out.balance(cells)?;
        Ok(out)
    }

    pub fn any_free(&self) -> bool {
        self.meets.iter().any(|m| m.is_free())
    }

    /// Where every velocity is known, as much must leave as enters. A small
    /// difference, as the cells make it, is taken from what leaves.
    fn balance(&mut self, cells: &Cells) -> Result<(), FlowError> {
        if self.any_free() {
            return Ok(());
        }
        let through = |m: &Meets, i: usize| match m {
            Meets::Velocity(v) => v.dot(cells.bounds[i].area),
            _ => 0.0,
        };
        let (mut enters, mut leaves) = (0.0, 0.0);
        for (i, m) in self.meets.iter().enumerate() {
            let q = through(m, i);
            if q < 0.0 {
                enters -= q;
            } else {
                leaves += q;
            }
        }
        if (enters - leaves).abs() > 0.05 * enters.max(leaves) {
            return Err(FlowError::Unbalanced(enters - leaves));
        }
        for (i, m) in self.meets.iter_mut().enumerate() {
            if through(m, i) > 0.0 {
                if let Meets::Velocity(v) = m {
                    *v *= enters / leaves;
                }
            }
        }
        Ok(())
    }
}

/// The area of each place.
fn areas(bounds: &[Bound]) -> BTreeMap<Place, f64> {
    let mut out = BTreeMap::new();
    for b in bounds {
        *out.entry(b.place).or_insert(0.0) += b.area.length();
    }
    out
}

fn without(place: Place) -> Result<Meets, FlowError> {
    match place {
        Place::Wall(_) => Ok(Meets::Wall(DVec3::ZERO)),
        Place::Side(_) => Ok(Meets::Slip),
        Place::Opening(_) => Err(FlowError::NoCondition(place)),
    }
}

fn wall(w: &Wall, case: &Case, at: DVec3, unit: DVec3) -> Meets {
    let along = |v: DVec3| v - unit * v.dot(unit);
    match w.motion {
        Motion::Still => Meets::Wall(DVec3::ZERO),
        Motion::Slip => Meets::Slip,
        Motion::Sliding(v) => Meets::Wall(along(v)),
        Motion::Turning(axis) => {
            // In a frame that turns with it a blade pushes the fluid away;
            // elsewhere what turns is round and only drags it along.
            let carried = case
                .zones
                .iter()
                .any(|z| z.shape.holds(at) && matches!(z.rule, Rule::Turning(a) if a == axis));
            let v = axis.velocity(at);
            Meets::Wall(if carried { v } else { along(v) })
        }
    }
}

fn velocity(v: &Velocity, at: DVec3, unit: DVec3) -> DVec3 {
    match v {
        Velocity::Normal(v) => -unit * *v,
        Velocity::Vector(v) => *v,
        Velocity::Field(f) => f(at),
    }
}
