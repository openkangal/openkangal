// SPDX-License-Identifier: AGPL-3.0-or-later
//! PDF of Sheets (`drw_export_pdf`, docs/design/drafting.md "PDF of
//! sheets"): which sheets, in black or in colour, one file or one a sheet,
//! and a name from the title block. File > Export PDF... stays the short way:
//! every sheet, asked nothing.

use super::dim_rows::{choice, flag};
use super::kept_rows;
use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request};
use crate::drawing::ItemId;
use crate::drawing_display::title_values;
use crate::drawing_paper::{paper_sheet, stamped, Stamp};
use crate::export::pdf;

const WHICH: &[&str] = &["drw_pdf_all", "drw_pdf_active", "drw_pdf_these"];
const ACTIVE: usize = 1;
const THESE: usize = 2;
const FILES: &[&str] = &["drw_pdf_one", "drw_pdf_each"];
/// The rows kept for the next time.
const KEPT: &[&str] = &["f_drw_pdf_black", "f_drw_pdf_files"];

struct SheetRow {
    id: ItemId,
    name: String,
    paper: String,
}

#[derive(Default)]
pub struct ExportPdf {
    sheets: Vec<SheetRow>,
    active: usize,
    which: usize,
    /// Those of "these", by place.
    chosen: Vec<usize>,
    black: bool,
    each: bool,
    /// The name of the file, or what the names of the files begin with.
    name: String,
}

/// The places (from 0) that `text` names among `count` sheets: `1, 3-5`.
fn numbers(text: &str, count: usize) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    for part in text.split([',', ';', ' ']).filter(|p| !p.is_empty()) {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let (from, to): (usize, usize) = (from.trim().parse().ok()?, to.trim().parse().ok()?);
        if from == 0 || to > count || from > to {
            return None;
        }
        out.extend(from - 1..to);
    }
    out.sort_unstable();
    out.dedup();
    (!out.is_empty()).then_some(out)
}

/// `places` as they are typed: `1, 3-5`.
fn as_typed(places: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for p in places {
        match runs.last_mut() {
            Some((_, to)) if *to + 1 == *p => *to = *p,
            _ => runs.push((*p, *p)),
        }
    }
    let run = |(from, to): &(usize, usize)| match to - from {
        0 => (from + 1).to_string(),
        _ => format!("{}-{}", from + 1, to + 1),
    };
    runs.iter().map(run).collect::<Vec<_>>().join(", ")
}

/// `text` as a part of a file name.
fn file_name(text: &str) -> String {
    let bad = |c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c);
    let clean = text.replace(bad, "_");
    clean.trim().trim_end_matches('.').to_owned()
}

impl ExportPdf {
    pub fn new() -> Self {
        Self::default()
    }

    /// The places of the sheets to write.
    fn places(&self) -> Vec<usize> {
        match self.which {
            ACTIVE => vec![self.active],
            THESE => self.chosen.clone(),
            _ => (0..self.sheets.len()).collect(),
        }
    }
}

