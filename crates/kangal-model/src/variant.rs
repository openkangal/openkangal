// SPDX-License-Identifier: AGPL-3.0-or-later
//! One document in several sizes (docs/design/product-versions.md): what a
//! component, or a view of a drawing, shows of a document instead of the
//! document as it stands: the part as a row of its design table makes it, or
//! one version of a product. Such a variant is never written to a file; it is
//! made from the document whenever that changes.

use crate::doc::Document;
use crate::params::table_rows::RowId;
use crate::params::{ParamId, ParamRef};
use crate::part_number;
use crate::product_versions::VersionId;
use serde::{Deserialize, Serialize};

/// Which one of a document is shown. The name is the one it had when it was
/// chosen: it says what is meant when the row or the version is gone.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Which {
    /// A row of a design table of a part, by its lasting number.
    Row {
        table: ParamId,
        row: RowId,
        name: String,
    },
    /// A version of a product.
    Version { id: VersionId, name: String },
}

/// Why a variant cannot be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Lost {
    /// The table, the row or the version is not there any more.
    Gone,
    /// A formula or a rule of the part chooses the row itself.
    Driven,
}

impl Lost {
    pub fn key(self) -> &'static str {
        match self {
            Lost::Gone => "asm_variant_gone",
            Lost::Driven => "asm_variant_driven",
        }
    }
}

/// Between the id of a document and what is shown of it. No id holds it.
const MARK: char = '#';

impl Which {
    pub fn name(&self) -> &str {
        match self {
            Which::Row { name, .. } | Which::Version { name, .. } => name,
        }
    }

    /// Do both mean the same, whatever it was called?
    pub fn same(&self, other: &Which) -> bool {
        self.suffix() == other.suffix()
    }

    fn suffix(&self) -> String {
        match self {
            Which::Row { table, row, .. } => format!("row={}.{row}", table.0),
            Which::Version { id, .. } => format!("version={id}"),
        }
    }

    /// The id the variant of document `id` goes by while the program runs.
    pub fn id_of(&self, id: &str) -> String {
        format!("{id}{MARK}{}", self.suffix())
    }

    /// The row or the version of `doc` this means, with the name it has now.
    pub fn renamed(&self, doc: &Document) -> Option<Which> {
        match self {
            Which::Row { table, row, .. } => {
                let t = doc.design_table(*table)?;
                Some(Which::Row {
                    table: *table,
                    row: *row,
                    name: t.row_name(t.row_at(*row)?),
                })
            }
            Which::Version { id, .. } => {
                let v = doc.product()?.versions.as_ref()?.version(*id)?;
                Some(Which::Version {
                    id: *id,
                    name: v.name.clone(),
                })
            }
        }
    }

    /// The document as this variant of it, under its own id
    /// ([`Which::id_of`]) and with its own part number.
    pub fn made(&self, doc: &Document) -> Result<Document, Lost> {
        let mut out = doc.without_history();
        out.meta.id = self.id_of(&doc.meta.id);
        let (number, description, name) = match self {
            Which::Row { table, row, .. } => {
                let t = doc.design_table(*table).ok_or(Lost::Gone)?;
                let at = t.row_at(*row).ok_or(Lost::Gone)?;
                let chosen = ParamRef::User(t.row);
                if doc.driver_of(&chosen).is_some() {
                    return Err(Lost::Driven);
                }
                out.write_param(&chosen, at as f64 + 1.0);
                out.apply_relations();
                (
                    t.part_number_of(at).map(str::to_owned),
                    t.description_of(at).map(str::to_owned),
                    t.row_name(at),
                )
            }
            Which::Version { id, .. } => {
                let versions = doc.product().and_then(|p| p.versions.as_ref());
                let v = versions.and_then(|v| v.version(*id)).ok_or(Lost::Gone)?;
                out.choose_version(*id);
                (v.part_number.clone(), v.description.clone(), v.name.clone())
            }
        };
        let number = number.unwrap_or_else(|| format!("{}-{name}", part_number::of(doc)));
        out.state.properties.part_number = Some(number);
        if description.is_some() {
            out.state.properties.description = description;
        }
        out.mark_saved();
        Ok(out)
    }
}

/// The document an id is of: the id itself, or that of the document the
/// variant is made from.
pub fn document_of(id: &str) -> &str {
    id.split_once(MARK).map_or(id, |(document, _)| document)
}

/// Is `id` that of a variant?
pub fn is_variant(id: &str) -> bool {
    id.contains(MARK)
}
