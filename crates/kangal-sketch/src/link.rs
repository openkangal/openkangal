// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pointing from one document to another.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The extension of an analysis file, without the dot.
pub use kangal_name::ending::ANALYSIS as ANALYSIS_EXTENSION;
/// The extension of a part's file, without the dot.
pub use kangal_name::ending::PART as PART_EXTENSION;
/// The extension of a product's file, without the dot.
pub use kangal_name::ending::PRODUCT as PRODUCT_EXTENSION;

/// The kind of document a link points to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    Part,
    Product,
    /// Only a design graph points to these.
    Analysis,
}

impl LinkKind {
    /// The file extension of documents of this kind.
    pub fn extension(self) -> &'static str {
        match self {
            LinkKind::Part => PART_EXTENSION,
            LinkKind::Product => PRODUCT_EXTENSION,
            LinkKind::Analysis => ANALYSIS_EXTENSION,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            LinkKind::Part => "part",
            LinkKind::Product => "product",
            LinkKind::Analysis => "analysis",
        }
    }
}

/// A document the product points to: by its permanent id, with its kind,
/// its name when it was inserted or saved, and where it was last found
/// relative to the product's file (a hint, never the identity).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub kind: LinkKind,
    /// The document's name (its file name without the extension):
    /// `Bracket`. Where to look for the file when the path fails.
    pub name: String,
    /// The document's part number when it is not its name: what the tree shows
    /// and the instances are named after while the document is not open
    /// (part_number.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_number: Option<String>,
    /// Where the file was, relative to the folder of the product file,
    /// with `/` between folders (`Bracket.kpart`, `../parts/Bolt.kpart`).
    /// Absolute only when no relative path exists (another drive). Absent
    /// while the document was never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The revision the pointing document was saved against: the label and the
    /// content hash of the document pointed to, written by a vault at check-in.
    /// Absent without a vault, and then nothing about the link changes.
    /// Identity stays the `id`; a hash that does not match only marks the link
    /// changed since it was saved (docs/design/vault.md, Pins and opening).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<LinkRevision>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// The revision a link was saved against (`Link::revision`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRevision {
    /// The label of the document's revision and iteration: `B.2`.
    pub label: String,
    /// The document's content hash then (`content_hash::content_hash`),
    /// with its algorithm prefix: `sha256:...`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
}

impl Link {
    /// The part number of the document as recorded: its name unless it
    /// has one of its own.
    pub fn part_number(&self) -> &str {
        self.part_number.as_deref().unwrap_or(&self.name)
    }
}
