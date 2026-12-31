// SPDX-License-Identifier: AGPL-3.0-or-later
//! Outline as DXF: writes a flat face or a sketch true size for a cutting
//! machine (docs/design/drawn-files.md).

use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, Pick, Request, SelFilter,
    SelItem,
};
use crate::doc::FeatureId;
use crate::export::dxf::{write_outline, Outline};
use crate::flat_outline;
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName};
use crate::units::{LengthUnit, Quantity, UnitSystem};

const OBJECT: &str = "f_outline_object";
const SIZE: &str = "f_outline_size";
const UNIT: &str = "f_outline_unit";
const CORNER: &str = "f_outline_corner";
const PLAIN: &str = "f_outline_plain";
const HELP: &str = "f_outline_help";
const UNITS: [&str; 2] = ["unit_mm", "unit_inch"];

#[derive(Clone, Copy, PartialEq)]
enum Object {
    Face(FaceName),
    Sketch(FeatureId),
}

pub struct OutlineDxf {
    object: Option<Object>,
    outline: Option<Outline>,
    size: String,
    inches: bool,
    /// The lower left corner at the origin, not where the axes have it.
    corner: bool,
    /// Splines and ellipses as short lines.
    plain: bool,
    help: bool,
}

impl Default for OutlineDxf {
    fn default() -> Self {
        OutlineDxf {
            object: None,
            outline: None,
            size: String::new(),
            inches: false,
            corner: true,
            plain: false,
            help: false,
        }
    }
}

impl OutlineDxf {
    fn made(&self, cx: &Cx) -> Result<Outline, &'static str> {
        match self.object.ok_or("err_outline_pick")? {
            Object::Face(face) => flat_outline::of_face(&cx.doc, &cx.build, &face),
            Object::Sketch(id) => flat_outline::of_sketch(&cx.doc, id, self.help),
        }
    }

    fn take(&mut self, cx: &Cx, object: Object) -> Result<(), &'static str> {
        let before = self.object.replace(object);
        match self.made(cx) {
            Ok(outline) => {
                self.show(cx, outline);
                Ok(())
            }
            Err(e) => {
                self.object = before;
                Err(e)
            }
        }
    }

    fn show(&mut self, cx: &Cx, outline: Outline) {
        let [lo, hi] = outline.corners();
        let nf = cx.options.number_format();
        let one = |v: f64| nf.number(Quantity::Length, v);
        let size = hi - lo;
        let suffix = nf.suffix(Quantity::Length);
        self.size = format!("{} x {}{suffix}", one(size.x), one(size.y));
        self.outline = Some(outline);
    }

    /// What of the selection has an outline.
    fn object_of(cx: &Cx, item: &SelItem) -> Option<Object> {
        match item {
            SelItem::Sub {
                name: SubName::Face(face),
                ..
            } => Some(Object::Face(*face)),
            SelItem::Feature(id) if cx.doc.sketch(*id).is_some() => Some(Object::Sketch(*id)),
            SelItem::Element { sketch, .. } => Some(Object::Sketch(*sketch)),
            _ => None,
        }
    }
}

impl Command for OutlineDxf {
    fn id(&self) -> &'static str {
        "outline_dxf"
    }

    fn prompt(&self) -> &'static str {
        "prompt_outline_dxf"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchSupport),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // By the unit, not by how it is written: feet with inches have no
        // sign of their own behind the number.
        self.inches = match cx.options.document_units {
            Some(units) => matches!(units, UnitSystem::Inch | UnitSystem::FootInch),
            None => matches!(
                cx.options.number_format().length,
                LengthUnit::Inch
                    | LengthUnit::FootInch
                    | LengthUnit::Foot
                    | LengthUnit::Thou
                    | LengthUnit::Yard
            ),
        };
        // The sketch being drawn is meant when nothing else is chosen.
        let chosen = cx.selection.iter().find_map(|i| Self::object_of(cx, i));
        if let Some(object) = chosen.or(cx.active_sketch.map(Object::Sketch)) {
            self.take(cx, object)?;
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![row(
            OBJECT,
            FieldValue::Slot {
                filled: self.object.map(|o| match o {
                    Object::Face(f) => Pick::Face(f),
                    Object::Sketch(id) => Pick::Feature(id),
                }),
                active: true,
            },
        )];
        if self.outline.is_some() {
            rows.push(row(SIZE, FieldValue::Text));
        }
        rows.push(row(
            UNIT,
            FieldValue::Choice {
                options: &UNITS,
                selected: usize::from(self.inches),
            },
        ));
        if matches!(self.object, Some(Object::Sketch(_))) {
            rows.push(row(HELP, FieldValue::Bool(self.help)));
        }
        rows.push(more_heading());
        rows.push(row(CORNER, FieldValue::Bool(self.corner)));
        rows.push(row(PLAIN, FieldValue::Bool(self.plain)));
        rows
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SIZE => self.size.clone(),
            _ => String::new(),
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (OBJECT, FieldValue::Slot { filled: None, .. }) => {
                self.object = None;
                self.outline = None;
            }
            (UNIT, FieldValue::Choice { selected, .. }) => self.inches = selected == 1,
            (CORNER, FieldValue::Bool(on)) => self.corner = on,
            (PLAIN, FieldValue::Bool(on)) => self.plain = on,
            (HELP, FieldValue::Bool(on)) => {
                self.help = on;
                if let Ok(outline) = self.made(cx) {
                    self.show(cx, outline);
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let taken = Self::object_of(cx, item)
            .ok_or("err_outline_pick")
            .and_then(|o| self.take(cx, o));
        if let Err(e) = taken {
            cx.note = Some(("outline_refused", crate::i18n::tr(Lang::En, e).to_owned()));
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut outline = self.made(cx)?;
        if self.corner {
            outline = flat_outline::at_corner(&outline);
        }
        let mut name = cx.doc.state.name.clone();
        if let Some(Object::Sketch(id)) = self.object {
            if let Some(f) = cx.doc.feature(id) {
                name = format!("{name} {}", f.name);
            }
        }
        cx.file_request = Some(FileRequest::Export {
            name,
            extension: "dxf",
            bytes: write_outline(&outline, self.inches, self.plain).into_bytes(),
        });
        Ok(Flow::Finish)
    }
}
