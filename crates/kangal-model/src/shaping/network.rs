// SPDX-License-Identifier: AGPL-3.0-or-later
//! Network: the surface through two families of curves that cross
//! (docs/design/surface-options.md §5).

use super::*;
use serde::{Deserialize, Serialize};

/// The surface through the curves `first`, side by side, and the curves
/// `second` across them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Network {
    /// The curves one way, in order across the surface.
    #[serde(default)]
    pub first: Vec<Reference>,
    /// The curves the other way.
    #[serde(default)]
    pub second: Vec<Reference>,
    /// Surfaces the outer curves lie on: the net leaves them tangent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supports: Vec<Reference>,
    /// mm by which two curves may pass each other, the surface between them;
    /// parameter `Tolerance`.
    #[serde(default = "gap", skip_serializing_if = "is_gap")]
    pub tolerance: f64,
}

fn gap() -> f64 {
    kangal_kernel::gsd_surface::NETWORK_GAP
}

fn is_gap(x: &f64) -> bool {
    *x == gap()
}

impl Default for Network {
    fn default() -> Network {
        Network {
            first: Vec::new(),
            second: Vec::new(),
            supports: Vec::new(),
            tolerance: gap(),
        }
    }
}

pub fn network(
    doc: &Document,
    built: &Build,
    def: &Network,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let (first, second, supports) = (&def.first, &def.second, &def.supports);
    crate::gsd_surface::network_sheet(
        doc,
        built,
        first,
        second,
        supports,
        def.tolerance,
        feature,
        body_of,
    )
}
