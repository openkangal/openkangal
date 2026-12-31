// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tube or Bar (docs/design/tubes.md): a round or rectangular section, or a
//! size of the standard library, along a curve or typed points, without a
//! sketch of the section. The feature is a Rib whose section is given by
//! numbers.

use super::feature::{self, Outcome};
use super::sweep_rows::{self, GUIDE};
use super::tube_section::{self, is_hollow};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, number_text, Command, Cx, Field, FieldValue, FileRequest, Flow, Pick, Request,
    SelFilter, SelItem, FIELD_DECIMALS,
};
use crate::doc::{BarSection, FeatureId, FeatureKind, Hollow, PathCorner, Reference, Rib};
use crate::i18n::Lang;
use crate::rib::Facts;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const PATH: &str = "f_tube_path";
const POINTS: &str = "f_tube_points";
const CLOSED: &str = "f_tube_closed";
const MERGE: &str = "f_tube_merge_ends";
const HOLLOW: &str = "f_tube_hollow";
const SUM: &str = "f_tube_sum";
const NOTE: &str = "f_tube_state";
const TURN: &str = "f_tube_turn";
const LONGER: [&str; 2] = ["f_tube_longer1", "f_tube_longer2"];
const TEMPLATE: &str = "f_tube_template";

/// The Hollow at the Ends list, in `Hollow::ALL` order.
const HOLLOWS: &[&str] = &["hw_closed", "hw_first_wall", "hw_through"];

/// What the result was made from.
struct Computed {
    data: Rib,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Tube or Bar dialog; also used to redefine one.
pub struct TubeCommand {
    editing: Option<FeatureId>,
    data: Rib,
    /// The points as typed, and what is wrong with them.
    points: String,
    fault: Option<Failure>,
    guide_active: bool,
    filled: [Option<Pick>; 2],
    /// A bend follows the diameter until its radius or kind is chosen.
    own_corner: bool,
    facts: Option<Facts>,
    /// The feature's name in the files it saves.
    name: String,
    computed: Option<Computed>,
}

impl Default for TubeCommand {
    fn default() -> Self {
        let mut data = Rib::bar(BarSection::Round {
            outer: 20.0,
            inner: 16.0,
        });
        data.more.corner = Some(PathCorner::Round { radius: 40.0 });
        TubeCommand {
            editing: None,
            data,
            points: String::new(),
            fault: None,
            guide_active: false,
            filled: [None; 2],
            own_corner: false,
            facts: None,
            name: "Tube".to_owned(),
            computed: None,
        }
    }
}

impl TubeCommand {
    pub fn edit(cx: &Cx, id: FeatureId, data: &Rib) -> Self {
        TubeCommand {
            editing: Some(id),
            data: data.clone(),
            points: points_text(&data.more.points),
            own_corner: true,
            name: cx
                .doc
                .feature(id)
                .map_or_else(String::new, |f| f.name.clone()),
            ..TubeCommand::default()
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        let held = [&self.data.center, &self.data.more.guide];
        let items = held.into_iter().flatten();
        cx.selection = items
            .filter_map(crate::transformation::item_of)
            .collect::<Vec<SelItem>>();
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.fault.as_ref().or_else(|| self.outcome().failure())
    }

    /// Brings the result up to date when the values or the body changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
        let body = input.as_deref();
        let given = (&cx.doc, &cx.build, &self.data, self.editing);
        let (doc, build, data, editing) = given;
        self.facts = crate::rib::facts(doc, build, data, editing, body, &body_of).ok();
        let mut solid = None;
        let missing = data.center.is_none() && data.more.points.is_empty();
        let outcome = if missing {
            Outcome::Missing("err_tube_no_path")
        } else {
            let made = crate::rib::tool(doc, build, data, true, editing, body, &body_of);
            Outcome::noted(made.and_then(|tool| {
                // A hollow that opens the body goes another way in.
                let open = match body {
                    Some(b) => crate::rib::joined(doc, build, data, editing, b, &body_of)?,
                    None => None,
                };
                let note = match open {
                    Some(_) => None,
                    None => feature::body_takes(cx, editing, "Tube", true, "", &tool)?,
                };
                Ok((tool, note))
            }))
            .map(|tool| {
                let mesh = preview_mesh(&tool.solid);
                solid = Some(tool.solid);
                mesh
            })
        };
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
        });
    }

    /// The radius a bend starts with: twice the diameter of a round tube, else
    /// twice the larger side.
    fn bend(&self) -> f64 {
        2.0 * tube_section::widest(&self.data.more.section)
    }
}

