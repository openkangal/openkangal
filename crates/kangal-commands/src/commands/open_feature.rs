// SPDX-License-Identifier: AGPL-3.0-or-later
//! Double-click on a feature: the command that edits it
//! (`Session::activate` asks for it through `registry::Openers`).

use crate::command::{Command, Cx};
use crate::doc::{FeatureId, FeatureKind};

type Edit = fn(&mut Cx, FeatureId, FeatureKind) -> Option<Box<dyn Command>>;

/// The workbenches of this program whose features have a dialog.
const EDITS: &[Edit] = &[
    #[cfg(feature = "part")]
    kangal_cmd_part::edit_feature::edit_feature,
    // Before the curves from tables: a cam is one of those.
    kangal_cmd_sketch::edit_feature::edit_feature,
    #[cfg(feature = "surface")]
    kangal_cmd_surface::edit_feature::edit_feature,
    #[cfg(feature = "composite")]
    kangal_cmd_composite::edit_feature::edit_feature,
    // Before the textures: supports are kept as one, with how they were made.
    #[cfg(feature = "make")]
    kangal_cmd_make::edit_feature::edit_feature,
    #[cfg(feature = "texture")]
    kangal_cmd_texture::edit_feature::edit_feature,
    kangal_cmd_general::edit_feature::edit_feature,
];

/// The dialog of feature `id`, whose data is `kind`, with its inputs shown;
/// `None` for a kind that has none, or whose workbench this program was
/// built without (it is selected at most).
pub(crate) fn open_feature(
    cx: &mut Cx,
    id: FeatureId,
    kind: FeatureKind,
) -> Option<Box<dyn Command>> {
    EDITS.iter().find_map(|edit| edit(cx, id, kind.clone()))
}
