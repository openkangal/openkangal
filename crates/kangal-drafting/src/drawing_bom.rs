// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bill of material of a drawing as a table (docs/design/
//! component-state.md, "Lists"): its rows, the columns and the order it is
//! shown with, and what a balloon says of a row.

use crate::drafting_symbols::table::{Align, Growth, Table};
use crate::drafting_symbols::Style;
use glam::DVec2;
use kangal_base::sorting::{by_name, by_number};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The column titles of a bill of material.
pub const BOM_COLUMNS: [&str; 4] = ["Number", "Part Number", "Quantity", "Type"];
/// What else a column can show, besides the properties of the parts by name.
pub const DESCRIPTION: &str = "Description";
pub const NOMENCLATURE: &str = "Nomenclature";
pub const REVISION: &str = "Revision";
pub const MATERIAL: &str = "Material";
pub const MASS: &str = "Mass";
pub const MASS_OF_ALL: &str = "Total Mass";
/// The space between two pieces of a split bill of material (mm).
pub const SPLIT_GAP: f64 = 5.0;

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One row of a bill of material: a part or product the product holds, and
/// how many times.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomRow {
    pub part_number: String,
    pub quantity: usize,
    /// It is a product (an assembly), not a part.
    #[serde(default, skip_serializing_if = "is_false")]
    pub product: bool,
    /// What tells it from the other rows (`numbering::reference_key`): what a
    /// balloon keeps of its part.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// The number the product holds for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// How many sub-products it is in; 0: just below the product.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub level: usize,
    /// What a column can say of it, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<String, String>,
}

/// One column: what it shows (a name of [`BOM_COLUMNS`], [`MATERIAL`], ...,
/// or of a property of the parts), under which title, how wide.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BomColumn {
    pub source: String,
    /// Absent: the name of what it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// mm; absent: as its texts need.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
}

/// The order of the rows of one level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BomOrder {
    /// As the parts come in the product.
    #[default]
    Tree,
    Number,
    PartNumber,
}

impl BomOrder {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> BomOrder {
        [BomOrder::Tree, BomOrder::Number, BomOrder::PartNumber][i.min(2)]
    }
}

/// How a bill of material is shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BomLook {
    /// Empty: [`BOM_COLUMNS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<BomColumn>,
    /// The rows of all levels, those of a sub-product after its own.
    #[serde(default, skip_serializing_if = "is_false")]
    pub levels: bool,
    #[serde(default, skip_serializing_if = "is_tree")]
    pub order: BomOrder,
    /// So many rows at most, then the table goes on beside itself; 0: any
    /// number.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub split: usize,
    /// The header on top and the rows below it, not above.
    #[serde(default, skip_serializing_if = "is_false")]
    pub down: bool,
}

fn is_tree(o: &BomOrder) -> bool {
    *o == BomOrder::Tree
}

impl BomLook {
    pub fn is_plain(&self) -> bool {
        *self == BomLook::default()
    }

    /// The columns as a person types them:
    /// `Number, Part Number = Name : 40, Material`.
    pub fn columns_text(&self) -> String {
        let one = |c: &BomColumn| {
            let title = c.title.as_ref().map(|t| format!(" = {t}"));
            let width = c.width.map(|w| format!(" : {w}"));
            c.source.clone() + &title.unwrap_or_default() + &width.unwrap_or_default()
        };
        let all: Vec<String> = self.columns.iter().map(one).collect();
        all.join(", ")
    }

    /// Reads [`BomLook::columns_text`]. A width that is no length above 0 is
    /// refused.
    pub fn read_columns(text: &str) -> Result<Vec<BomColumn>, &'static str> {
        let mut out = Vec::new();
        for one in text.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            let (names, width) = match one.rsplit_once(':') {
                Some((names, w)) => {
                    let w: f64 = w.trim().parse().map_err(|_| "err_drw_bom_width")?;
                    if !(w.is_finite() && w > 0.0) {
                        return Err("err_drw_bom_width");
                    }
                    (names, Some(w))
                }
                None => (one, None),
            };
            let (source, title) = match names.split_once('=') {
                Some((s, t)) => (
                    s.trim(),
                    Some(t.trim().to_owned()).filter(|t| !t.is_empty()),
                ),
                None => (names.trim(), None),
            };
            if source.is_empty() {
                return Err("err_drw_bom_column");
            }
            out.push(BomColumn {
                source: known(source).unwrap_or(source).to_owned(),
                title,
                width,
            });
        }
        Ok(out)
    }

    fn growth(&self) -> Growth {
        match self.down {
            true => Growth::Down,
            false => Growth::Up,
        }
    }
}

/// The name of a column as it is stored, however it was typed.
fn known(source: &str) -> Option<&'static str> {
    let more = [
        DESCRIPTION,
        NOMENCLATURE,
        REVISION,
        MATERIAL,
        MASS,
        MASS_OF_ALL,
    ];
    let mut all = BOM_COLUMNS.into_iter().chain(more);
    all.find(|name| name.eq_ignore_ascii_case(source))
}

/// What the Number column and the balloons say of each of `rows`: the number
/// the product holds; in a list where none has one, the place; `-` for one
/// without beside others that have one.
pub fn labels(rows: &[BomRow]) -> Vec<String> {
    let mut out = vec![String::new(); rows.len()];
    label_level(rows, 0..rows.len(), "", &mut out);
    out
}

