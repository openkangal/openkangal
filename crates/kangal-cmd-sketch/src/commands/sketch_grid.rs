// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grid Options: the primary spacing and graduations of the Sketcher grid
//! (also under Tools > Options > Sketcher > Grid). Session settings, not part of
//! the document.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};

pub struct GridOptions {
    primary: f64,
    graduations: f64,
}

impl GridOptions {
    pub fn new(cx: &Cx) -> Self {
        GridOptions {
            primary: cx.grid.primary,
            graduations: f64::from(cx.grid.graduations),
        }
    }
}

impl Command for GridOptions {
    fn id(&self) -> &'static str {
        "grid_options"
    }

    fn prompt(&self) -> &'static str {
        "prompt_grid_options"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_grid_primary",
                value: FieldValue::Length(self.primary),
            },
            Field {
                key: "f_grid_graduations",
                value: FieldValue::Integer {
                    value: self.graduations.round() as i64,
                    min: 1,
                    max: 100,
                },
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_grid_primary", FieldValue::Length(v)) => self.primary = v,
            ("f_grid_graduations", FieldValue::Integer { value, .. }) => {
                self.graduations = value as f64
            }
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let graduations = self.graduations.round();
        let valid = self.primary.is_finite()
            && (1.0e-3..=1.0e6).contains(&self.primary)
            && (1.0..=100.0).contains(&graduations);
        if !valid {
            return Err("err_grid");
        }
        cx.grid.primary = self.primary;
        cx.grid.graduations = graduations as u32;
        Ok(Flow::Finish)
    }
}
