// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edit Multi-Constraint: the dimensions of the sketch (or the selected
//! ones) in one list, their values typed one after the other and solved
//! together (docs/design/sketch-options.md). A set of values that only fits
//! as a whole need not pass through sizes the sketch cannot take.

use super::tolerance_rows::ToleranceRows;
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelItem,
};
use crate::constrain;
use crate::doc::FeatureId;
use crate::params::{fields::dimension_path, ParamRef};
use crate::sketch::{ConstraintId, ConstraintKind, PatternLayout, Tolerance};

const LIST: &str = "f_dimensions";
const VALUE: &str = "f_value";
const BACK: &str = "f_restore";
const BACK_ALL: &str = "f_restore_all";

struct Row {
    id: ConstraintId,
    name: String,
    angle: bool,
    before: f64,
    value: f64,
    tolerance_before: ToleranceRows,
    tolerance: ToleranceRows,
}

/// A dimension of a sketch whose value may be set here.
pub(super) struct Dimension {
    pub id: ConstraintId,
    pub name: String,
    pub angle: bool,
    pub value: f64,
    pub tolerance: Option<Tolerance>,
}

/// The dimensions of `sketch` that hold it, without those a formula gives.
pub(super) fn dimensions_of(cx: &Cx, sketch: FeatureId) -> Vec<Dimension> {
    let all = cx.doc.sketch(sketch).map_or(&[][..], |s| &s.constraints);
    all.iter()
        .filter(|c| c.drives())
        .filter(|c| {
            let target = ParamRef::feature(sketch, dimension_path(c.id));
            cx.doc.formula_of(&target).is_none()
        })
        .filter_map(|c| {
            Some(Dimension {
                id: c.id,
                name: c.name(),
                angle: matches!(
                    c.kind,
                    ConstraintKind::Angle { .. }
                        | ConstraintKind::ArcAngle { .. }
                        | ConstraintKind::Pattern {
                            layout: PatternLayout::Circle { .. },
                            ..
                        }
                ),
                value: c.kind.value()?.abs(),
                tolerance: c.tolerance,
            })
        })
        .collect()
}

#[derive(Default)]
pub struct EditDimensions {
    sketch: Option<FeatureId>,
    rows: Vec<Row>,
    chosen: Option<usize>,
}

impl EditDimensions {
    fn row(&self) -> Option<&Row> {
        self.rows.get(self.chosen?)
    }

    fn choose(&mut self, cx: &mut Cx, row: Option<usize>) {
        self.chosen = row.filter(|i| *i < self.rows.len());
        cx.selection.clear();
        if let (Some(sketch), Some(row)) = (self.sketch, self.row()) {
            cx.selection
                .push(SelItem::Constraint { sketch, id: row.id });
        }
    }
}

impl Command for EditDimensions {
    fn id(&self) -> &'static str {
        "edit_multi_constraint"
    }

    fn prompt(&self) -> &'static str {
        "prompt_edit_multi_constraint"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = cx.active_sketch.ok_or("err_no_sketch")?;
        self.sketch = Some(id);
        let selected: Vec<ConstraintId> = cx
            .selection
            .iter()
            .filter_map(|i| match i {
                SelItem::Constraint { sketch, id: c } if *sketch == id => Some(*c),
                _ => None,
            })
            .collect();
        self.rows = dimensions_of(cx, id)
            .into_iter()
            .filter(|d| selected.is_empty() || selected.contains(&d.id))
            .map(|d| Row {
                id: d.id,
                name: d.name,
                angle: d.angle,
                before: d.value,
                value: d.value,
                tolerance_before: ToleranceRows::of(d.tolerance),
                tolerance: ToleranceRows::of(d.tolerance),
            })
            .collect();
        let first = (!self.rows.is_empty()).then_some(0);
        self.choose(cx, first);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let Some(row) = self.row() else {
            if self.rows.is_empty() {
                return vec![Field {
                    key: "f_result",
                    value: FieldValue::Info("no_dimensions"),
                }];
            }
            return vec![Field {
                key: LIST,
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: None,
                },
            }];
        };
        let changed = |r: &Row| r.value != r.before || r.tolerance != r.tolerance_before;
        let mut out = vec![
            Field {
                key: LIST,
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            },
            Field {
                key: VALUE,
                value: if row.angle {
                    FieldValue::Angle(row.value)
                } else {
                    FieldValue::Length(row.value)
                },
            },
            Field {
                key: BACK,
                value: FieldValue::Button {
                    enabled: changed(row),
                },
            },
            Field {
                key: BACK_ALL,
                value: FieldValue::Button {
                    enabled: self.rows.iter().any(changed),
                },
            },
        ];
        // Below the value of the shown dimension.
        out.splice(2..2, row.tolerance.rows(true, row.angle));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(|r| {
                let shown = |v: f64| {
                    if r.angle {
                        format!("{}°", number_text(v.to_degrees(), 3))
                    } else {
                        format!("{} mm", number_text(v, 3))
                    }
                };
                let text = if r.value == r.before {
                    format!("{}: {}", r.name, shown(r.value))
                } else {
                    format!("{}: {} ({})", r.name, shown(r.value), shown(r.before))
                };
                ListRow {
                    key: "",
                    items: Vec::new(),
                    text: Some(text),
                }
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == LIST {
            self.choose(cx, row);
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let Some(i) = self.chosen else {
            return;
        };
        if self.rows[i].tolerance.set(key, &value) || key != VALUE {
            return;
        }
        if let FieldValue::Length(v) | FieldValue::Angle(v) = value {
            if v.is_finite() {
                self.rows[i].value = v;
            }
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let chosen = self.chosen;
        for (i, r) in self.rows.iter_mut().enumerate() {
            if key == BACK_ALL || key == BACK && chosen == Some(i) {
                r.value = r.before;
                r.tolerance = r.tolerance_before;
            }
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let changed: Vec<(ConstraintId, f64)> = self
            .rows
            .iter()
            .filter(|r| r.value != r.before)
            .map(|r| (r.id, r.value))
            .collect();
        let mut tolerances = Vec::new();
        for r in &self.rows {
            if r.tolerance != r.tolerance_before {
                tolerances.push((r.id, r.tolerance.checked()?));
            }
        }
        let any = !(changed.is_empty() && tolerances.is_empty());
        let Some(id) = self.sketch.filter(|_| any) else {
            return Ok(Flow::Finish);
        };
        let Some(mut trial) = cx.doc.sketch(id).cloned() else {
            return Ok(Flow::Finish);
        };
        for (c, v) in changed {
            let Some(c) = trial.constraints.iter_mut().find(|k| k.id == c) else {
                continue;
            };
            let aligned = matches!(c.kind, ConstraintKind::DirectedDistance { .. });
            if v < 0.0 || (v == 0.0 && !aligned) {
                return Err("err_value");
            }
            c.kind.set_value(v);
        }
        for (id, tolerance) in tolerances {
            if let Some(c) = trial.constraints.iter_mut().find(|c| c.id == id) {
                c.tolerance = tolerance;
            }
        }
        if !constrain::solve(&mut trial, &[]).conflicting.is_empty() {
            return Err("err_dimensions_together");
        }
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(id) {
            *s = trial;
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
