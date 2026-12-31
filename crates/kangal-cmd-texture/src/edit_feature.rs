// SPDX-License-Identifier: AGPL-3.0-or-later
//! Double-click on a feature of this workbench: the command that edits it,
//! opened on its data (`kangal-commands` asks the workbenches in turn).

use crate::command::{Command, Cx};
use crate::commands::*;
use crate::doc::{FeatureId, FeatureKind};

/// The dialog of feature `id`, whose data is `kind`, with its inputs shown;
/// `None` for a kind of another workbench, or one that has no dialog (it is
/// selected at most).
pub fn edit_feature(cx: &mut Cx, id: FeatureId, kind: FeatureKind) -> Option<Box<dyn Command>> {
    match kind {
        FeatureKind::Implicit(data) => {
            cx.exit_sketch();
            let cmd = GenTextureCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::MeshConversion(data) => {
            cx.exit_sketch();
            let cmd = MeshConvertCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SolidConversion(data) => {
            cx.exit_sketch();
            let cmd = SolidConversionCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        // new-tool: activate
        _ => None,
    }
}
