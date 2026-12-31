// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialog of File > All Drawings and the workspace tell each other
//! (docs/design/hand-over.md, "All drawings in one run"): the workspace
//! lists the drawings that show the document in front before the dialog
//! opens, writes those the dialog chose, and says what came of each.

use kangal_base::csv;

/// Where a drawing was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum From {
    Open,
    /// In the vault, as this iteration.
    Vault(String),
    /// A file.
    File(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The permanent id of the drawing.
    pub id: String,
    pub name: String,
    /// The names of the documents it shows, of those asked for.
    pub shows: Vec<String>,
    pub from: From,
    /// The text of one that is not open.
    pub(crate) text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// The drawings, by permanent id.
    pub ids: Vec<String>,
    pub pdf: bool,
    pub dxf: bool,
}

/// What came of a drawing, or of a document that has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub shows: String,
    pub drawing: String,
    pub files: Vec<String>,
    /// What is missing, in words; empty: nothing.
    pub missing: Vec<String>,
}

impl Outcome {
    pub fn cells(&self) -> [String; 4] {
        [
            self.shows.clone(),
            self.drawing.clone(),
            self.files.join("; "),
            self.missing.join("; "),
        ]
    }
}

/// The table beside the files.
pub fn table(rows: &[Outcome]) -> String {
    let mut out = csv::line(&["Part", "Drawing", "Files", "Missing"], ',');
    for row in rows {
        let cells = row.cells();
        out += &csv::line(&[&cells[0], &cells[1], &cells[2], &cells[3]], ',');
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Bridge {
    pub found: Vec<Found>,
    /// The documents asked for, by permanent id and name, the top one first.
    pub wanted: Vec<(String, String)>,
    pub order: Option<Order>,
    /// The last run.
    pub result: Option<Vec<Outcome>>,
}

impl Bridge {
    /// The documents no drawing shows, by name.
    pub fn without(&self) -> Vec<&str> {
        let shown = |name: &String| self.found.iter().any(|f| f.shows.contains(name));
        let names = self.wanted.iter().map(|w| &w.1);
        names.filter(|n| !shown(n)).map(String::as_str).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_quotes_what_needs_it() {
        let row = Outcome {
            shows: "Plate, left".into(),
            drawing: "D-1".into(),
            files: vec!["D-1_A.pdf".into(), "D-1_A_Sheet.1.dxf".into()],
            missing: Vec::new(),
        };
        let text = table(&[row]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Part,Drawing,Files,Missing");
        assert_eq!(
            lines[1],
            "\"Plate, left\",D-1,D-1_A.pdf; D-1_A_Sheet.1.dxf,"
        );
    }
}
