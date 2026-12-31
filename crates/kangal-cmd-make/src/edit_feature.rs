// SPDX-License-Identifier: AGPL-3.0-or-later
//! Double-click on a feature of this drawer: the window that made it, opened
//! on what it was made with (`kangal-commands` asks the workbenches in turn).

use crate::command::{Command, Cx};
use crate::commands::supports::Supports;
use crate::doc::{FeatureId, FeatureKind};

/// The window of feature `id`; `None`: it is not one of this drawer.
pub fn edit_feature(cx: &mut Cx, id: FeatureId, kind: FeatureKind) -> Option<Box<dyn Command>> {
    let FeatureKind::Implicit(own) = kind else {
        return None;
    };
    let recipe = own.support?;
    cx.exit_sketch();
    Some(Box::new(Supports::edit(id, &recipe)))
}
