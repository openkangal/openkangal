// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dimensions a part or a product offers its drawing; what a view makes
//! of them is in kangal-drafting, `drawing_generate`
//! (docs/design/drafting.md, section 12).

mod design;
mod faces;
mod holes;
mod needed;
mod product;
mod tolerance;

pub use design::design_dims;
pub use holes::holes_of;
pub use kangal_drafting::drawing_generate::*;
pub use product::product_dims;
