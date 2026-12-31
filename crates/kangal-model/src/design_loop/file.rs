// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `.kgraph` file (docs/format/kgraph.md).

use super::{DesignLoop, FORMAT_NAME, FORMAT_VERSION};
use crate::doc::content_file::Format;
use crate::doc::{Document, LoadError};
use kangal_loop::History;

const FORMAT: Format = Format {
    name: FORMAT_NAME,
    version: FORMAT_VERSION,
};

/// The design graph as `.kgraph` text, saved at `now`.
pub fn to_json_at(doc: &Document, now: Option<&str>) -> String {
    FORMAT.write(doc, doc.design_loop().cloned().unwrap_or_default(), now)
}

/// Reads `.kgraph` text. Nothing is computed. What only a run may put into the
/// blocks is taken out, and rounds that do not fit each other are dropped.
pub fn read(text: &str) -> Result<Document, LoadError> {
    let (mut own, mut doc) = FORMAT.read::<DesignLoop>(text, Document::new_design_loop)?;
    own.graph.drop_handed();
    if !own.history.is_sound() {
        own.history = History::default();
    }
    doc.state.design_loop = Some(own.into());
    doc.mark_saved();
    Ok(doc)
}
