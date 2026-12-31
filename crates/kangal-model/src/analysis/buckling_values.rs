// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a buckling case as the document keeps them
//! (docs/design/study-kinds.md, "Buckling").

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BucklingValues {
    /// Those above zero by rising size, then those of the loads turned
    /// round, below zero.
    pub factors: Vec<FactorValue>,
    /// The largest von Mises stress of the loads as they are, MPa.
    pub max_von_mises: f64,
    /// Were all that were asked for found?
    pub complete: bool,
}

/// One way the part gives way.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FactorValue {
    /// The loads times this make it buckle.
    pub factor: f64,
    /// What is left of the equations over their parts: how well they are
    /// solved.
    pub remainder: f64,
}

impl BucklingValues {
    /// The smallest factor of the loads as they point; `None`: they do not
    /// make it buckle.
    pub fn first(&self) -> Option<f64> {
        self.factors.iter().map(|f| f.factor).find(|f| *f > 0.0)
    }
}
