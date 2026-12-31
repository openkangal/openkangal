// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Design > Points Repetition: its dialog (docs/design/curve-laws.md).

use super::*;

/// Surface Design > Points Repetition.
pub struct RepetitionCommand {
    editing: Option<FeatureId>,
    data: PointRepetition,
    /// The formulas as typed.
    xyz: [String; 3],
    /// On curve: a plane square to the curve at every point too.
    planes: bool,
    active: bool,
    pick: Option<Pick>,
    result: Outcome<Mesh>,
}

const XYZ: [&str; 3] = ["f_rep_x", "f_rep_y", "f_rep_z"];

impl RepetitionCommand {
    pub fn new() -> RepetitionCommand {
        RepetitionCommand {
            editing: None,
            data: PointRepetition::default(),
            xyz: Default::default(),
            planes: false,
            active: true,
            pick: None,
            result: Outcome::Missing("err_gsd_missing"),
        }
    }

    pub fn edit(cx: &Cx, id: FeatureId, x: &PointRepetition) -> RepetitionCommand {
        let shown = |e: &LawExpr| {
            if x.mode == RepetitionMode::Formula {
                e.shown(&cx.doc)
            } else {
                String::new()
            }
        };
        RepetitionCommand {
            editing: Some(id),
            data: x.clone(),
            xyz: [shown(&x.x), shown(&x.y), shown(&x.z)],
            ..RepetitionCommand::new()
        }
    }

    /// The feature the values describe.
    fn feature(&self, cx: &Cx) -> Result<PointRepetition, Outcome<Mesh>> {
        let mut out = self.data.clone();
        if out.mode == RepetitionMode::Formula {
            out.curve = None;
            if self.xyz[..2].iter().any(|s| s.trim().is_empty()) {
                return Err(Outcome::Missing("err_rep_formula"));
            }
            for (k, e) in [&mut out.x, &mut out.y, &mut out.z].into_iter().enumerate() {
                let text = if self.xyz[k].trim().is_empty() {
                    "0"
                } else {
                    self.xyz[k].as_str()
                };
                *e = read(cx, text, out.formal, ParamKind::Length, out.first)
                    .map_err(Outcome::Failed)?;
            }
        } else {
            out.x = LawExpr::default();
            out.y = LawExpr::default();
            out.z = LawExpr::default();
            if out.curve.is_none() {
                return Err(Outcome::Missing("err_gsd_missing"));
            }
        }
        Ok(out)
    }

    fn outcome(&self, cx: &Cx) -> Outcome<Body> {
        let data = match self.feature(cx) {
            Ok(d) => d,
            Err(Outcome::Failed(f)) => return Outcome::Failed(f),
            Err(_) => return Outcome::Missing("err_gsd_missing"),
        };
        if upstream(
            cx,
            self.editing,
            &FeatureKind::PointRepetition(data.clone()),
        ) {
            return Outcome::Failed("err_ref_later".into());
        }
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        Outcome::of(crate::law::repetition(
            &cx.doc,
            &cx.build,
            &data,
            self.editing.unwrap_or(FeatureId(0)),
            &body,
        ))
    }
}

impl Default for RepetitionCommand {
    fn default() -> Self {
        RepetitionCommand::new()
    }
}

