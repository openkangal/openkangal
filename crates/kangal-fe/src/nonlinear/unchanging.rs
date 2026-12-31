// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the stiffness that never changes: that of elastic bodies with
//! small displacements. It is put together once, and a correction adds what
//! yields, touches or is tightened. Design: `docs/design/nonlinear.md`,
//! "Equations".

use super::element::Ask;
use super::forces::Sum;
use super::plastic::Memory;
use super::setup::Ready;
use super::solid::Solid;
use super::warming::FreeStrain;
use super::Law;
use kangal_linsolve::Csr;

impl Solid {
    /// Whether its stiffness stays the same with small displacements.
    pub fn stays(&self) -> bool {
        !self.asleep && matches!(self.law, Law::Elastic { .. })
    }
}

impl Ready<'_> {
    /// The stiffness of all bodies that [`Solid::stays`] tells; `None` when
    /// there is none, or with large displacements.
    pub fn unchanging(&self, large: bool) -> Option<&Csr> {
        if large || !self.solids.iter().any(Solid::stays) {
            return None;
        }
        Some(self.unchanging.get_or_init(|| {
            let equations = self.equations();
            let still = vec![0.0; self.layout.freedoms()];
            let ask = Ask {
                large: false,
                stiffness: true,
                stressed: true,
                hours: 0.0,
            };
            let mut sum = Sum::new(self, &equations, still.len(), Some(equations.zero()));
            for solid in self.solids.iter().filter(|s| s.stays()) {
                let swelling = (solid.swell(&still, &FreeStrain::default(), false))
                    .expect("only large ones turn over");
                let new = vec![Memory::NEW; solid.count()];
                let fault = sum.add_solid(solid, &still, swelling, &new, ask);
                debug_assert!(fault.is_none(), "elastic bodies always answer");
            }
            sum.out.matrix.take().expect("asked for")
        }))
    }
}