/// The points, one to a line.
fn points_text(points: &[[f64; 3]]) -> String {
    let line = |p: &[f64; 3]| p.map(|v| number_text(v, FIELD_DECIMALS)).join("; ");
    points.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// Reads points `x; y; z`, one to a line; also parted by blanks, tabs or
/// commas. A comma with a digit on both sides and blanks or `;` elsewhere in
/// the line is a decimal one.
pub fn read_points(text: &str) -> Result<Vec<[f64; 3]>, Failure> {
    let mut out = Vec::new();
    for (n, line) in (1..).zip(text.lines()) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parted = line.contains(';') || line.contains('\t') || line.contains(' ');
        let decimal = parted && !line.contains(", ");
        let line = match decimal {
            true => line.replace(',', "."),
            false => line.replace(',', " "),
        };
        let cells = line.split([';', '\t', ' ']).filter(|c| !c.is_empty());
        let numbers: Option<Vec<f64>> = cells.map(|c| c.parse().ok()).collect();
        let numbers = numbers.filter(|v| v.iter().all(|x| x.is_finite()));
        let point = numbers.and_then(|v| <[f64; 3]>::try_from(v).ok());
        out.push(point.ok_or(Failure {
            key: "err_tube_point_line",
            detail: Some(crate::body::Detail::raw(n.to_string())),
        })?);
    }
    Ok(out)
}

