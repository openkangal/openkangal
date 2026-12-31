// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialogs that work on a STEP file of a product and the workspace
//! tell each other: Open Parts of a File (docs/design/import.md, "Choosing
//! before reading") and New Version from File (docs/design/hand-over.md, "A
//! new version of a product"). The front end reads the file; the workspace
//! says what is in it and carries out what the dialog orders.

use crate::import::step::{Listed, Model};
use std::collections::HashSet;
use std::sync::Arc;

/// Lists the products of a file and opens those ticked.
pub const OPEN: &str = "open_parts";
/// Compares a file with the product in front and takes over what is ticked.
pub const RENEW: &str = "asm_new_version";

/// Does command `id` wait for the file of a product?
pub fn waits(id: Option<&str>) -> bool {
    matches!(id, Some(OPEN | RENEW))
}

/// A file as the front end read it.
#[derive(Debug, PartialEq, Eq)]
pub struct Read {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// What became of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Same,
    /// The same shape under another name.
    Renamed,
    Changed,
    /// Changed, but its document has not the solids the file has: it was
    /// modelled here, or holds another number of them.
    Refused,
    Gone,
    New,
}

impl Fate {
    pub fn key(self) -> &'static str {
        match self {
            Fate::Same => "pnv_same",
            Fate::Renamed => "pnv_renamed",
            Fate::Changed => "pnv_changed",
            Fate::Refused => "pnv_refused",
            Fate::Gone => "pnv_gone",
            Fate::New => "pnv_new",
        }
    }

    /// Is there anything to take over but its places?
    pub fn is_choice(self) -> bool {
        matches!(self, Fate::Changed | Fate::Gone | Fate::New)
    }
}

/// A part of the product, of the file, or of both.
#[derive(Clone, Debug, PartialEq)]
pub struct PartRow {
    /// Its document here, by permanent id.
    pub old: Option<String>,
    /// Its place in [`Model::parts`].
    pub new: Option<usize>,
    pub old_name: String,
    pub new_name: String,
    pub fate: Fate,
}

/// What a file has against the product in front.
#[derive(Debug)]
pub struct Compared {
    pub file: String,
    pub model: Model,
    pub rows: Vec<PartRow>,
}

#[derive(Clone, Debug)]
pub enum Order {
    /// Open the file without the products named.
    Open(HashSet<u64>),
    /// Take over the rows with these numbers, and the places.
    Renew(Vec<usize>),
}

#[derive(Clone, Debug, Default)]
pub struct Bridge {
    pub file: Option<Arc<Read>>,
    pub listed: Option<Result<Arc<Vec<Listed>>, String>>,
    pub compared: Option<Result<Arc<Compared>, String>>,
    pub order: Option<Order>,
    /// What the order did, a line each.
    pub done: Option<Vec<String>>,
}
