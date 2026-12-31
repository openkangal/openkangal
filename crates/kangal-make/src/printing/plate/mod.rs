// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on the plate of a printer (docs/design/additive.md, "The
//! plate"): the shadow of a part, whether it stands by itself, its foot, the
//! sizes it is printed in, and many parts on as few plates as they need.
//!
//! All of it is in the axes of the printer: `z` is up, 0 the plate.

mod contour;
mod foot;
mod lay;
mod shadow;
mod sizes;
mod stand;

pub use foot::{brim, raft, Raft};
pub use lay::{lay, Item, Laying};
pub use shadow::shadow;
pub use sizes::{resized, Sizes};
pub use stand::{stand, Stand, LEAN};

use super::grid::axes;
use glam::DVec3;

/// A triangle in the axes of the printer.
pub type Tri3 = [DVec3; 3];

/// What lies this near to the plate touches it, mm.
const TOUCH: f64 = 0.02;

/// Triangles of a part, or of several that stay together, stood on the plate
/// along `up`: `z` begins at 0, `x` and `y` stay where they are.
pub fn stood<'a>(tris: impl IntoIterator<Item = &'a Tri3>, up: DVec3) -> Vec<Tri3> {
    let own = axes(up.normalize_or(DVec3::Z));
    let turned = |p: DVec3| DVec3::from(own.map(|a| p.dot(a)));
    let mut out: Vec<Tri3> = tris.into_iter().map(|t| t.map(turned)).collect();
    let low = out
        .iter()
        .flatten()
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min);
    if low.is_finite() {
        out.iter_mut().flatten().for_each(|p| p.z -= low);
    }
    out
}
