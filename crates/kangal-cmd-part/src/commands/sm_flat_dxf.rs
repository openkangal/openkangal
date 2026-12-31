// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat Pattern as DXF: writes the flat pattern of a sheet metal body for
//! the cutting machine and the press brake (docs/design/general-options.md).
//! The part need not be unfolded first; with one sheet metal body there is
//! nothing to pick.

use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, Pick, Request, SelFilter,
    SelItem,
};
use crate::doc::{FeatureId, SmGoodSide};
use crate::i18n::{tr, Lang};
use crate::sheet_metal::{
    bend_factors, body_sheet, flat_drawing, good_side, not_in_flat, sheet_bodies, turned_for,
    FlatDrawing, SmBendK,
};
use kangal_cmd_base::shop::factor_words;
use kangal_kernel::sheet::FlatPattern;

const BODY: &str = "f_sm_dxf_body";
const SIZE: &str = "f_sm_dxf_size";
const NOTE: &str = "f_sm_dxf_note";
const BENDS: &str = "f_sm_dxf_bends";
const NOTES: &str = "f_sm_dxf_notes";
const STAMPS: &str = "f_sm_dxf_stamps";
const MARKS: &str = "f_sm_dxf_marks";
const TURNED: &str = "f_sm_dxf_turned";
const GOOD: &str = "f_sm_dxf_good";
const GOODS: &[&str] = &["sm_good_up", "sm_good_down"];
const FACTORS: &str = "f_sm_dxf_factors";

#[derive(Default)]
pub struct SmFlatDxfCommand {
    body: Option<FeatureId>,
    show: FlatDrawing,
    /// The flat pattern of the body, or why there is none.
    flat: Option<Result<FlatPattern, &'static str>>,
    /// The names of the features the flat pattern lacks.
    missing: Vec<String>,
    /// The good side its Wall names, and whether it is to lie down.
    good: SmGoodSide,
    down: bool,
    /// Who decided how long each bend is.
    factors: Vec<SmBendK>,
}

impl SmFlatDxfCommand {
    fn take(&mut self, cx: &Cx, body: Option<FeatureId>) {
        self.body = body;
        self.missing.clear();
        self.factors.clear();
        self.good = body.map(|b| good_side(&cx.doc, b)).unwrap_or_default();
        let factors = &mut self.factors;
        self.flat = body.map(|b| {
            let sheet = body_sheet(&cx.doc, &cx.build, b).ok_or("err_sm_dxf_no_sheet")?;
            *factors = bend_factors(&cx.doc, &sheet);
            sheet
                .part
                .flat_pattern()
                .map_err(|_| "err_sm_dxf_no_pattern")
        });
        if let Some(b) = body {
            let names = not_in_flat(&cx.doc, &cx.build, b);
            let names = names.into_iter().filter_map(|id| cx.doc.feature(id));
            self.missing = names.map(|f| f.name.clone()).collect();
        }
    }

    /// The K factors of the bends, those alike on one line with their number.
    fn factors_said(&self, lang: Lang) -> String {
        let mut said: Vec<(String, usize)> = Vec::new();
        for of in &self.factors {
            let words = factor_words(of, lang);
            match said.iter_mut().find(|s| s.0 == words) {
                Some(s) => s.1 += 1,
                None => said.push((words, 1)),
            }
        }
        let lines = said.into_iter().map(|(words, n)| format!("{n} x {words}"));
        lines.collect::<Vec<_>>().join("\n")
    }
}

