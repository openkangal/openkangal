// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `.kpart` file format, described as data.
//!
//! [`TYPES`] is the one description of every JSON object the format has. Three
//! things come out of it, and tests keep them honest:
//! - the field reference inside `docs/format/kpart.md` ([`reference_markdown`]),
//! - the JSON Schema `docs/format/kpart.schema.json` ([`schema`]),
//! - a walk over a serialised document that fails when the file holds a key
//!   the description lacks or the description lists a key that never appears.
//!
//! The prose of the specification (rules, change log, examples) is hand written
//! in the same Markdown file, outside the generated block.
//!
//! This file holds the names of the format; `describe` the language of the
//! description, `types/` the description itself (one file per family),
//! `schema` and `markdown` the generators.

mod describe;
mod markdown;
mod schema;
mod types;

pub(crate) use describe::{f, fields, opt, req, unit, value};
pub use describe::{Field, Payload, Shape, Ty, TypeDef, Variant};
pub use kangal_base::text_file::without_bom;
pub(crate) use markdown::reference_markdown_for;
#[cfg(test)]
pub(crate) use markdown::splice_reference_with;
pub use markdown::{reference_markdown, splice_reference, BEGIN_MARK, END_MARK};
pub(crate) use schema::{pretty, schema_for};
pub use schema::{schema, schema_text};
pub(crate) use types::{count, joined, ARTISAN};
pub use types::{type_def, TYPES};

#[cfg(test)]
use serde_json::{json, Value};

/// The `format` member of the envelope.
pub const FORMAT_NAME: &str = crate::name::ending::PART;
/// The file extension, without the dot.
pub use kangal_sketch::link::PART_EXTENSION as EXTENSION;
/// The media type of a file (RFC 6838 vendor tree, JSON structured syntax).
pub const MEDIA_TYPE: &str = crate::name::media_type!("part");
/// The uniform type identifier on Apple platforms; conforms to `public.json`.
pub const UTI: &str = crate::name::type_identifier!("part");
/// The name file dialogs and the operating system show for the type.
pub const FILE_TYPE_NAME: &str = concat!(crate::name::shown!(), " part");

/// The specification and the schema, as committed in `docs/format/`.
pub const SPEC_MD: &str = include_str!("../../../../docs/format/kpart.md");
pub const SCHEMA_JSON: &str = include_str!("../../../../docs/format/kpart.schema.json");

#[cfg(test)]
mod tests;
