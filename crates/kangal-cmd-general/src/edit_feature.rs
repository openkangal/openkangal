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
        // An imported mesh: its unit (the Import Mesh dialog). A dead
        // solid has nothing to edit: it is selected.
        FeatureKind::Mesh(data) => {
            cx.exit_sketch();
            cx.select_only(id);
            let cmd = mesh_import::MeshImportCommand::edit(id, &data);
            Some(Box::new(cmd))
        }
        FeatureKind::DatumSolid(_) | FeatureKind::DatumShape(_) => {
            cx.exit_sketch();
            cx.select_only(id);
            None
        }
        // A kept measure: the Measure dialog on its references.
        FeatureKind::Measure(def) => {
            use measure::{MeasureBetween, MeasureItem};
            cx.exit_sketch();
            cx.selection.clear();
            Some(match def.mode {
                crate::measure::MeasureMode::Item => Box::new(MeasureItem::edit(cx, id, &def)),
                crate::measure::MeasureMode::Between => {
                    Box::new(MeasureBetween::edit(cx, id, &def))
                }
            })
        }
        _ => None,
    }
}
