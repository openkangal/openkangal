// SPDX-License-Identifier: AGPL-3.0-or-later
//! Double-click on a layup: its dialog, opened on its data.

use crate::command::{Command, Cx};
use crate::commands::layup::LayupCommand;
use crate::commands::mirrored_layup::MirroredLayup;
use crate::doc::{FeatureId, FeatureKind};

/// `None` for a feature of another workbench.
pub fn edit_feature(cx: &mut Cx, id: FeatureId, kind: FeatureKind) -> Option<Box<dyn Command>> {
    let FeatureKind::Layup(data) = kind else {
        return None;
    };
    cx.exit_sketch();
    if let Some(own) = MirroredLayup::edit(id, &data) {
        return Some(Box::new(own));
    }
    Some(Box::new(LayupCommand::edit(id, *data)))
}
