// SPDX-License-Identifier: AGPL-3.0-or-later
//! The reserve of every layer of a laminate, and the critical one.

use super::larc::THIN;
use super::{Criterion, Judge, Reserve};
use crate::error::CompositeError;
use crate::laminate::{Laminate, Place};
use crate::material::Kind;
use crate::response::{LayerState, Loads, Surroundings};

/// The smallest reserve of a layer and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerReserve {
    pub layer: usize,
    pub place: Place,
    pub reserve: Reserve,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// From the bottom up. Cores are not here: see [`super::sandwich`].
    pub layers: Vec<LayerReserve>,
}

impl Verdict {
    /// The layer that fails first; `None` for a core alone.
    pub fn critical(&self) -> Option<&LayerReserve> {
        let by =
            |a: &&LayerReserve, b: &&LayerReserve| a.reserve.factor.total_cmp(&b.reserve.factor);
        self.layers.iter().min_by(by)
    }
}

impl Laminate {
    /// The height of a layer with the equal ones beside it when it is thin and
    /// lies between other directions: its neighbours hold its cracks.
    fn held(&self, layer: usize) -> Option<f64> {
        let all = self.layers();
        let own = &all[layer];
        let same = |l: &&crate::Placed| {
            l.material.name == own.material.name && crate::stack::same_direction(l.angle, own.angle)
        };
        let below = all[..layer].iter().rev().take_while(same).count();
        let above = all[layer + 1..].iter().take_while(same).count();
        let between = below < layer && layer + above + 1 < all.len();
        let run = &all[layer - below..=layer + above];
        let thick: f64 = run.iter().map(crate::Placed::thickness).sum();
        (between && thick <= THIN).then_some(thick)
    }

    /// `criterion`, or the one that fits, for a layer; `None` for a core.
    pub(crate) fn judge(
        &self,
        layer: usize,
        criterion: Criterion,
    ) -> Result<Option<Judge>, CompositeError> {
        let material = &self.layers()[layer].material;
        if material.kind == Kind::Core {
            return Ok(None);
        }
        let own = criterion.fitting(material.kind);
        Judge::new(own, material, self.held(layer)).map(Some)
    }

    /// The factor on `loads` at which each layer fails, by `criterion` or the
    /// one [`Criterion::fitting`] takes for its kind of layer. The stresses of
    /// `around` are there from the start and do not grow.
    pub fn reserves(
        &self,
        loads: &Loads,
        around: &Surroundings,
        criterion: Criterion,
    ) -> Result<Verdict, CompositeError> {
        let dry = Surroundings::default();
        let grown = self.states(&self.response(loads, &dry)?, &dry);
        let constant = self.states(&self.response(&Loads::default(), around)?, around);
        self.reserves_of(&constant, &grown, criterion)
    }

    /// The same from states that a shell gives: `constant` stay, `grown` grow
    /// with the loads. Both in the same order.
    pub fn reserves_of(
        &self,
        constant: &[LayerState],
        grown: &[LayerState],
        criterion: Criterion,
    ) -> Result<Verdict, CompositeError> {
        let mut out: Vec<LayerReserve> = Vec::new();
        let mut judge: Option<(usize, Option<Judge>)> = None;
        for (c, g) in constant.iter().zip(grown) {
            let own = match judge {
                Some((layer, j)) if layer == g.layer => j,
                _ => self.judge(g.layer, criterion)?,
            };
            judge = Some((g.layer, own));
            let Some(own) = own else { continue };
            let placed = &self.layers()[g.layer];
            let new = LayerReserve {
                layer: g.layer,
                place: g.place,
                reserve: own.reserve(placed.judged(c.stress), placed.judged(g.stress)),
            };
            match out.last_mut() {
                Some(old) if old.layer == new.layer => {
                    if new.reserve.factor < old.reserve.factor {
                        *old = new;
                    }
                }
                _ => out.push(new),
            }
        }
        Ok(Verdict { layers: out })
    }
}