impl Command for RepetitionCommand {
    fn id(&self) -> &'static str {
        "gsd_repetition"
    }

    fn prompt(&self) -> &'static str {
        if self.data.mode == RepetitionMode::OnCurve {
            "prompt_gsd_wire_curve"
        } else {
            "prompt_rep_formula"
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
            pick: (self.data.mode == RepetitionMode::OnCurve).then_some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let x = &self.data;
        let mut rows = vec![choice(
            "f_rep_mode",
            RepetitionMode::LABELS,
            x.mode as usize,
        )];
        let count = row(
            "f_rep_count",
            FieldValue::Integer {
                value: i64::from(x.count),
                min: 1,
                max: i64::from(MAX_INSTANCES),
            },
        );
        match x.mode {
            RepetitionMode::OnCurve => {
                rows.push(row(
                    "f_gsd_curve",
                    FieldValue::Slot {
                        filled: self.pick,
                        active: self.active,
                    },
                ));
                rows.push(choice(
                    "f_rep_by",
                    &["f_rep_count", "f_rep_spacing"],
                    usize::from(x.spacing.is_some()),
                ));
                rows.push(match x.spacing {
                    Some(step) => row("f_rep_spacing", FieldValue::Length(step)),
                    None => count,
                });
                rows.push(row("f_rep_ends", FieldValue::Bool(x.with_ends)));
                rows.push(row("f_gsd_reverse", FieldValue::Bool(x.reversed)));
                // The planes are features of their own: made once.
                if self.editing.is_none() {
                    rows.push(row("f_rep_planes", FieldValue::Bool(self.planes)));
                }
            }
            RepetitionMode::Formula => {
                rows.push(count);
                rows.push(choice("f_law_formal", FormalKind::LABELS, x.formal.index()));
                for (key, v) in [("f_rep_first", x.first), ("f_rep_last", x.last)] {
                    rows.push(row(
                        key,
                        match x.formal {
                            FormalKind::Angle => FieldValue::Angle(v),
                            FormalKind::Real => FieldValue::Number(v),
                        },
                    ));
                }
                rows.push(row("f_rep_include_last", FieldValue::Bool(x.include_last)));
                for key in XYZ {
                    rows.push(row(key, FieldValue::Edit));
                }
            }
        }
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if let Some(k) = XYZ.iter().position(|x| *x == key) {
            return self.xyz[k].clone();
        }
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if let Some(k) = XYZ.iter().position(|x| *x == key) {
            self.xyz[k] = text.to_owned();
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let x = &mut self.data;
        match (key, value) {
            ("f_rep_mode", FieldValue::Choice { selected, .. }) => {
                x.mode = if selected == 1 {
                    RepetitionMode::Formula
                } else {
                    RepetitionMode::OnCurve
                };
            }
            ("f_gsd_curve", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    x.curve = None;
                }
                self.active = active || self.active;
            }
            ("f_rep_count", FieldValue::Integer { value, .. }) => {
                x.count = value.clamp(1, i64::from(MAX_INSTANCES)) as u32;
            }
            ("f_rep_by", FieldValue::Choice { selected, .. }) => {
                x.spacing = (selected == 1).then(|| x.spacing.unwrap_or(10.0));
            }
            ("f_rep_spacing", FieldValue::Length(v)) => x.spacing = Some(v),
            ("f_rep_ends", FieldValue::Bool(v)) => x.with_ends = v,
            ("f_gsd_reverse", FieldValue::Bool(v)) => x.reversed = v,
            ("f_rep_planes", FieldValue::Bool(v)) => self.planes = v,
            ("f_law_formal", FieldValue::Choice { selected, .. }) => {
                let formal = FormalKind::ALL[selected.min(1)];
                if formal != x.formal {
                    // A full turn and 0..1 stand for each other.
                    let full = |f: FormalKind| match f {
                        FormalKind::Angle => std::f64::consts::TAU,
                        FormalKind::Real => 1.0,
                    };
                    let k = full(formal) / full(x.formal);
                    x.first *= k;
                    x.last *= k;
                    x.formal = formal;
                }
            }
            ("f_rep_first", FieldValue::Angle(v) | FieldValue::Number(v)) => x.first = v,
            ("f_rep_last", FieldValue::Angle(v) | FieldValue::Number(v)) => x.last = v,
            ("f_rep_include_last", FieldValue::Bool(v)) => x.include_last = v,
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.pick = self
            .data
            .curve
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        self.result = self.outcome(cx).map(|b| preview_mesh(&b.solid));
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(r) = curve_pick(cx, item).filter(|r| !cyclic(cx, self.editing, r)) {
            self.data.curve = (self.data.curve.as_ref() != Some(&r)).then_some(r);
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        let data = self.feature(cx).map_err(|_| "err_gsd_missing")?;
        let on_curve = data.mode == RepetitionMode::OnCurve;
        let places = if self.planes && on_curve && self.editing.is_none() {
            let body = |f: FeatureId| cx.build.body(cx.build.home(f));
            data.places(&cx.doc, &cx.build, &body).map_err(|e| e.key)?
        } else {
            Vec::new()
        };
        let curve = data.curve.clone();
        feature::commit(
            cx,
            self.editing,
            "Points Repetition",
            FeatureKind::PointRepetition(data),
        );
        // In the same undo step: a hidden point per place carries its plane.
        for (place, curve) in places.into_iter().zip(curve.iter().cycle()) {
            let point = cx.doc.add("Point", FeatureKind::RefPoint(place));
            if let Some(f) = cx.doc.feature_mut(point) {
                f.hidden = true;
            }
            cx.doc.add(
                "Plane",
                FeatureKind::RefPlane(PlaneDef::NormalToCurve {
                    curve: curve.clone(),
                    point: Some(Reference::Plane(point)),
                }),
            );
        }
        Ok(Flow::Finish)
    }
}