impl Command for ExportPdf {
    fn id(&self) -> &'static str {
        "drw_export_pdf"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_export_pdf"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let active = d.active().id;
        self.active = d.sheets.iter().position(|s| s.id == active).unwrap_or(0);
        let row = |s: &crate::drawing::DrawingSheet| SheetRow {
            id: s.id,
            name: s.name.clone(),
            paper: s.paper_name(),
        };
        self.sheets = d.sheets.iter().map(row).collect();
        self.chosen = vec![self.active];
        // The number and the revision its title block shows.
        let doc = stamped(&cx.doc, Stamp::of(cx).as_ref());
        let values = title_values(&doc, &cx.drawing, active).unwrap_or_default();
        let of = |key: &str| values.get(key).map_or("", |v| v.trim());
        let number = Some(of("DrawingNumber")).filter(|n| !n.is_empty());
        self.name = number.unwrap_or(&cx.doc.state.name).to_owned();
        if !of("Revision").is_empty() {
            self.name = format!("{} {}", self.name, of("Revision"));
        }
        self.name = file_name(&self.name);
        kept_rows::recall(cx, self, KEPT);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![choice("f_drw_pdf_which", WHICH, self.which)];
        if self.which == THESE {
            out.push(Field {
                key: "f_drw_pdf_numbers",
                value: FieldValue::Edit,
            });
            out.push(Field {
                key: "f_drw_pdf_sheets",
                value: FieldValue::List {
                    rows: self.sheets.len(),
                    selected: None,
                },
            });
        }
        out.push(flag("f_drw_pdf_black", self.black));
        out.push(choice("f_drw_pdf_files", FILES, usize::from(self.each)));
        out.push(Field {
            key: "f_drw_pdf_name",
            value: FieldValue::Edit,
        });
        out
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_pdf_numbers" => as_typed(&self.chosen),
            "f_drw_pdf_name" => self.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_drw_pdf_numbers" => {
                self.chosen = numbers(text, self.sheets.len()).ok_or("err_drw_pdf_numbers")?;
                self.which = THESE;
            }
            "f_drw_pdf_name" => {
                let name = file_name(text);
                if name.is_empty() {
                    return Err("err_drw_pdf_name");
                }
                self.name = name;
            }
            _ => {}
        }
        Ok(())
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let row = |(i, s): (usize, &SheetRow)| ListRow {
            key: if self.chosen.contains(&i) {
                "drw_pdf_in"
            } else {
                "drw_pdf_out"
            },
            items: Vec::new(),
            text: Some(format!("{}: {} ({})", i + 1, s.name, s.paper)),
        };
        self.sheets.iter().enumerate().map(row).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let Some(i) = row.filter(|i| key == "f_drw_pdf_sheets" && *i < self.sheets.len()) else {
            return;
        };
        match self.chosen.iter().position(|c| *c == i) {
            Some(at) => drop(self.chosen.remove(at)),
            None => {
                self.chosen.push(i);
                self.chosen.sort_unstable();
            }
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_pdf_which", FieldValue::Choice { selected, .. }) => {
                self.which = selected.min(THESE);
            }
            ("f_drw_pdf_files", FieldValue::Choice { selected, .. }) => self.each = selected == 1,
            ("f_drw_pdf_black", FieldValue::Bool(b)) => self.black = b,
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let places = self.places();
        if places.is_empty() {
            return Err("err_drw_pdf_numbers");
        }
        // What the vault says of it goes onto the paper.
        let stamp = Stamp::of(cx);
        let about = stamp.as_ref().map(Stamp::subject).unwrap_or_default();
        let mut pages = Vec::new();
        for i in places {
            let id = self.sheets[i].id;
            let sheet = paper_sheet(&cx.doc, &cx.drawing, id, stamp.as_ref(), self.black);
            pages.push((i, sheet.ok_or("err_drw_no_drawing")?));
        }
        kept_rows::remember(cx, self, KEPT);
        cx.file_request = Some(if self.each && pages.len() > 1 {
            let file = |(i, sheet): (usize, _)| {
                let name = file_name(&format!("{} {}", self.name, self.sheets[i].name));
                let bytes = pdf::write_about(&[sheet], &name, &about);
                (format!("{name}.pdf"), bytes)
            };
            FileRequest::ExportFiles {
                files: pages.into_iter().map(file).collect(),
            }
        } else {
            let sheets: Vec<_> = pages.into_iter().map(|p| p.1).collect();
            FileRequest::Export {
                name: self.name.clone(),
                extension: "pdf",
                bytes: pdf::write_about(&sheets, &self.name, &about),
            }
        });
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheets_are_named_by_numbers_and_runs() {
        assert_eq!(numbers("1, 3-5", 6), Some(vec![0, 2, 3, 4]));
        assert_eq!(numbers("3 1 3", 3), Some(vec![0, 2]));
        for wrong in ["", "0", "4-2", "7", "a", "-"] {
            assert_eq!(numbers(wrong, 6), None, "{wrong}");
        }
        assert_eq!(as_typed(&[0, 2, 3, 4]), "1, 3-5");
        assert_eq!(file_name(" D/100: A. "), "D_100_ A");
    }
}