/// Labels the block `range`, whose first row is of the block's own level.
fn label_level(rows: &[BomRow], range: std::ops::Range<usize>, above: &str, out: &mut [String]) {
    let blocks = blocks(rows, range);
    let numbered = blocks.iter().any(|b| rows[b.start].number.is_some());
    for (i, block) in blocks.into_iter().enumerate() {
        let label = match (&rows[block.start].number, numbered) {
            (Some(n), _) => n.clone(),
            (None, true) => "-".to_owned(),
            (None, false) => format!("{above}{}", i + 1),
        };
        let below = format!("{label}.");
        out[block.start] = label;
        label_level(rows, block.start + 1..block.end, &below, out);
    }
}

/// The rows of one level in `range`, each with those below it.
fn blocks(rows: &[BomRow], range: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let level = rows[at].level;
        let deeper = rows[at + 1..range.end].iter();
        let end = at + 1 + deeper.take_while(|r| r.level > level).count();
        out.push(at..end);
        at = end;
    }
    out
}

/// The places of `rows` in the order `order`, each level for itself.
fn ordered(rows: &[BomRow], order: BomOrder) -> Vec<usize> {
    fn level(
        rows: &[BomRow],
        range: std::ops::Range<usize>,
        order: BomOrder,
        out: &mut Vec<usize>,
    ) {
        let mut all = blocks(rows, range);
        match order {
            BomOrder::Tree => {}
            BomOrder::Number => all.sort_by(|a, b| {
                let (a, b) = (&rows[a.start].number, &rows[b.start].number);
                by_number(a.as_deref(), b.as_deref())
            }),
            BomOrder::PartNumber => {
                all.sort_by(|a, b| by_name(&rows[a.start].part_number, &rows[b.start].part_number))
            }
        }
        for block in all {
            out.push(block.start);
            level(rows, block.start + 1..block.end, order, out);
        }
    }
    let mut out = Vec::new();
    level(rows, 0..rows.len(), order, &mut out);
    out
}

/// What column `source` says of a row labelled `label`.
fn cell(r: &BomRow, label: &str, source: &str) -> String {
    match source {
        "Number" => label.to_owned(),
        "Part Number" => "  ".repeat(r.level) + &r.part_number,
        "Quantity" => r.quantity.to_string(),
        "Type" => if r.product { "Assembly" } else { "Part" }.to_owned(),
        _ => r.texts.get(source).cloned().unwrap_or_default(),
    }
}

/// The width and place of the texts of column `source`.
fn usual(source: &str) -> (Option<f64>, Align) {
    match source {
        "Number" => (Some(15.0), Align::Center),
        "Quantity" => (Some(18.0), Align::Center),
        "Type" => (Some(20.0), Align::Left),
        MASS | MASS_OF_ALL => (None, Align::Right),
        _ => (None, Align::Left),
    }
}

/// The table of `rows` as `look` shows it, with the columns `user` added and
/// their texts by part number.
pub fn table(
    rows: &[BomRow],
    look: &BomLook,
    user: &[String],
    cells: &BTreeMap<String, Vec<String>>,
) -> Table {
    let plain = BOM_COLUMNS.map(|source| BomColumn {
        source: source.to_owned(),
        ..BomColumn::default()
    });
    let columns = match look.columns.is_empty() {
        true => &plain[..],
        false => &look.columns[..],
    };
    let head = |c: &BomColumn| c.title.clone().unwrap_or_else(|| c.source.clone());
    let mut lines = vec![columns
        .iter()
        .map(head)
        .chain(user.iter().cloned())
        .collect()];
    let labels = labels(rows);
    for i in ordered(rows, look.order) {
        let r = &rows[i];
        let typed = cells.get(&r.part_number);
        let typed = |k: usize| typed.and_then(|u| u.get(k)).cloned().unwrap_or_default();
        let own = columns.iter().map(|c| cell(r, &labels[i], &c.source));
        lines.push(own.chain((0..user.len()).map(typed)).collect());
    }
    let mut widths: Vec<Option<f64>> = Vec::new();
    let mut align = Vec::new();
    for c in columns {
        let (width, place) = usual(&c.source);
        // A title of the user's own may need more room than the usual one.
        let width = width.filter(|_| c.title.is_none());
        widths.push(c.width.or(width));
        align.push(place);
    }
    widths.extend(user.iter().map(|_| None));
    align.extend(user.iter().map(|_| Align::Left));
    Table {
        widths,
        align,
        rows: lines,
        header: true,
        row_height: 0.0,
        growth: look.growth(),
    }
}

/// `whole` in pieces of at most `split` rows below a header each, side by
/// side with their origins from that of the first, drawn with `style`.
pub fn pieces(whole: Table, split: usize, style: &Style) -> Vec<(DVec2, Table)> {
    let count = whole.rows.len().saturating_sub(1);
    if split == 0 || count <= split {
        return vec![(DVec2::ZERO, whole)];
    }
    // Each piece has the widths of the whole.
    let widths = whole.column_widths(style);
    let step = widths.iter().sum::<f64>() + SPLIT_GAP;
    let pieces = whole.rows[1..].chunks(split).enumerate();
    pieces
        .map(|(i, rows)| {
            let head = whole.rows[..1].iter();
            let piece = Table {
                widths: widths.iter().copied().map(Some).collect(),
                rows: head.chain(rows).cloned().collect(),
                ..whole.clone()
            };
            (DVec2::new(i as f64 * step, 0.0), piece)
        })
        .collect()
}

#[cfg(test)]
#[path = "drawing_bom_tests.rs"]
mod tests;
