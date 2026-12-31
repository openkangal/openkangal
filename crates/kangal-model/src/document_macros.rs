// SPDX-License-Identifier: AGPL-3.0-or-later
//! Macros kept in a part (docs/design/macros.md, "In a document"). They are
//! texts here and nothing more: opening the part runs none of them.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The longest text that is kept, in bytes.
pub const LONGEST: usize = 1_000_000;

/// A macro as the file has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocumentMacro {
    /// One of its own in the part.
    pub name: String,
    pub text: String,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}
