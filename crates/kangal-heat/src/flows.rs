// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the heat goes at one moment. Design: `docs/design/heat.md`.

use crate::curve::Moment;
use crate::error::HeatError;
use crate::result::{ContactFlow, Flows};
use crate::settle::Settler;

/// Rounding against the size of the numbers that cancel.
const ROUNDING: f64 = 1e-14;

impl Settler<'_, '_> {
    /// The flows at the temperatures `t`; `taken` is the heat (mW) each
    /// freedom takes up as it grows warmer.
    pub fn flows(
        &mut self,
        moment: Moment,
        t: &[f64],
        taken: Option<&[f64]>,
    ) -> Result<Flows, HeatError> {
        let (entering, size) = self.unbalanced(moment, t, taken)?;
        let system = self.system;
        let count = system.model.conditions.len();
        let mut conditions: Vec<f64> = (0..count).map(|c| system.brought(c, moment, t)).collect();
        for (c, q) in system.holds.iter().zip(entering) {
            if let Some(c) = c {
                conditions[*c as usize] += q;
            }
        }
        let source = |s: usize| system.made_by(s, moment, t);
        let rod = |r: &crate::system::RodPart| {
            let [a, b] = r.freedoms.map(|f| t[f as usize]);
            r.conductance * (a - b)
        };
        let enclosures = (system.enclosures.iter().zip(&system.model.enclosures))
            .zip(self.couplings())
            .map(|((part, of), coupling)| part.flow(of, coupling, moment, t));
        let mut contacts: Vec<ContactFlow> = (system.contacts.iter())
            .map(|c| {
                c.flow(
                    system.model,
                    &system.clusters,
                    t,
                    self.laws.as_deref().unwrap_or(t),
                )
            })
            .collect();
        for f in &system.model.frictions {
            contacts[f.contact].made += system.rubbed(f, moment) * system.contacts[f.contact].area;
        }
        Ok(Flows {
            enclosures: enclosures.collect(),
            conditions,
            sources: (0..system.model.sources.len()).map(source).collect(),
            contacts,
            current: self.fed,
            rods: system.rods.iter().map(rod).collect(),
            stored: taken.map_or(0.0, |s| s.iter().sum()),
            rounding: ROUNDING * size,
        })
    }
}
