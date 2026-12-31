// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stand-In (`asm_stand_in`, docs/design/large-products.md): a new part with
//! one mesh of what can be seen of the product from outside. What is made
//! waits with the session (`Live::stand_in`); the workspace makes the part.

use super::absent_rows::{AbsentRows, ABSENT};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::product::component_of;
use crate::stand_in::{cell_for, made, Kind, Settings, StandIn};
use glam::DVec3;

const KIND: &str = "f_stand_in_kind";
const CELL: &str = "f_stand_in_cell";
const SHUT: &str = "f_stand_in_shut";
const TRIANGLES: &str = "f_stand_in_triangles";
const KINDS: &[&str] = &["stand_in_faces", "stand_in_body"];

pub struct MakeStandIn {
    settings: Settings,
    /// Of all that is shown.
    triangles: usize,
    absent: AbsentRows,
}

impl MakeStandIn {
    pub fn new() -> Self {
        MakeStandIn {
            settings: Settings {
                kind: Kind::Faces,
                cell: 1.0,
                shut: 0.0,
            },
            triangles: 0,
            absent: AbsentRows::default(),
        }
    }
}

impl Default for MakeStandIn {
    fn default() -> Self {
        Self::new()
    }
}

/// The triangles of the parts that are drawn.
fn shown(cx: &Cx) -> Vec<[DVec3; 3]> {
    let drawn = |c| (cx.doc.product()).is_some_and(|p| p.state_of(c).drawn);
    (cx.build.shapes.iter())
        .filter(|s| drawn(component_of(s.feature)))
        .flat_map(|s| s.mesh.tris.iter().map(|t| t.p))
        .collect()
}

impl Command for MakeStandIn {
    fn id(&self) -> &'static str {
        "asm_stand_in"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_stand_in"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        let all = shown(cx);
        if all.is_empty() {
            return Err("err_stand_in_nothing");
        }
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for p in all.iter().flatten() {
            (lo, hi) = (lo.min(*p), hi.max(*p));
        }
        self.triangles = all.len();
        self.settings.cell = cell_for((hi - lo).max_element());
        self.absent = AbsentRows::of(cx, &[]);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let kind = FieldValue::Choice {
            options: KINDS,
            selected: usize::from(self.settings.kind == Kind::Body),
        };
        let mut out = vec![
            row(KIND, kind),
            row(CELL, FieldValue::Length(self.settings.cell)),
            row(SHUT, FieldValue::Length(self.settings.shut)),
            row(TRIANGLES, FieldValue::Count(self.triangles)),
        ];
        out.extend(self.absent.field());
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            ABSENT => self.absent.rows(),
            _ => Vec::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                self.settings.kind = match selected {
                    0 => Kind::Faces,
                    _ => Kind::Body,
                };
            }
            (CELL, FieldValue::Length(v)) => self.settings.cell = v,
            (SHUT, FieldValue::Length(v)) => self.settings.shut = v,
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mesh = made(&shown(cx), &self.settings)?;
        cx.constraints.stand_in = Some(StandIn { mesh });
        Ok(Flow::Finish)
    }
}
