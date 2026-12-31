// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trace (docs/design/kinematics.md "Trace"): the path of a point of a part
//! while a command goes through its range, drawn in the view, measured,
//! written as a table, and given to the part it is seen from as a curve with
//! the borders of a slot beside it.

use super::super::asm_pick::{choose, refusal_of, slot, Chosen};
use super::joint::part;
use super::range::Range;
use crate::asm_constraint::Element;
use crate::command::{number_text, FileRequest, Overlay, Pick, Unit};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelFilter, SelItem};
use crate::commands::feature::note_text;
use crate::doc::FeatureKind;
use crate::i18n::{tr, Lang};
use crate::kinematics::trace::{trace, Path};
use crate::kinematics::way::{once, Way};
use crate::naming::SubRef;
use crate::product::{view_id, ComponentId};
use crate::table_curve::TableCurve;
use crate::units::{NumberFormat, Quantity};
use crate::workspace::given_feature::GivenFeature;
use glam::DVec3;
use kangal_kernel::curve::Curve;

const INTO: &str = "f_kin_trace_into";
const SLOT: &str = "f_kin_trace_slot";
const PIN: &str = "f_kin_trace_pin";
const NOTE: &str = "f_kin_trace_note";

/// The most points a path has.
const MOST: i64 = 5000;

pub struct Trace {
    range: Range,
    /// The point, the part it is on and where it is.
    point: Option<(Chosen, ComponentId, DVec3)>,
    /// The part it is seen from; the product when empty.
    from: Option<ComponentId>,
    /// Whether the next pick is the part it is seen from.
    picks_from: bool,
    path: Option<Path>,
    /// OK gives the path to the part it is seen from.
    into: bool,
    /// The radius of the pin whose slot goes with it, and whether it does.
    pin: f64,
    slot: bool,
    refused: Option<&'static str>,
}

/// The point `item` stands for: a corner, the centre of a circular edge or
/// of a sphere.
pub(super) fn point_of(cx: &Cx, item: &SelItem, element: &Element) -> Result<DVec3, &'static str> {
    match *element {
        Element::Point(p) => return Ok(p),
        Element::Sphere { center, .. } => return Ok(center),
        _ => {}
    }
    let SelItem::Sub { feature, name } = item else {
        return Err("err_kin_trace_point");
    };
    let shape = cx.build.shapes.iter().find(|s| s.feature == *feature);
    let edge = shape.and_then(|s| match s.resolve(name) {
        Ok(SubRef::Edge(e)) => s.solid.edges.get(e),
        _ => None,
    });
    match edge.map(|e| &e.curve) {
        Some(Curve::Circle(c)) => Ok(c.center),
        _ => Err("err_kin_trace_point"),
    }
}

impl Trace {
    pub fn new() -> Self {
        Trace {
            range: Range::new(72, MOST),
            point: None,
            from: None,
            picks_from: false,
            path: None,
            into: false,
            pin: 5.0,
            slot: false,
            refused: None,
        }
    }

    fn compute(&mut self) {
        self.path = match (self.range.machine(), &self.point) {
            (Some(machine), Some((_, part, at))) => trace(
                machine,
                self.range.chosen(),
                (*part, *at),
                self.from,
                self.range.steps(),
            ),
            _ => None,
        };
    }

    /// The path in the axes of the part it is seen from, once.
    fn way(&self) -> Option<Way> {
        let to = self.range.machine()?.placement(self.from?)?.inverse();
        let points = self.path.as_ref()?.points.iter();
        let points: Vec<DVec3> = points.map(|a| to.point(a.point)).collect();
        Some(once(&points))
    }

    /// The curve for the part and the borders of the slot.
    fn curves(&self) -> Result<(Way, Vec<TableCurve>), &'static str> {
        let way = self.way().ok_or("err_kin_trace_part")?;
        if way.points.len() < 3 {
            return Err("err_kin_trace_still");
        }
        let borders = match self.slot {
            true => way.slot(self.pin)?.to_vec(),
            false => Vec::new(),
        };
        Ok((way, borders))
    }

    /// The path as a table: the value of the command, the point and the way
    /// to it.
    fn table(&self, f: &NumberFormat) -> Option<String> {
        let path = self.path.as_ref()?;
        let (head, one) = self.range.column(f);
        let (unit, length) = f.column(Quantity::Length);
        let mut out = format!("{head},x ({unit}),y ({unit}),z ({unit}),way ({unit})\n");
        let mut way = 0.0;
        let mut last = path.points.first()?.point;
        for at in &path.points {
            way += last.distance(at.point);
            last = at.point;
            let [x, y, z] = at.point.to_array();
            let [x, y, z, way] = [x, y, z, way].map(|v| v / length);
            let row = [at.value / one, x, y, z, way].map(|v| number_text(v, 6));
            out += &row.join(",");
            out.push('\n');
        }
        Some(out)
    }
}

impl Default for Trace {
    fn default() -> Self {
        Trace::new()
    }
}

