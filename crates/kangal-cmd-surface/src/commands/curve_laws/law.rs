// SPDX-License-Identifier: AGPL-3.0-or-later
//! Knowledge > Law: its dialog (docs/design/curve-laws.md).

use super::*;
use crate::law::LawCurves;

const LAW_OUTPUTS: [ParamKind; 3] = [ParamKind::Length, ParamKind::Angle, ParamKind::Real];
const LAW_OUTPUT_LABELS: &[&str] = &["pk_length", "pk_angle", "pk_real"];
/// What a law is read from.
const LAW_BY: &[&str] = &["opt_law_formula", "opt_law_curves"];
const BOXES: [&str; 2] = ["f_law_reference", "f_law_definition"];

/// Knowledge > Law.
pub struct LawCommand {
    editing: Option<FeatureId>,
    formal: FormalKind,
    output: ParamKind,
    text: String,
    /// Read from two curves, which are kept while the other way is shown.
    by_curves: bool,
    curves: LawCurves,
    picks: [Option<Pick>; 2],
    active: usize,
    result: Outcome<LawExpr>,
}

impl LawCommand {
    pub fn new() -> LawCommand {
        LawCommand {
            editing: None,
            formal: FormalKind::Real,
            output: ParamKind::Length,
            text: String::new(),
            by_curves: false,
            curves: LawCurves::default(),
            picks: Default::default(),
            active: 0,
            result: Outcome::Missing("err_law_empty"),
        }
    }

    pub fn edit(cx: &Cx, id: FeatureId, x: &Law) -> LawCommand {
        LawCommand {
            editing: Some(id),
            formal: x.formal,
            output: x.output,
            text: x.body.shown(&cx.doc),
            by_curves: x.curves.is_some(),
            curves: x.curves.clone().unwrap_or_default(),
            ..LawCommand::new()
        }
    }

    fn slot(&mut self, i: usize) -> &mut Option<Reference> {
        if i == 0 {
            &mut self.curves.reference
        } else {
            &mut self.curves.definition
        }
    }

    fn law(&self, body: LawExpr) -> Law {
        Law {
            formal: self.formal,
            output: self.output,
            body,
            curves: self.by_curves.then(|| self.curves.clone()),
        }
    }

    /// The formula kept beside the curves: what was typed, if it reads.
    fn beside(&self, cx: &Cx) -> LawExpr {
        LawExpr::parse(&cx.doc, &self.text).unwrap_or_default()
    }

    fn outcome(&self, cx: &Cx) -> Outcome<LawExpr> {
        if !self.by_curves {
            return if self.text.trim().is_empty() {
                Outcome::Missing("err_law_empty")
            } else {
                Outcome::of(read(cx, &self.text, self.formal, self.output, 0.0))
            };
        }
        if self.curves.reference.is_none() || self.curves.definition.is_none() {
            return Outcome::Missing("err_gsd_missing");
        }
        let law = self.law(self.beside(cx));
        let body = final_body(&cx.build);
        let made = law.follow(&cx.doc, &cx.build, &body);
        Outcome::of(made.map(|_| law.body.clone()))
    }
}

impl Default for LawCommand {
    fn default() -> Self {
        LawCommand::new()
    }
}

impl Command for LawCommand {
    fn id(&self) -> &'static str {
        "know_law"
    }

    fn prompt(&self) -> &'static str {
        match (self.by_curves, self.active) {
            (false, _) => "prompt_law",
            (true, 0) => "prompt_law_reference",
            (true, _) => "prompt_law_definition",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn request(&self) -> Request {
        Request {
            pick: self.by_curves.then_some(SelFilter::Wireframe),
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let output = choice(
            "f_law_output",
            LAW_OUTPUT_LABELS,
            LAW_OUTPUTS
                .iter()
                .position(|k| *k == self.output)
                .unwrap_or(0),
        );
        let mut rows = vec![choice("f_law_by", LAW_BY, usize::from(self.by_curves))];
        if self.by_curves {
            for (i, key) in BOXES.into_iter().enumerate() {
                rows.push(row(
                    key,
                    FieldValue::Slot {
                        filled: self.picks[i],
                        active: self.active == i,
                    },
                ));
            }
            rows.push(output);
            rows.push(row("f_law_scale", FieldValue::Number(self.curves.scale)));
        } else {
            rows.push(choice(
                "f_law_formal",
                FormalKind::LABELS,
                self.formal.index(),
            ));
            rows.push(output);
            rows.push(row("f_law_body", FieldValue::Edit));
        }
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == "f_law_body" {
            return self.text.clone();
        }
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_law_body" {
            self.text = text.to_owned();
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_law_by", FieldValue::Choice { selected, .. }) => self.by_curves = selected == 1,
            ("f_law_formal", FieldValue::Choice { selected, .. }) => {
                self.formal = FormalKind::ALL[selected.min(1)];
            }
            ("f_law_output", FieldValue::Choice { selected, .. }) => {
                self.output = LAW_OUTPUTS[selected.min(2)];
            }
            ("f_law_scale", FieldValue::Number(v)) => self.curves.scale = v,
            (_, FieldValue::Slot { filled, active }) => {
                if let Some(i) = BOXES.iter().position(|b| *b == key) {
                    if filled.is_none() {
                        *self.slot(i) = None;
                    }
                    if active {
                        self.active = i;
                    }
                }
            }
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let held = [&self.curves.reference, &self.curves.definition];
        self.picks = held.map(|r| r.as_ref().map(|r| crate::transformation::pick_of(cx, r)));
        self.result = self.outcome(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if !self.by_curves {
            return Flow::Continue;
        }
        let Some(r) = curve_pick(cx, item).filter(|r| !cyclic(cx, self.editing, r)) else {
            return Flow::Continue;
        };
        let i = self.active;
        let slot = self.slot(i);
        *slot = (slot.as_ref() != Some(&r)).then_some(r);
        if i == 0 && self.curves.definition.is_none() {
            self.active = 1;
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        let body = self.result.ready()?.clone();
        let law = self.law(body);
        feature::commit(cx, self.editing, "Law", FeatureKind::Law(law));
        Ok(Flow::Finish)
    }
}
