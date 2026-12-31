// SPDX-License-Identifier: AGPL-3.0-or-later
//! Double-click on a feature the sketcher made: the command that edits it
//! (`kangal-commands` asks the workbenches in turn).

use crate::command::{Command, Cx};
use crate::commands::cam::Cam;
use crate::doc::{FeatureId, FeatureKind};

/// The dialog of feature `id`, whose data is `kind`; `None` for a kind of
/// another workbench. A curve from a table that is a cam opens as one.
pub fn edit_feature(cx: &mut Cx, id: FeatureId, kind: FeatureKind) -> Option<Box<dyn Command>> {
    match kind {
        FeatureKind::TableCurve(x) if x.cam.is_some() => {
            cx.exit_sketch();
            Some(Box::new(Cam::edit(id, &x)?))
        }
        _ => None,
    }
}
