// SPDX-License-Identifier: AGPL-3.0-or-later
//! The description of the `.kgraph` file (docs/format/kgraph.md): one
//! table of types, from which the field reference of the specification and
//! the JSON Schema are generated (with the machinery of `format/`), and
//! against which tests check what the program reads and writes.

mod document;
mod history;

use crate::design_loop::{FORMAT_NAME, FORMAT_VERSION};
use crate::format::{count, joined, TypeDef, ARTISAN};
use serde_json::Value;

const PARTS: &[&[TypeDef]] = &[
    document::DOCUMENT,
    // Without its first entry, the feature of a part.
    ARTISAN.split_at(1).1,
    history::HISTORY,
];

/// The envelope is the first entry; the others follow in reading order.
pub const TYPES: &[TypeDef] = &joined::<{ count(PARTS) }>(PARTS);

/// The JSON Schema of the file.
pub fn schema() -> Value {
    crate::format::schema_for(
        TYPES,
        FORMAT_NAME,
        FORMAT_VERSION,
        &format!("OpenKangal design graph file (.kgraph), format version {FORMAT_VERSION}"),
    )
}

/// The schema as committed.
pub fn schema_text() -> String {
    crate::format::pretty(&schema())
}

/// The field reference of the specification.
pub fn reference_markdown() -> String {
    crate::format::reference_markdown_for(TYPES)
}

#[cfg(test)]
mod tests;
