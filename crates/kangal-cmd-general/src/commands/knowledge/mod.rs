// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Knowledge dialogs beside Formula: Design Table, Rule, Check
//! (docs/design/design-table.md §7), Equivalent Dimensions, the
//! Knowledge Inspector (docs/design/parameters.md §7) and Find Sizes
//! (docs/design/find-sizes.md). Each change goes into the document at
//! once as its own undo step; OK and Cancel close the dialog.

mod all_checks;
mod check;
mod design_table;
mod equal;
mod inspector;
mod rule;
mod sizes;

pub use all_checks::AllChecksCommand;
pub use check::CheckCommand;
pub use design_table::DesignTableCommand;
pub use equal::EqualCommand;
pub use inspector::InspectorCommand;
pub use rule::RuleCommand;
pub use sizes::SizesCommand;

use crate::command::{Cx, ListRow};
use crate::params::ParamError;

/// Runs a change of the document as one undo step; a refusal leaves the
/// document as it was.
pub(crate) fn change<T>(
    cx: &mut Cx,
    f: impl FnOnce(&mut crate::doc::Document) -> Result<T, ParamError>,
) -> Result<T, ParamError> {
    let mut trial = cx.doc.without_history();
    let out = f(&mut trial)?;
    if trial.state != cx.doc.state {
        cx.doc.checkpoint();
        cx.doc.state = trial.state;
    }
    Ok(out)
}

/// List rows of plain texts.
fn text_rows<'a>(texts: impl IntoIterator<Item = &'a String>) -> Vec<ListRow> {
    texts
        .into_iter()
        .map(|t| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(t.clone()),
        })
        .collect()
}
