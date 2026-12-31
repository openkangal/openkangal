// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve from Formulas: H and V as formulas of `t`, drawn as a spline within
//! an allowed error (docs/design/sketch-options.md, "Curve from formulas").

use crate::command::{number_text, Command, Cx, Field, FieldValue, Flow, Request};
use crate::constrain::on_current_branch;
use crate::formula_curve::{through, NoCurve};
use crate::geom2;
use crate::i18n::{tr, Lang};
use crate::law::{Compiled, FormalKind, LawExpr};
use crate::params::ParamKind;
use crate::sketch::{ConstraintKind, ElementRole, Ref, SketchEntity};
use glam::DVec2;

const X: &str = "fc_x";
const Y: &str = "fc_y";
const KIND: &str = "fc_t";
const FROM: &str = "fc_from";
const TO: &str = "fc_to";
const H: &str = "fc_h";
const V: &str = "fc_v";
const ANGLE: &str = "fc_angle";
const TOLERANCE: &str = "fc_tolerance";
const RIGID: &str = "fc_rigid";
const NOTE: &str = "fc_note";

pub struct FormulaCurve {
    texts: [String; 2],
    formal: FormalKind,
    range: [f64; 2],
    at: DVec2,
    angle: f64,
    tolerance: f64,
    rigid: bool,
    /// The curve from the origin, or why there is none.
    made: Result<SketchEntity, NoCurve>,
}

impl Default for FormulaCurve {
    fn default() -> Self {
        FormulaCurve {
            texts: Default::default(),
            formal: FormalKind::Angle,
            range: [0.0, std::f64::consts::TAU],
            at: DVec2::ZERO,
            angle: 0.0,
            tolerance: 1e-3,
            rigid: true,
            made: Err(EMPTY),
        }
    }
}

const EMPTY: NoCurve = NoCurve {
    why: "err_formula_empty",
    at: None,
};

impl FormulaCurve {
    /// Works the curve out again; called after every change.
    fn work_out(&mut self, cx: &Cx) {
        self.made = self.curve(cx);
    }

    fn curve(&self, cx: &Cx) -> Result<SketchEntity, NoCurve> {
        if self.texts.iter().any(|t| t.trim().is_empty()) {
            return Err(EMPTY);
        }
        let read = |k: usize| -> Result<Compiled, NoCurve> {
            LawExpr::parse(&cx.doc, &self.texts[k])
                .and_then(|e| e.compile(self.formal, ParamKind::Length))
                .map_err(|_| NoCurve {
                    why: ["err_formula_x", "err_formula_y"][k],
                    at: None,
                })
        };
        let (x, y) = (read(0)?, read(1)?);
        // A formula with the wrong units fails everywhere: say which one.
        for (k, c) in [&x, &y].into_iter().enumerate() {
            let middle = 0.5 * (self.range[0] + self.range[1]);
            if c.at(self.range[0]).is_err() && c.at(middle).is_err() {
                return Err(NoCurve {
                    why: ["err_formula_x", "err_formula_y"][k],
                    at: None,
                });
            }
        }
        let f = |t: f64| Some(DVec2::new(x.at(t).ok()?, y.at(t).ok()?));
        through(f, self.range, self.tolerance)
    }

    fn placed(&self, curve: &SketchEntity) -> SketchEntity {
        let turn = DVec2::from_angle(self.angle);
        geom2::map_curve(curve, |p| self.at + turn.rotate(p), false)
    }

    fn number(&self, v: f64) -> FieldValue {
        match self.formal {
            FormalKind::Angle => FieldValue::Angle(v),
            FormalKind::Real => FieldValue::Number(v),
        }
    }
}

/// Adds `curve` to the open sketch in one undo step; `rigid`: it keeps its
/// shape.
pub(super) fn add_held(cx: &mut Cx, curve: SketchEntity, rigid: bool) {
    let role = match cx.element_mode {
        ElementRole::Axis => ElementRole::Standard,
        role => role,
    };
    cx.doc.checkpoint();
    if let Some(s) = cx.active_sketch.and_then(|id| cx.doc.sketch_mut(id)) {
        let id = s.add(curve);
        s.set_role(id, role);
        if rigid {
            let elements = vec![Ref::curve(id)];
            let values = Vec::new();
            let kind = on_current_branch(s, ConstraintKind::FixTogether { elements, values });
            s.constrain(kind);
        }
    }
    cx.selection.clear();
}

impl Command for FormulaCurve {
    fn id(&self) -> &'static str {
        "sketch_formula_curve"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sketch_formula_curve"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        vec![
            row(X, FieldValue::Edit),
            row(Y, FieldValue::Edit),
            row(
                KIND,
                FieldValue::Choice {
                    options: FormalKind::LABELS,
                    selected: self.formal.index(),
                },
            ),
            row(FROM, self.number(self.range[0])),
            row(TO, self.number(self.range[1])),
            row(H, FieldValue::Length(self.at.x)),
            row(V, FieldValue::Length(self.at.y)),
            row(ANGLE, FieldValue::Angle(self.angle)),
            row(TOLERANCE, FieldValue::Length(self.tolerance)),
            row(RIGID, FieldValue::Bool(self.rigid)),
            row(NOTE, FieldValue::Text),
        ]
    }

    fn live_text(&self, key: &str) -> bool {
        matches!(key, X | Y)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.made) {
            (X, _) => self.texts[0].clone(),
            (Y, _) => self.texts[1].clone(),
            (NOTE, Ok(SketchEntity::Spline { points, .. })) => {
                format!("{}: {}", tr(lang, "fc_points"), points.len())
            }
            (NOTE, Err(no)) => match no.at {
                Some(t) if self.formal == FormalKind::Angle => {
                    let t = number_text(t.to_degrees(), 3);
                    format!("{} (t = {t}\u{b0})", tr(lang, no.why))
                }
                Some(t) => format!("{} (t = {})", tr(lang, no.why), number_text(t, 5)),
                None => tr(lang, no.why).to_owned(),
            },
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            X => text.clone_into(&mut self.texts[0]),
            Y => text.clone_into(&mut self.texts[1]),
            _ => return Ok(()),
        }
        self.work_out(cx);
        Ok(())
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                let to = FormalKind::ALL[selected.min(1)];
                if to != self.formal {
                    self.formal = to;
                    self.range = match to {
                        FormalKind::Angle => [0.0, std::f64::consts::TAU],
                        FormalKind::Real => [0.0, 1.0],
                    };
                }
            }
            (FROM, FieldValue::Angle(v) | FieldValue::Number(v)) if v.is_finite() => {
                self.range[0] = v;
            }
            (TO, FieldValue::Angle(v) | FieldValue::Number(v)) if v.is_finite() => {
                self.range[1] = v;
            }
            (H, FieldValue::Length(v)) if v.is_finite() => self.at.x = v,
            (V, FieldValue::Length(v)) if v.is_finite() => self.at.y = v,
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => self.angle = v,
            (TOLERANCE, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => self.tolerance = v,
            (RIGID, FieldValue::Bool(on)) => self.rigid = on,
            _ => return,
        }
        if matches!(key, KIND | FROM | TO | TOLERANCE) {
            self.work_out(cx);
        }
    }

    fn point(&mut self, _cx: &mut Cx, p: DVec2) -> Flow {
        self.at = p;
        Flow::Continue
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        self.made.iter().map(|c| self.placed(c)).collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // A parameter the formulas read may have changed meanwhile.
        self.work_out(cx);
        let curve = self.made.as_ref().map_err(|no| no.why)?;
        add_held(cx, self.placed(curve), self.rigid);
        Ok(Flow::Finish)
    }
}
