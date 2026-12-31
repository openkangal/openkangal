// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Tolerance Chain dialog and the workspace tell each other
//! (docs/design/tolerance-chain.md, "In space"): the dialog names the faces its chain
//! goes through, the workspace, which has the documents of the parts, makes each part
//! again with its sizes a little smaller and larger and says where those faces go. The
//! dialog takes it in `Command::sync`.

use crate::asm_constraint::{Element, ElementRef};
use crate::params::ParamKind;
use std::sync::Arc;

/// Try the sizes behind these elements.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub elements: Vec<ElementRef>,
    /// Half the tolerance of lengths that carry none, mm; `None`: they are exact.
    pub general: Option<f64>,
}

/// A size of a part of the product that moves some of the elements.
#[derive(Clone, Debug, PartialEq)]
pub struct PartSize {
    /// `Jaw.1\Sketch.1\Length.3`.
    pub name: String,
    /// A length or an angle.
    pub kind: ParamKind,
    pub nominal: f64,
    pub upper: f64,
    pub lower: f64,
    /// The class of ISO 286 it carries, else empty.
    pub class: String,
    /// How far it was changed to either side.
    pub step: f64,
    /// The elements that moved, smaller and larger, in the view's space.
    pub elements: [Vec<(ElementRef, Element)>; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub sizes: Vec<PartSize>,
    /// Sizes that could not be tried, each with the reason in words.
    pub left: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Bridge {
    pub order: Option<Order>,
    pub found: Option<Arc<Found>>,
    /// Open a copy of this part with its sizes at the middle of their limits
    /// (workspace_middle_sizes.rs).
    pub copy_at_middle: bool,
}
