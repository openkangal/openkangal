// SPDX-License-Identifier: AGPL-3.0-or-later
//! Touch Program: words for a machine that finds a hole, an edge or a corner
//! with a switching ball (docs/design/touch-program.md). It changes no
//! document.

use super::kept_rows;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, Request};
use crate::i18n::{tr, Lang};
use kangal_paths::touch::{Thing, Touch};

const KIND: &str = "f_tou_kind";
const KINDS: &[&str] = &["tou_hole", "tou_edge", "tou_corner"];
const SIDE: &str = "f_tou_side";
const SIDES: &[&str] = &["tou_left", "tou_right", "tou_front", "tou_back"];
const CORNER: &str = "f_tou_corner";
const CORNERS: &[&str] = &[
    "tou_front_left",
    "tou_front_right",
    "tou_back_left",
    "tou_back_right",
];
const X: &str = "f_tou_x";
const Y: &str = "f_tou_y";
const BALL: &str = "f_tou_ball";
const REACH: &str = "f_tou_reach";
const BACK: &str = "f_tou_back";
const BESIDE: &str = "f_tou_beside";
const INSIDE: &str = "f_tou_inside";
const QUICK: &str = "f_tou_quick";
const SLOW: &str = "f_tou_slow";
const SET: &str = "f_tou_set";
const NUMBER: &str = "f_tpa_g54";
const NUMBERS: &[&str] = &[
    "tpa_g54", "tpa_g55", "tpa_g56", "tpa_g57", "tpa_g58", "tpa_g59",
];
const SAID: &str = "f_tou_said";
const WRITE: &str = "f_tpa_write";
/// The rows kept for the next program; not where the thing is.
const KEPT: &[&str] = &[
    KIND, SIDE, CORNER, BALL, REACH, BACK, BESIDE, INSIDE, QUICK, SLOW, SET, NUMBER,
];

pub struct TouchProgram {
    kind: usize,
    side: usize,
    corner: usize,
    /// Where the thing is in the program that comes after, mm.
    place: [f64; 2],
    ball: f64,
    reach: f64,
    back: f64,
    beside: f64,
    inside: f64,
    quick: f64,
    slow: f64,
    set: bool,
    /// A place in [`NUMBERS`].
    number: usize,
    name: String,
    lang: Lang,
}

impl Default for TouchProgram {
    fn default() -> Self {
        TouchProgram {
            kind: 0,
            side: 0,
            corner: 0,
            place: [0.0; 2],
            ball: 6.0,
            reach: 20.0,
            back: 1.0,
            beside: 10.0,
            inside: 10.0,
            quick: 100.0,
            slow: 20.0,
            set: true,
            number: 0,
            name: String::new(),
            lang: Lang::default(),
        }
    }
}

impl TouchProgram {
    fn touch(&self) -> Touch {
        let thing = match self.kind {
            0 => Thing::Hole { middle: self.place },
            1 => {
                let axis = self.side / 2;
                Thing::Edge {
                    axis,
                    // The left and the front side are met going forth.
                    forth: self.side.is_multiple_of(2),
                    place: self.place[axis],
                }
            }
            _ => Thing::Corner {
                forth: [self.corner.is_multiple_of(2), self.corner < 2],
                place: self.place,
                beside: self.beside,
                inside: self.inside,
            },
        };
        Touch {
            thing,
            ball: self.ball,
            reach: self.reach,
            back: self.back,
            quick: self.quick,
            slow: self.slow,
            zero: self.set.then_some(self.number as u32 + 1),
        }
    }

    fn said(&self) -> String {
        let word = |key| tr(self.lang, key);
        let start = ["tou_start_hole", "tou_start_edge", "tou_start_corner"][self.kind];
        let whole = match self.touch().is_whole() {
            true => "tou_control",
            false => "err_tou_sizes",
        };
        let zero = match self.set {
            true => "tou_sets",
            false => "tou_only",
        };
        [start, zero, whole].map(word).join("\n")
    }
}

impl Command for TouchProgram {
    fn id(&self) -> &'static str {
        "make_touch_program"
    }

    fn prompt(&self) -> &'static str {
        "prompt_tou"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        kept_rows::recall(cx, self, KEPT);
        self.sync(cx);
        self.name = format!("{} {}", cx.doc.state.name, tr(self.lang, "tou_file"));
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut out = vec![row(KIND, choice(KINDS, self.kind))];
        match self.kind {
            1 => out.push(row(SIDE, choice(SIDES, self.side))),
            2 => out.push(row(CORNER, choice(CORNERS, self.corner))),
            _ => {}
        }
        for (axis, key) in [X, Y].into_iter().enumerate() {
            if self.kind != 1 || self.side / 2 == axis {
                out.push(row(key, FieldValue::Length(self.place[axis])));
            }
        }
        out.push(row(BALL, FieldValue::Length(self.ball)));
        out.push(row(REACH, FieldValue::Length(self.reach)));
        if self.kind == 2 {
            out.push(row(BESIDE, FieldValue::Length(self.beside)));
            out.push(row(INSIDE, FieldValue::Length(self.inside)));
        }
        out.push(row(SET, FieldValue::Bool(self.set)));
        if self.set {
            out.push(row(NUMBER, choice(NUMBERS, self.number)));
        }
        out.push(row(SAID, FieldValue::Text));
        let enabled = self.touch().is_whole();
        out.push(row(WRITE, FieldValue::Button { enabled }));
        out.push(more_heading());
        out.push(row(QUICK, FieldValue::Number(self.quick)));
        out.push(row(SLOW, FieldValue::Number(self.slow)));
        out.push(row(BACK, FieldValue::Length(self.back)));
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            X | Y => "f_tou_place_help",
            BALL => "f_tou_ball_help",
            REACH => "f_tou_reach_help",
            BESIDE => "f_tou_beside_help",
            SET => "f_tou_set_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) if selected < KINDS.len() => {
                self.kind = selected;
            }
            (SIDE, FieldValue::Choice { selected, .. }) if selected < SIDES.len() => {
                self.side = selected;
            }
            (CORNER, FieldValue::Choice { selected, .. }) if selected < CORNERS.len() => {
                self.corner = selected;
            }
            (NUMBER, FieldValue::Choice { selected, .. }) if selected < NUMBERS.len() => {
                self.number = selected;
            }
            (X, FieldValue::Length(v)) if v.is_finite() => self.place[0] = v,
            (Y, FieldValue::Length(v)) if v.is_finite() => self.place[1] = v,
            (BALL, FieldValue::Length(v)) if v > 0.0 => self.ball = v,
            (REACH, FieldValue::Length(v)) if v > 0.0 => self.reach = v,
            (BACK, FieldValue::Length(v)) if v > 0.0 => self.back = v,
            (BESIDE, FieldValue::Length(v)) if v > 0.0 => self.beside = v,
            (INSIDE, FieldValue::Length(v)) if v > 0.0 => self.inside = v,
            (QUICK, FieldValue::Number(v)) if v > 0.0 => self.quick = v,
            (SLOW, FieldValue::Number(v)) if v > 0.0 => self.slow = v,
            (SET, FieldValue::Bool(on)) => self.set = on,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == WRITE {
            let text = self.touch().write(&self.name).ok_or("err_tou_sizes")?;
            self.ok(cx)?;
            cx.file_request = Some(FileRequest::Export {
                name: self.name.clone(),
                extension: "nc",
                bytes: text.into_bytes(),
            });
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