impl Command for Trace {
    fn id(&self) -> &'static str {
        "kin_trace"
    }

    fn prompt(&self) -> &'static str {
        if self.picks_from {
            "prompt_kin_trace_from"
        } else {
            "prompt_kin_trace"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.picks_from {
                SelFilter::Component
            } else {
                SelFilter::AsmElement
            }),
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
        let length = |value| FieldValue::Reading {
            value,
            unit: Unit::Length,
            approx: true,
        };
        let mut out = vec![
            field(
                "f_kin_trace_point",
                slot(self.point.as_ref().map(|(c, ..)| c), !self.picks_from),
            ),
            field(
                "f_kin_trace_from",
                FieldValue::Slot {
                    filled: self.from.map(|c| Pick::Feature(view_id(c, 0))),
                    active: self.picks_from,
                },
            ),
        ];
        out.extend(self.range.fields("f_kin_trace_steps"));
        if let Some((path, [lo, hi])) = self.path.as_ref().and_then(|p| Some((p, p.extent()?))) {
            let corner = |v: DVec3| FieldValue::ReadingPoint {
                v: v.to_array(),
                approx: true,
            };
            out.push(field("f_kin_trace_length", length(path.length)));
            out.push(field("f_kin_trace_low", corner(lo)));
            out.push(field("f_kin_trace_high", corner(hi)));
        }
        if self.from.is_some() {
            out.push(field(INTO, FieldValue::Bool(self.into)));
            if self.into {
                out.push(field(SLOT, FieldValue::Bool(self.slot)));
                if self.slot {
                    out.push(field(PIN, FieldValue::Length(self.pin)));
                }
                let told = self.path.is_some().then(|| self.curves());
                if told.is_some_and(|c| c.map_or(true, |(way, _)| way.more)) {
                    out.push(field(NOTE, FieldValue::Text));
                }
            }
        }
        out.push(field(
            "f_kin_trace_export",
            FieldValue::Button {
                enabled: self.path.is_some(),
            },
        ));
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.range.rows()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match self.curves() {
            Ok((way, _)) if key == NOTE && way.more => tr(lang, "kin_trace_once").to_owned(),
            Err(why) => note_text(key, NOTE, Some(&why.into()), lang),
            _ => String::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        if self.range.choose(row) {
            self.compute();
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_kin_trace_point", FieldValue::Slot { filled, .. }) => {
                self.picks_from = false;
                if filled.is_none() {
                    self.point = None;
                }
            }
            ("f_kin_trace_from", FieldValue::Slot { filled, .. }) => {
                self.picks_from = true;
                if filled.is_none() {
                    self.from = None;
                }
            }
            ("f_kin_trace_steps", FieldValue::Integer { value, .. }) => {
                self.range.set_steps(value);
            }
            (INTO, FieldValue::Bool(on)) => return self.into = on,
            (SLOT, FieldValue::Bool(on)) => return self.slot = on,
            (PIN, FieldValue::Length(v)) => return self.pin = v,
            _ => return,
        }
        self.compute();
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if self.picks_from {
            match part(cx, item) {
                Ok(c) => self.from = Some(c),
                Err(why) => self.refused = Some(why),
            }
        } else {
            let found = choose(cx, item).and_then(|(c, part)| {
                let element = c.element.ok_or("err_asm_pick_element")?;
                let at = point_of(cx, item, &element)?;
                Ok((c, part, at))
            });
            match found {
                Ok(found) => self.point = Some(found),
                Err(why) => self.refused = Some(why),
            }
        }
        self.compute();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        if self.picks_from {
            Some("err_kin_pick_part")
        } else {
            refusal_of(cx, item)
        }
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        let point = |c: Chosen| point_of(cx, item, c.element.as_ref()?).ok();
        self.picks_from || choose(cx, item).is_ok_and(|(c, _)| point(c).is_some())
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let table = self.table(&cx.options.reading_format());
        if let ("f_kin_trace_export", Some(table)) = (key, table) {
            cx.file_request = Some(FileRequest::Export {
                name: format!("{} trace", cx.doc.state.name),
                extension: "csv",
                bytes: table.into_bytes(),
            });
        }
        Ok(Flow::Continue)
    }

    fn overlay(&self) -> Overlay {
        let points = self.path.as_ref().map_or(&[][..], |p| &p.points);
        Overlay {
            curves: points
                .windows(2)
                .map(|w| [w[0].point, w[1].point])
                .collect(),
            ..Overlay::default()
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(from) = self.from.filter(|_| self.into && self.path.is_some()) else {
            return Ok(Flow::Finish);
        };
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let part = p.component(from).and_then(|c| c.document());
        let document = part.ok_or("err_given_no_part")?.to_owned();
        let (way, borders) = self.curves()?;
        let kind = |c: TableCurve| FeatureKind::TableCurve(Box::new(c));
        cx.analysis.given_feature = Some(GivenFeature {
            document,
            base: "Trace",
            kind: kind(way.curve()),
            beside: (borders.into_iter())
                .map(|b| ("Slot Border", kind(b)))
                .collect(),
        });
        Ok(Flow::Finish)
    }
}
