// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the document a click, a trap or a neighbour command may
//! reach (docs/design/selection.md).

use crate::command::{Cx, SelItem};
use crate::doc::FeatureId;

/// Where the 3D view may pick. Like the User Selection Filter it never
/// limits the tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Everything shown.
    #[default]
    All,
    /// The part itself, not the other components of an assembly it is
    /// edited in.
    Part,
    /// The body or geometrical set in work, and the origin planes.
    Body,
}

impl Scope {
    /// Whether `item` lies in the scope.
    pub fn holds(self, cx: &Cx, item: &SelItem) -> bool {
        let feature = match item {
            SelItem::Feature(f) | SelItem::Sub { feature: f, .. } => Some(*f),
            SelItem::Frame(f) => f.system,
            SelItem::Element { .. } | SelItem::Point { .. } | SelItem::Constraint { .. } => None,
        };
        let Some(feature) = feature else {
            return true;
        };
        // In a product every item is a component's: there is no part or
        // body in work to keep to.
        if self == Scope::All || cx.doc.is_product() {
            return true;
        }
        let context = crate::product::is_context_item(feature);
        match self {
            Scope::All => true,
            Scope::Part => !context,
            Scope::Body => !context && in_work(cx, feature),
        }
    }
}

/// Whether `feature` is of the body or set in work (or of no container: an
/// origin plane, an axis system).
fn in_work(cx: &Cx, feature: FeatureId) -> bool {
    let doc = &cx.doc;
    let Some(container) = doc.container_of(feature) else {
        return true;
    };
    doc.in_work_container() == Some(container)
}
