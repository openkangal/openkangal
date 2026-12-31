// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `.kanalysis` file (docs/format/kanalysis.md): writing the
//! current version and reading it.

use super::{Analysis, FORMAT_NAME, FORMAT_VERSION};
use crate::doc::content_file::Format;
use crate::doc::{Document, LoadError};

const FORMAT: Format = Format {
    name: FORMAT_NAME,
    version: FORMAT_VERSION,
};

/// The analysis as `.kanalysis` text, saved at `now`.
pub fn to_json_at(doc: &Document, now: Option<&str>) -> String {
    FORMAT.write(doc, doc.analysis().cloned().unwrap_or_default(), now)
}

/// Reads `.kanalysis` text and checks it.
pub fn read(text: &str) -> Result<Document, LoadError> {
    let (analysis, mut doc) = FORMAT.read::<Analysis>(text, Document::new_analysis)?;
    analysis.check().map_err(|problem| LoadError {
        key: "err_file_format",
        problem: Some(problem),
    })?;
    doc.state.analysis = Some(analysis.into());
    doc.mark_saved();
    Ok(doc)
}
