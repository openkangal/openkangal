// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Form Finding dialog's boxes and rows (docs/design/form-finding.md).

use super::form::{choice, one, place, row, toggle, toggle_one, BoxDef, Form, Want};
use crate::command::{Field, FieldValue};
use crate::doc::{FeatureKind, Reference};
use crate::form_finding::{FormFinding, FormKind, CELLS};

const KIND: &str = "f_form_kind";
const BOUNDARY: &str = "f_form_boundary";
const SECOND: &str = "f_form_second";
const DIRECTION: &str = "f_form_direction";
const CORNERS: &str = "f_form_corners_only";

#[derive(Clone, Debug, Default)]
pub(super) struct BalanceForm {
    pub data: FormFinding,
}

impl Form for BalanceForm {
    fn boxes(&self) -> Vec<BoxDef> {
        let mut out = vec![(BOUNDARY, true)];
        if !self.data.corners_only {
            out.push((SECOND, true));
        }
        if self.data.kind != FormKind::Film {
            out.push((DIRECTION, false));
        }
        out
    }

    fn want(&self, key: &str) -> Want {
        match key {
            DIRECTION => Want::Direction,
            _ => Want::Curve,
        }
    }

    fn optional(&self, key: &str) -> bool {
        match key {
            BOUNDARY => false,
            DIRECTION => self.data.kind != FormKind::Membrane,
            _ => true,
        }
    }

    fn prompt(&self, key: &str) -> &'static str {
        match key {
            SECOND => "prompt_form_second",
            DIRECTION => "prompt_form_direction",
            _ => "prompt_form_boundary",
        }
    }

    fn holds(&self, key: &str) -> Vec<Reference> {
        match key {
            BOUNDARY => self.data.boundary.clone(),
            SECOND => self.data.second.clone(),
            DIRECTION => one(&self.data.direction),
            _ => Vec::new(),
        }
    }

    fn clear(&mut self, key: &str) {
        match key {
            BOUNDARY => self.data.boundary.clear(),
            SECOND => self.data.second.clear(),
            DIRECTION => self.data.direction = None,
            _ => {}
        }
    }

    fn put(&mut self, key: &str, r: Reference) {
        match key {
            BOUNDARY => toggle(&mut self.data.boundary, r),
            SECOND => toggle(&mut self.data.second, r),
            DIRECTION => toggle_one(&mut self.data.direction, r),
            _ => {}
        }
    }

    fn head(&self) -> Vec<Field> {
        vec![choice(
            KIND,
            FormKind::LABELS,
            place(&FormKind::ALL, &self.data.kind),
        )]
    }

    fn rows(&self) -> Vec<Field> {
        let x = &self.data;
        let number = |key, value| row(key, FieldValue::Number(value));
        let mut rows = Vec::new();
        if x.second.is_empty() {
            rows.push(row(CORNERS, FieldValue::Bool(x.corners_only)));
        }
        if x.kind.is_tight() {
            rows.push(number("f_form_tension", x.tension));
            if x.kind == FormKind::Membrane {
                rows.push(number("f_form_across", x.across));
            }
            rows.push(number("f_form_pressure", x.pressure));
            if x.has_free_edges() {
                rows.push(number("f_form_cable", x.cable));
            }
        } else {
            rows.push(row("f_form_rise", FieldValue::Length(x.rise)));
        }
        rows.push(row(
            "f_form_cells",
            FieldValue::Integer {
                value: i64::from(x.cells),
                min: i64::from(CELLS[0]),
                max: i64::from(CELLS[1]),
            },
        ));
        rows
    }

    /// The boxes change with the kind and with what is held.
    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        let x = &mut self.data;
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                if let Some(kind) = FormKind::ALL.get(selected) {
                    x.kind = *kind;
                }
                return true;
            }
            (CORNERS, FieldValue::Bool(b)) => {
                x.corners_only = b;
                return true;
            }
            ("f_form_tension", FieldValue::Number(v)) => x.tension = v,
            ("f_form_across", FieldValue::Number(v)) => x.across = v,
            ("f_form_pressure", FieldValue::Number(v)) => x.pressure = v,
            ("f_form_cable", FieldValue::Number(v)) => x.cable = v,
            ("f_form_rise", FieldValue::Length(v)) => x.rise = v,
            ("f_form_cells", FieldValue::Integer { value, .. }) => {
                let [low, high] = CELLS.map(i64::from);
                x.cells = value.clamp(low, high) as u32;
            }
            _ => {}
        }
        false
    }

    fn data(&self) -> FeatureKind {
        FeatureKind::FormFinding(self.data.clone())
    }
}
