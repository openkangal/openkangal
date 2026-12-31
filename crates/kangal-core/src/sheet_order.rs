// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialog Files for the Cutter and the workspace tell each other
//! (docs/design/sheet-order.md): the workspace lists the sheet metal of the
//! product or part in front with its counts before the dialog opens, writes
//! what the dialog chose, and says what came of each.

use crate::doc::FeatureId;
use crate::export::dxf::cut::{usual_names, Names};
use crate::i18n::{tr, Lang};
use crate::sheet_metal::{CutAsk, Forms};
use kangal_base::csv;

/// The commands that open the dialog: in a product, in a part.
pub const COMMANDS: [&str; 2] = ["asm_sheet_files", "make_sheet_files"];

/// A sheet metal body of a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// The permanent id of its part, and the body in it.
    pub part: String,
    pub body: FeatureId,
    /// The part number; the body's name behind it when the part has several.
    pub name: String,
    /// The number the product's list gives it; empty: none.
    pub number: String,
    pub revision: String,
    pub material: String,
    pub thickness: f64,
    /// In one of the product.
    pub count: usize,
    /// The box of the flat, its area without openings: mm, mm2.
    pub size: [f64; 2],
    pub area: f64,
    /// kg; `None`: the part has no material.
    pub mass: Option<f64>,
    /// What cutting and bending do not give it.
    pub forms: Forms,
    /// Changes when what is cut or bent does.
    pub print: String,
    pub since: Since,
}

/// A piece against the last order written from the document in front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Since {
    #[default]
    New,
    Changed,
    Same,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// Places in [`Bridge::pieces`].
    pub pieces: Vec<usize>,
    /// How many of the product.
    pub products: usize,
    /// `text` in it is a pattern, as [`Order::name`].
    pub cut: CutAsk,
    pub inches: bool,
    pub layers: Names,
    /// The pattern of the names of files.
    pub name: String,
    /// All in one file.
    pub packed: bool,
}

impl Default for Order {
    fn default() -> Self {
        Order {
            pieces: Vec::new(),
            products: 1,
            cut: CutAsk::default(),
            inches: false,
            layers: usual_names(),
            name: "{name}_{material}_{thickness}_{count}x".to_owned(),
            packed: false,
        }
    }
}

/// What came of a piece.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub file: String,
    /// The place of the piece in [`Bridge::pieces`]; `None`: it is none.
    pub piece: Option<usize>,
    /// What to look at, in words; empty: nothing.
    pub note: String,
}

#[derive(Clone, Debug, Default)]
pub struct Bridge {
    pub pieces: Vec<Piece>,
    /// What is no sheet metal or cannot be laid flat: its name and why.
    pub left_out: Vec<(String, &'static str)>,
    pub order: Option<Order>,
    /// The last run.
    pub result: Option<Vec<Outcome>>,
}

/// A number as names of files and tables have it: a point, no more decimals
/// than needed.
pub fn plain(v: f64, digits: usize) -> String {
    let text = format!("{v:.digits$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

impl Piece {
    /// What the keys of a pattern stand for when `products` are made.
    pub fn values(&self, products: usize) -> Vec<(&'static str, String)> {
        vec![
            ("number", self.number.clone()),
            ("name", self.name.clone()),
            ("revision", self.revision.clone()),
            ("material", self.material.clone()),
            ("thickness", plain(self.thickness, 3)),
            ("count", (self.count * products).to_string()),
        ]
    }
}

/// What of `forms` the cutter does not make or must not cut, in words; empty:
/// nothing. `turned`: the file shows the sheet from its other side.
pub fn beside(forms: &Forms, turned: bool, lang: Lang) -> Vec<String> {
    let [above, below] = match turned {
        true => [forms.marks[1], forms.marks[0]],
        false => forms.marks,
    };
    let counted = [
        ("sho_stamps", forms.stamps),
        ("sho_marks", above + below),
        ("sho_below", below),
    ];
    let mut out: Vec<String> = (counted.iter().filter(|c| c.1 > 0))
        .map(|(key, n)| tr(lang, key).replacen("{}", &n.to_string(), 1))
        .collect();
    if forms.rolled {
        out.push(tr(lang, "sho_rolled").to_owned());
    }
    out
}

/// The list beside the files. Lengths in mm, masses in kg.
pub fn table(pieces: &[Piece], rows: &[Outcome], products: usize) -> String {
    let heads = [
        "File",
        "Part",
        "Number",
        "Revision",
        "Material",
        "Thickness mm",
        "Count",
        "Length mm",
        "Width mm",
        "Area mm2",
        "Mass each kg",
        "Note",
    ];
    let mut out = csv::line(&heads, ',');
    for row in rows {
        let Some(p) = row.piece.and_then(|i| pieces.get(i)) else {
            continue;
        };
        let cells = [
            row.file.clone(),
            p.name.clone(),
            p.number.clone(),
            p.revision.clone(),
            p.material.clone(),
            plain(p.thickness, 3),
            (p.count * products).to_string(),
            plain(p.size[0], 2),
            plain(p.size[1], 2),
            plain(p.area, 1),
            p.mass.map_or_else(String::new, |m| plain(m, 4)),
            row.note.clone(),
        ];
        let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
        out += &csv::line(&cells, ',');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_no_more_decimals_than_needed() {
        assert_eq!(plain(2.0, 3), "2");
        assert_eq!(plain(1.5, 3), "1.5");
        assert_eq!(plain(0.0, 3), "0");
        assert_eq!(plain(100.0, 0), "100");
    }
}
