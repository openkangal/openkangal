// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part numbers (docs/design/part-number.md): what a part or product is
//! called in a product, apart from its file name (the Part Number).
//!
//! A document's part number is `properties.part_number` when set, the
//! document's name (its file name) otherwise: documents whose
//! part number was never typed show their file name. Instances are
//! named after it (`BRK-001.1`); renaming the part number later leaves the
//! instance names as they are.
//!
//! In a product every document and every component of the product's own
//! has a part number of its own: two documents with one part number are a
//! conflict. Existing Component opens the Part Number Conflict panel for
//! one (`part_number` of `kangal-commands`); a part number typed in Properties or in
//! Rename that another document of the product holds is refused.

use crate::doc::Document;
use crate::product::ComponentId;

/// The part number of `doc`.
pub fn of(doc: &Document) -> &str {
    doc.state
        .properties
        .part_number
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(&doc.state.name)
}

/// What holds a part number in a product.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// A part or product document, by its permanent id.
    Document(String),
    /// A component of a product's own (New Component): the product
    /// document's permanent id and the component.
    Own(String, ComponentId),
}

/// A part number in use in a product a document belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub owner: Owner,
    pub part_number: String,
}

/// Is `part_number` held by something other than `me` in `known`?
pub fn taken(known: &[Known], me: &Owner, part_number: &str) -> bool {
    let p = part_number.trim();
    known.iter().any(|k| k.owner != *me && k.part_number == p)
}

/// `base` itself when nothing holds it, otherwise `base-2`, `base-3`, ...:
/// the first that is free (the Part Number Conflict panel offers it).
pub fn free(known: &[Known], me: &Owner, base: &str) -> String {
    if !taken(known, me, base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|t| !taken(known, me, t))
        .expect("some number is free")
}

/// A change of part number a product session asks the workspace for (the
/// document it belongs to may be another one).
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Give `owner` this part number.
    Set { owner: Owner, part_number: String },
    /// The answer of the Part Number Conflict panel.
    Resolve(Resolution),
}

/// How a part number conflict is settled.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolution {
    /// Insert the document under this new part number (it is changed in
    /// the document, which is saved with the product).
    Rename(String),
    /// Insert an instance of the document already in the product instead.
    Keep,
    /// Insert nothing.
    Cancel,
}

/// A document Existing Component would insert whose part number another
/// document of the product holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub part_number: String,
    /// The document being inserted: its permanent id and file name.
    pub inserted: String,
    pub inserted_name: String,
    /// What holds the part number already.
    pub existing: Owner,
    /// The new part number the panel proposes.
    pub proposed: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_part_number_counts_up_past_the_taken_ones() {
        let known = |pn: &str, id: &str| Known {
            owner: Owner::Document(id.into()),
            part_number: pn.into(),
        };
        let list = vec![known("BRK", "a"), known("BRK-2", "b")];
        let me = Owner::Document("c".into());
        assert!(taken(&list, &me, "BRK"));
        assert!(!taken(&list, &Owner::Document("a".into()), "BRK"));
        assert_eq!(free(&list, &me, "BRK"), "BRK-3");
        assert_eq!(free(&list, &me, "PIN"), "PIN");
    }
}
