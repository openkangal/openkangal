// SPDX-License-Identifier: AGPL-3.0-or-later
//! Distance in Motion (docs/design/kinematics.md): how near two components
//! come while a command goes through its range, as a curve, a least value and
//! a table.

use super::super::absent_rows::{AbsentRows, ABSENT};
use super::joint::part;
use super::range::Range;
use crate::asm_flexible::AsBuilt;
use crate::clash::Gap;
use crate::command::{
    number_text, Axis, Chart, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Pick,
    Request, SelFilter, SelItem, Series, Unit,
};
use crate::kinematics::distance::distances;
use crate::kinematics::Motion;
use crate::product::{view_id, ComponentId};
use crate::units::{NumberFormat, Quantity};

const PARTS: [&str; 2] = ["f_kin_gap_1", "f_kin_gap_2"];

pub struct DistanceInMotion {
    range: Range,
    parts: [Option<ComponentId>; 2],
    active: usize,
    /// The value of the command and the distance at each position.
    found: Vec<(f64, Gap)>,
    /// What of the two is not measured.
    absent: AbsentRows,
    refused: Option<&'static str>,
    /// The units of the curve.
    format: NumberFormat,
}

impl Default for DistanceInMotion {
    fn default() -> Self {
        DistanceInMotion {
            range: Range::new(36, 1000),
            parts: [None; 2],
            active: 0,
            found: Vec::new(),
            absent: AbsentRows::default(),
            refused: None,
            format: NumberFormat::default(),
        }
    }
}

impl DistanceInMotion {
    pub fn new() -> Self {
        Self::default()
    }

    fn both(&self) -> Option<[ComponentId; 2]> {
        let [a, b] = self.parts;
        a.zip(b).map(|(a, b)| [a, b]).filter(|[a, b]| a != b)
    }

    fn compute(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let two = self.both().ok_or("err_kin_gap_two")?;
        self.absent = AbsentRows::of(cx, &two.map(|c| view_id(c, 0)));
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let positions = self.range.positions();
        let gaps = distances(p, &built, two, &positions).ok_or("err_kin_gap_none")?;
        self.found = positions.iter().map(|at| at.value).zip(gaps).collect();
        Ok(())
    }

    /// Where they are nearest, and how near.
    fn least(&self) -> Option<(f64, Gap)> {
        let nearest = (self.found.iter()).min_by(|a, b| a.1.distance.total_cmp(&b.1.distance))?;
        let gap = self.found.iter().map(|f| f.1).reduce(Gap::nearer)?;
        Some((nearest.0, gap))
    }

    fn table(&self, f: &NumberFormat) -> String {
        let (head, one) = self.range.column(f);
        let (unit, length) = f.column(Quantity::Length);
        let mut out = format!("{head},distance ({unit}),overlap,accuracy ({unit})\n");
        for (value, gap) in &self.found {
            let [value, distance] = [value / one, gap.distance / length].map(|v| number_text(v, 6));
            let overlap = if gap.overlap { "yes" } else { "no" };
            // Empty where the distance is exact.
            let off = gap
                .accuracy
                .map_or_else(String::new, |v| number_text(v / length, 6));
            out += &format!("{value},{distance},{overlap},{off}\n");
        }
        out
    }
}

impl Command for DistanceInMotion {
    fn id(&self) -> &'static str {
        "kin_distance"
    }

    fn prompt(&self) -> &'static str {
        match self.both() {
            Some(_) => "prompt_kin_gap_run",
            None => "prompt_kin_gap",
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
        self.format = cx.options.reading_format();
        self.range.begin(cx)?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out: Vec<Field> = (0..2)
            .map(|i| {
                let filled = self.parts[i].map(|c| Pick::Feature(view_id(c, 0)));
                let active = self.active == i;
                field(PARTS[i], FieldValue::Slot { filled, active })
            })
            .collect();
        out.extend(self.range.fields("f_kin_gap_steps"));
        let enabled = self.both().is_some();
        out.push(field("f_kin_gap_run", FieldValue::Button { enabled }));
        if !self.found.is_empty() {
            out.extend(self.absent.field());
        }
        if let Some((at, gap)) = self.least() {
            let reading = |value, unit, approx| FieldValue::Reading {
                value,
                unit,
                approx,
            };
            out.push(field("f_kin_gap_chart", FieldValue::Chart));
            out.push(field(
                "f_kin_gap_least",
                reading(gap.distance, Unit::Length, gap.accuracy.is_some()),
            ));
            if let Some(off) = gap.accuracy {
                let reading = reading(off, Unit::Length, true);
                out.push(field("f_kin_gap_accuracy", reading));
            }
            out.push(field("f_kin_gap_at", reading(at, self.range.unit(), false)));
            if gap.overlap {
                let text = FieldValue::Info("kin_gap_overlap");
                out.push(field("f_kin_gap_note", text));
            }
            let enabled = true;
            out.push(field("f_kin_gap_export", FieldValue::Button { enabled }));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == ABSENT {
            return self.absent.rows();
        }
        self.range.rows()
    }

    fn chart(&self, _key: &str) -> Chart {
        let (title, one) = self.range.column(&self.format);
        let title = match self.range.motion() {
            Some(Motion::Length) => title.replacen('l', "L", 1),
            _ => title.replacen('a', "A", 1),
        };
        let (unit, length) = self.format.column(Quantity::Length);
        let axis = |title: &str| Axis {
            title: title.to_owned(),
            logarithmic: false,
        };
        let points = (self.found.iter()).map(|(v, g)| [v / one, g.distance / length]);
        Chart {
            x: axis(&title),
            y: axis(&format!("Distance ({unit})")),
            series: vec![Series {
                name: "Distance".into(),
                points: points.collect(),
            }],
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key != ABSENT && self.range.choose(row) {
            self.found.clear();
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_kin_gap_steps", FieldValue::Integer { value, .. }) => self.range.set_steps(value),
            (key, FieldValue::Slot { filled, .. }) => {
                let Some(i) = PARTS.iter().position(|k| *k == key) else {
                    return;
                };
                self.active = i;
                if filled.is_none() {
                    self.parts[i] = None;
                }
            }
            _ => return,
        }
        // What was found is of other choices.
        self.found.clear();
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match part(cx, item) {
            Ok(c) => {
                self.parts[self.active] = Some(c);
                self.active = 1 - self.active;
                self.found.clear();
            }
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_kin_gap_run" => self.compute(cx)?,
            "f_kin_gap_export" => {
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} distance", cx.doc.state.name),
                    extension: "csv",
                    bytes: self.table(&cx.options.reading_format()).into_bytes(),
                });
                cx.note = self.absent.note();
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let parts = self.parts.iter().flatten();
        parts.map(|c| SelItem::Feature(view_id(*c, 0))).collect()
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
