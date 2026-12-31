// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing Style (`drw_style`, docs/design/drawing-sheets.md, "Lines and
//! letters"): the line widths and letter heights of the whole drawing, by the
//! paper of the active sheet or typed; and how values are written on it
//! (docs/design/shop-notes.md, `word_rows`).

use super::dim_rows::choice;
use super::word_rows;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::drawing_style::{self, DrawingStyle};
use crate::drawing_words::DrawingWords;

/// How the style is chosen.
const BY: &[&str] = &["drw_style_before", "drw_style_paper", "drw_style_own"];
const BEFORE: usize = 0;
const PAPER: usize = 1;
const OWN: usize = 2;

#[derive(Default)]
pub struct StyleTool {
    by: usize,
    paper: Option<DrawingStyle>,
    /// Thick lines, letters, letters of dimensions, arrows; mm.
    own: [f64; 4],
    words: DrawingWords,
}

const LENGTHS: [&str; 4] = [
    "f_drw_style_thick",
    "f_drw_style_letters",
    "f_drw_style_dimensions",
    "f_drw_style_arrow",
];

fn lengths(s: &DrawingStyle) -> [f64; 4] {
    let dimensions = s.dimensions.unwrap_or(s.letters);
    [
        s.thick,
        s.letters,
        dimensions,
        s.arrow.unwrap_or(dimensions),
    ]
}

impl StyleTool {
    fn style(&self) -> Option<DrawingStyle> {
        match self.by {
            BEFORE => None,
            PAPER => self.paper,
            _ => {
                let [thick, letters, dimensions, arrow] = self.own;
                Some(DrawingStyle {
                    thick,
                    letters,
                    dimensions: Some(dimensions).filter(|d| *d != letters),
                    arrow: Some(arrow).filter(|a| *a != dimensions),
                })
            }
        }
    }
}

impl Command for StyleTool {
    fn id(&self) -> &'static str {
        "drw_style"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_style"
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
        let paper = DrawingStyle::by_paper(d.active());
        self.paper = Some(paper);
        self.words = d.words;
        self.own = lengths(&d.style.unwrap_or(paper));
        self.by = match d.style {
            // What a drawing without one is asked for is most likely this.
            None => PAPER,
            Some(s) if s == paper => PAPER,
            Some(_) => OWN,
        };
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![choice("f_drw_style_by", BY, self.by)];
        if let Some(s) = self.style() {
            let rows = LENGTHS.into_iter().zip(lengths(&s));
            out.extend(rows.map(|(key, v)| Field {
                key,
                value: FieldValue::Length(v),
            }));
        }
        let usual = drawing_style::dimensions(self.style().as_ref());
        let ends = [usual.extension_gap, usual.extension_overshoot];
        word_rows::fields(&self.words, ends, &mut out);
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if word_rows::set(&mut self.words, key, &value) {
            return;
        }
        match (key, value) {
            ("f_drw_style_by", FieldValue::Choice { selected, .. }) => {
                self.by = selected.min(OWN);
            }
            (key, FieldValue::Length(v)) => {
                let Some(i) = LENGTHS.iter().position(|k| *k == key) else {
                    return;
                };
                // A length typed makes the set one's own.
                if let Some(s) = self.style() {
                    self.own = lengths(&s);
                }
                self.by = OWN;
                self.own[i] = v;
            }
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let style = self.style();
        if style.is_some_and(|s| !s.is_valid()) {
            return Err("err_drw_style");
        }
        if !self.words.is_valid() {
            return Err("err_drw_words");
        }
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        if d.style != style || d.words != self.words {
            cx.doc.checkpoint();
            if let Some(d) = cx.doc.drawing_mut() {
                (d.style, d.words) = (style, self.words);
                d.dress();
            }
        }
        Ok(Flow::Finish)
    }
}
