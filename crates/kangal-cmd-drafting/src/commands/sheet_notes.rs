// SPDX-License-Identifier: AGPL-3.0-or-later
//! Notes of the Block (`drw_sheet_notes`, docs/design/drawing-sheets.md,
//! "Notes of the block"): general tolerance, edges, surface and the like, for
//! the whole drawing or other ones for the active sheet.

use super::dim_rows::{choice, edit};
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, Request};
use crate::sheet_lists::NOTES;
use std::collections::BTreeMap;

type Notes = BTreeMap<String, String>;

const FOR: &[&str] = &["drw_notes_all_sheets", "drw_notes_this_sheet"];

/// The rows of [`NOTES`], in their order.
const ROWS: [&str; 5] = [
    "f_drw_note_tolerance",
    "f_drw_note_edges",
    "f_drw_note_surface",
    "f_drw_note_units",
    "f_drw_note_copyright",
];
/// Notes with a name of the user's own, one a line: `name = text`.
const OWN: &str = "f_drw_note_own";

#[derive(Default)]
pub struct NotesTool {
    /// The rows are those of the active sheet.
    sheet: bool,
    all: Notes,
    /// What the active sheet says in place of the drawing.
    here: Notes,
}

impl NotesTool {
    /// What the rows show: on a sheet the drawing's where it has none.
    fn shown(&self) -> Notes {
        let mut out = self.all.clone();
        if self.sheet {
            out.extend(self.here.clone());
        }
        out
    }

    fn set(&mut self, name: &str, text: &str) {
        let text = text.trim();
        if !self.sheet {
            match text.is_empty() {
                true => self.all.remove(name),
                false => self.all.insert(name.to_owned(), text.to_owned()),
            };
            return;
        }
        // As the drawing says it: nothing of its own.
        let same = self.all.get(name).map_or("", String::as_str) == text;
        match same {
            true => self.here.remove(name),
            false => self.here.insert(name.to_owned(), text.to_owned()),
        };
    }

    fn own_names(&self) -> Vec<String> {
        let shown = self.shown().into_iter();
        let own = shown.filter(|(k, v)| !NOTES.contains(&k.as_str()) && !v.is_empty());
        own.map(|(k, _)| k).collect()
    }
}

impl Command for NotesTool {
    fn id(&self) -> &'static str {
        "drw_sheet_notes"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_sheet_notes"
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
        self.all = d.sheet_notes.clone();
        self.here = d.active().notes.clone();
        Ok(Flow::Continue)
    }

    fn refined(&self) -> bool {
        !self.own_names().is_empty()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![choice("f_drw_notes_for", FOR, usize::from(self.sheet))];
        out.extend(ROWS.map(edit));
        out.extend([more_heading(), edit(OWN)]);
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_notes_for", FieldValue::Choice { selected, .. }) = (key, value) {
            self.sheet = selected == 1;
        }
    }

    fn multiline(&self, key: &str) -> bool {
        key == OWN
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        let shown = self.shown();
        if key == OWN {
            let line = |k: &String| format!("{k} = {}", shown[k]);
            let lines: Vec<String> = self.own_names().iter().map(line).collect();
            return lines.join("\n");
        }
        let name = ROWS.iter().position(|r| *r == key).map(|i| NOTES[i]);
        name.and_then(|n| shown.get(n)).cloned().unwrap_or_default()
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if let Some(i) = ROWS.iter().position(|r| *r == key) {
            self.set(NOTES[i], text);
            return Ok(());
        }
        if key != OWN {
            return Ok(());
        }
        let mut typed = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let (name, said) = line.split_once('=').ok_or("err_drw_note_own")?;
            if name.trim().is_empty() || name.contains(['<', '>']) {
                return Err("err_drw_note_own");
            }
            typed.push((name.trim().to_owned(), said.to_owned()));
        }
        for gone in self.own_names() {
            if !typed.iter().any(|(k, _)| *k == gone) {
                self.set(&gone, "");
            }
        }
        for (name, said) in typed {
            self.set(&name, &said);
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        if d.sheet_notes == self.all && d.active().notes == self.here {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(d) = cx.doc.drawing_mut() {
            d.sheet_notes = self.all.clone();
            d.active_mut().notes = self.here.clone();
            d.dress();
        }
        Ok(Flow::Finish)
    }
}
