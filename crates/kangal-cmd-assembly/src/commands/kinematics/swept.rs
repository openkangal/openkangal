// SPDX-License-Identifier: AGPL-3.0-or-later
//! Swept Volume (docs/design/kinematics.md): the space a component takes
//! while a command goes through its range, shown, measured and written as an
//! STL file.

use super::joint::part;
use super::range::Range;
use crate::asm_flexible::AsBuilt;
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Pick, Request, SelFilter, SelItem,
    Unit,
};
use crate::kinematics::swept::{sweep, SweptSpace};
use crate::product::{view_id, ComponentId};
use kangal_kernel::geom::Mesh;

pub struct SweptVolume {
    range: Range,
    part: Option<ComponentId>,
    cell: f64,
    made: Option<SweptSpace>,
    refused: Option<&'static str>,
}

impl Default for SweptVolume {
    fn default() -> Self {
        SweptVolume {
            range: Range::new(36, 1000),
            part: None,
            cell: 1.0,
            made: None,
            refused: None,
        }
    }
}

impl SweptVolume {
    pub fn new() -> Self {
        Self::default()
    }

    fn compute(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let part = self.part.ok_or("err_kin_pick_part")?;
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let positions = self.range.positions();
        self.made = Some(sweep(p, &built, part, &positions, self.cell)?);
        Ok(())
    }
}

impl Command for SweptVolume {
    fn id(&self) -> &'static str {
        "kin_swept"
    }

    fn prompt(&self) -> &'static str {
        match self.part {
            Some(_) => "prompt_kin_swept_run",
            None => "prompt_kin_swept",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.range.begin(cx)?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let filled = self.part.map(|c| Pick::Feature(view_id(c, 0)));
        let active = true;
        let mut out = vec![field(
            "f_kin_swept_part",
            FieldValue::Slot { filled, active },
        )];
        out.extend(self.range.fields("f_kin_swept_steps"));
        out.push(field("f_kin_swept_cell", FieldValue::Length(self.cell)));
        let enabled = self.part.is_some();
        out.push(field("f_kin_swept_run", FieldValue::Button { enabled }));
        if let Some(made) = &self.made {
            let reading = |value, unit| FieldValue::Reading {
                value,
                unit,
                approx: true,
            };
            let corner = |v: glam::DVec3| FieldValue::ReadingPoint {
                v: v.to_array(),
                approx: true,
            };
            out.push(field(
                "f_kin_swept_volume",
                reading(made.volume, Unit::Volume),
            ));
            out.push(field("f_kin_trace_low", corner(made.bounds.0)));
            out.push(field("f_kin_trace_high", corner(made.bounds.1)));
            let stride = reading(made.stride, Unit::Length);
            out.push(field("f_kin_swept_stride", stride));
            if made.cell > self.cell * (1.0 + 1e-9) {
                let used = reading(made.cell, Unit::Length);
                out.push(field("f_kin_swept_used", used));
            }
            let enabled = true;
            out.push(field("f_kin_swept_export", FieldValue::Button { enabled }));
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.range.rows()
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        if self.range.choose(row) {
            self.made = None;
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_kin_swept_steps", FieldValue::Integer { value, .. }) => self.range.set_steps(value),
            ("f_kin_swept_cell", FieldValue::Length(v)) if v.is_finite() && v > 0.0 => {
                self.cell = v;
            }
            ("f_kin_swept_part", FieldValue::Slot { filled: None, .. }) => self.part = None,
            _ => return,
        }
        self.made = None;
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match part(cx, item) {
            Ok(c) => (self.part, self.made) = (Some(c), None),
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match (key, &self.made) {
            ("f_kin_swept_run", _) => self.compute(cx)?,
            ("f_kin_swept_export", Some(made)) => {
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} swept", cx.doc.state.name),
                    extension: "stl",
                    bytes: made.stl.clone(),
                });
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.made.as_ref().map(|m| m.mesh.clone())
    }

    fn held(&self) -> Vec<SelItem> {
        let part = self.part.iter();
        part.map(|c| SelItem::Feature(view_id(*c, 0))).collect()
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