impl Command for TubeCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        if let Some(fault) = &self.fault {
            return Some(Err(fault.key));
        }
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "tube"
    }

    fn prompt(&self) -> &'static str {
        match self.guide_active {
            true => "prompt_sweep_guide",
            false => "prompt_tube",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn refined(&self) -> bool {
        let more = &self.data.more;
        sweep_rows::refined(more) || more.turn.is_some() || more.longer != [0.0; 2]
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::CenterCurve),
            point: false,
            dialog: true,
        }
    }

    fn multiline(&self, key: &str) -> bool {
        key == POINTS
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let more = &self.data.more;
        let mut rows = vec![row(
            PATH,
            FieldValue::Slot {
                filled: self.filled[0],
                active: !self.guide_active,
            },
        )];
        if self.data.center.is_none() {
            rows.push(row(POINTS, FieldValue::Edit));
            rows.push(row(CLOSED, FieldValue::Bool(more.closed)));
        }
        rows.extend(tube_section::rows(&more.section));
        rows.extend(sweep_rows::corner_rows(more));
        rows.push(row(MERGE, FieldValue::Bool(self.data.merge_ends)));
        if is_hollow(&more.section) {
            let selected = Hollow::ALL.iter().position(|h| *h == more.hollow);
            rows.push(row(
                HOLLOW,
                FieldValue::Choice {
                    options: HOLLOWS,
                    selected: selected.unwrap_or(0),
                },
            ));
        }
        if self.facts.is_some() {
            rows.push(row(SUM, FieldValue::Text));
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        rows.push(row(TURN, FieldValue::Angle(more.turn.unwrap_or(0.0))));
        for (key, v) in LONGER.into_iter().zip(more.longer) {
            rows.push(row(key, FieldValue::Length(v)));
        }
        rows.extend(sweep_rows::size_rows(
            more,
            self.filled[1],
            self.guide_active,
        ));
        if self.template().is_some() {
            rows.push(row(TEMPLATE, FieldValue::Button { enabled: true }));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            POINTS => self.points.clone(),
            SUM => self.facts.as_ref().map_or_else(String::new, |f| {
                let mm = |v: f64| number_text(v, 1);
                let mut out = format!("{} mm, {} mm²", mm(f.length), mm(f.area));
                if f.left_out > 0 {
                    let left_out = crate::i18n::tr(lang, "tube_points_left_out");
                    out += &format!("; {} {left_out}", f.left_out);
                }
                out
            }),
            _ => feature::note_text(key, NOTE, self.note(), lang),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == POINTS {
            self.points = text.to_owned();
            match read_points(text) {
                Ok(points) => {
                    self.data.more.points = points;
                    self.fault = None;
                }
                Err(why) => self.fault = Some(why),
            }
        }
        Ok(())
    }

    fn sync(&mut self, cx: &mut Cx) {
        let pick =
            |r: &Option<Reference>| r.as_ref().map(|r| crate::transformation::pick_of(cx, r));
        self.filled = [pick(&self.data.center), pick(&self.data.more.guide)];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let bend = self.bend();
        if sweep_rows::set(&mut self.data.more, key, &value, bend) {
            self.own_corner = true;
            return;
        }
        if tube_section::set(&mut self.data.more.section, key, &value) {
            // A bend twice the diameter, a corner cut on the mitre.
            if !self.own_corner {
                self.data.more.corner = Some(match self.data.more.section {
                    Some(BarSection::Round { .. }) => PathCorner::Round {
                        radius: self.bend(),
                    },
                    _ => PathCorner::Mitre,
                });
            }
            if !is_hollow(&self.data.more.section) {
                self.data.more.hollow = Hollow::Closed;
            }
            return;
        }
        let more = &mut self.data.more;
        match (key, value) {
            (PATH, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.center = None;
                }
                if active {
                    self.guide_active = false;
                }
            }
            (GUIDE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    more.guide = None;
                }
                self.guide_active = active;
            }
            (CLOSED, FieldValue::Bool(v)) => more.closed = v,
            (MERGE, FieldValue::Bool(v)) => self.data.merge_ends = v,
            (HOLLOW, FieldValue::Choice { selected, .. }) => {
                more.hollow = Hollow::ALL.get(selected).copied().unwrap_or_default();
                // The hollow opens the wall the tube reaches.
                self.data.merge_ends |= more.hollow == Hollow::FirstWall;
            }
            (TURN, FieldValue::Angle(v)) => more.turn = (v != 0.0).then_some(v),
            (key, FieldValue::Length(v)) => {
                if let Some(k) = LONGER.iter().position(|l| *l == key) {
                    more.longer[k] = v;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(r) = crate::transformation::reference_of(item) {
            let held = match self.guide_active {
                true => &mut self.data.more.guide,
                false => &mut self.data.center,
            };
            *held = if held.as_ref() == Some(&r) {
                None
            } else {
                Some(r)
            };
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == TEMPLATE {
            if let Some((diameter, turns)) = self.template() {
                let text = crate::rib::template::sheet(&self.name, diameter, turns);
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} templates", self.name),
                    extension: "svg",
                    bytes: text.into_bytes(),
                });
            }
        }
        Ok(Flow::Continue)
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.center.is_some() || self.data.more.guide.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(fault) = &self.fault {
            return Err(fault.key);
        }
        self.update(cx);
        self.outcome().ready()?;
        let mut data = self.data.clone();
        // The path is one of the two.
        if data.center.is_some() {
            data.more.points.clear();
            data.more.closed = false;
        }
        feature::commit(cx, self.editing, "Tube", FeatureKind::Rib(data));
        Ok(Flow::Finish)
    }
}

impl TubeCommand {
    /// The diameter and the corners templates can be drawn for.
    fn template(&self) -> Option<(f64, &[f64])> {
        let diameter = tube_section::round(&self.data.more.section)?;
        let corners = &self.facts.as_ref()?.corners;
        (!corners.is_empty()).then_some((diameter, corners))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_read_as_people_write_them() {
        let all = [[0.0, 0.0, 0.0], [100.5, -2.0, 30.0]];
        for text in [
            "0; 0; 0\n100.5; -2; 30",
            "0 0 0\n\n100,5 -2 30\n",
            "0,0,0\n100.5, -2, 30",
            "0\t0\t0\n100,5\t-2\t30",
        ] {
            assert_eq!(read_points(text).unwrap(), all, "{text}");
        }
        assert_eq!(read_points(&points_text(&all)).unwrap(), all);
        let wrong = read_points("0; 0; 0\n5; 6").unwrap_err();
        assert_eq!(wrong.key, "err_tube_point_line");
    }
}