impl Command for SmFlatDxfCommand {
    fn id(&self) -> &'static str {
        "sm_flat_dxf"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sm_flat_dxf"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let [only] = sheet_bodies(&cx.doc, &cx.build).as_slice() {
            self.take(cx, Some(*only));
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: BODY,
            value: FieldValue::Slot {
                filled: self.body.map(Pick::Feature),
                active: true,
            },
        }];
        if matches!(self.flat, Some(Ok(_))) {
            rows.push(Field {
                key: SIZE,
                value: FieldValue::Text,
            });
        }
        if matches!(self.flat, Some(Err(_))) || !self.missing.is_empty() {
            rows.push(Field {
                key: NOTE,
                value: FieldValue::Text,
            });
        }
        if !self.factors.is_empty() {
            rows.push(Field {
                key: FACTORS,
                value: FieldValue::Text,
            });
        }
        if self.good != SmGoodSide::None {
            rows.push(Field {
                key: GOOD,
                value: FieldValue::Choice {
                    options: GOODS,
                    selected: usize::from(self.down),
                },
            });
        }
        rows.push(Field {
            key: BENDS,
            value: FieldValue::Bool(self.show.bends),
        });
        rows.push(more_heading());
        rows.push(Field {
            key: NOTES,
            value: FieldValue::Bool(self.show.notes),
        });
        if let Some(Ok(flat)) = &self.flat {
            let walls = &flat.part.walls;
            if walls.iter().any(|w| !w.stamps.is_empty()) {
                rows.push(Field {
                    key: STAMPS,
                    value: FieldValue::Bool(self.show.stamps),
                });
            }
            if walls.iter().any(|w| !w.marks.is_empty()) {
                rows.push(Field {
                    key: MARKS,
                    value: FieldValue::Bool(self.show.marks),
                });
            }
        }
        // A good side decides from which side the sheet is seen.
        if self.good == SmGoodSide::None {
            rows.push(Field {
                key: TURNED,
                value: FieldValue::Bool(self.show.turned),
            });
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.flat) {
            (SIZE, Some(Ok(flat))) => {
                let size = flat.extent();
                format!("{:.2} x {:.2} mm", size.x, size.y)
            }
            (FACTORS, _) => self.factors_said(lang),
            (NOTE, Some(Err(e))) => tr(lang, e).to_owned(),
            (NOTE, _) if !self.missing.is_empty() => {
                format!(
                    "{}: {}",
                    tr(lang, "sm_dxf_missing"),
                    self.missing.join(", ")
                )
            }
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (BODY, FieldValue::Slot { filled: None, .. }) => {
                self.body = None;
                self.flat = None;
                self.missing.clear();
                self.factors.clear();
                self.good = SmGoodSide::None;
            }
            (BENDS, FieldValue::Bool(b)) => self.show.bends = b,
            (NOTES, FieldValue::Bool(b)) => self.show.notes = b,
            (STAMPS, FieldValue::Bool(b)) => self.show.stamps = b,
            (MARKS, FieldValue::Bool(b)) => self.show.marks = b,
            (TURNED, FieldValue::Bool(b)) => self.show.turned = b,
            (GOOD, FieldValue::Choice { selected, .. }) => self.down = selected == 1,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) | SelItem::Sub { feature: id, .. } = item {
            let body = cx.build.shape(*id).map_or(*id, |s| s.feature);
            self.take(cx, Some(body));
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let flat = match &self.flat {
            None => return Err("err_sm_dxf_no_body"),
            Some(Err(e)) => return Err(*e),
            Some(Ok(flat)) => flat,
        };
        let show = match self.good {
            SmGoodSide::None => self.show,
            good => FlatDrawing {
                turned: turned_for(good, !self.down),
                ..self.show
            },
        };
        // The body's name tells the files of a part with several apart.
        let mut name = cx.doc.state.name.clone();
        if sheet_bodies(&cx.doc, &cx.build).len() > 1 {
            if let Some(f) = self.body.and_then(|b| cx.doc.feature(b)) {
                name = format!("{name} {}", f.name);
            }
        }
        cx.file_request = Some(FileRequest::Export {
            name: format!("{name} flat"),
            extension: "dxf",
            bytes: crate::export::dxf::write(&flat_drawing(flat, show)).into_bytes(),
        });
        Ok(Flow::Finish)
    }
}
