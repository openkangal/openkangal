// SPDX-License-Identifier: AGPL-3.0-or-later
//! Graph of a Mechanism (docs/design/kinematics.md "Graph"): the way, the
//! speed and the acceleration of a joint or a point as curves over the time
//! or over a joint, and as a table.

use super::super::asm_pick::{choose, refusal_of, slot, Chosen};
use super::range::Range;
use super::trace::point_of;
use super::{joint_in_use, mechanism_in_use};
use crate::command::{Axis, Chart, Series};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelFilter, SelItem};
use crate::i18n::{tr, Lang};
use crate::kinematics::command_law::Laws;
use crate::kinematics::graph::{graph, greatest, Of, Place, Way};
use crate::kinematics::{JointId, Mechanism, Motion};
use crate::product::ComponentId;
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_cmd_base::table::{head, text_row, Cell, Table};

/// The most places a curve has.
const MOST: i64 = 5000;

/// The charts and the texts of their greatest values.
const CHARTS: [&str; 3] = [
    "f_kin_graph_way",
    "f_kin_graph_speed",
    "f_kin_graph_acceleration",
];
const MOTIONS: [&str; 2] = ["kin_graph_even", "kin_graph_laws"];
const ALONG: [&str; 4] = [
    "kin_graph_whole",
    "kin_graph_x",
    "kin_graph_y",
    "kin_graph_z",
];

pub struct Graph {
    range: Range,
    mechanism: Option<Mechanism>,
    laws: Option<Laws>,
    by_laws: bool,
    /// How long the motion lasts, seconds.
    seconds: f64,
    /// The joints that have an angle or a length, by name.
    joints: Vec<(JointId, Motion, String)>,
    chosen: Option<usize>,
    /// Instead of a joint: a point, its part and where it is.
    point: Option<(Chosen, ComponentId, DVec3)>,
    along: usize,
    /// The joint the curves are drawn over; the time when empty.
    over: Option<usize>,
    places: Vec<Place>,
    /// Where the speed and the acceleration are greatest, between the steps too.
    most: [Option<Place>; 2],
    format: NumberFormat,
    refused: Option<&'static str>,
}

impl Default for Graph {
    fn default() -> Self {
        Graph {
            range: Range::new(180, MOST),
            mechanism: None,
            laws: None,
            by_laws: false,
            seconds: 1.0,
            joints: Vec::new(),
            chosen: None,
            point: None,
            along: 0,
            over: None,
            places: Vec::new(),
            most: [None; 2],
            format: NumberFormat::default(),
            refused: None,
        }
    }
}

/// The units a motion and its two rates are shown in, with what the values
/// in mm, radians and seconds are multiplied by.
fn units(motion: Motion) -> [(Q, f64); 3] {
    match motion {
        Motion::Angle => [
            (Q::Angle, 1.0),
            (Q::AngularVelocity, 30.0 / std::f64::consts::PI),
            (Q::AngularAcceleration, 1.0),
        ],
        Motion::Length => [
            (Q::Length, 1.0),
            (Q::Velocity, 1.0),
            (Q::Acceleration, 1e-3),
        ],
    }
}

impl Graph {
    pub fn new() -> Self {
        Self::default()
    }

    fn compute(&mut self) {
        self.places.clear();
        self.most = [None; 2];
        let (Some(machine), Some(m)) = (self.range.machine(), &self.mechanism) else {
            return;
        };
        let joint = |i: usize| self.joints.get(i).map(|(id, motion, _)| (*id, *motion));
        let of = match &self.point {
            Some((_, part, at)) => Of::Point(*part, *at),
            None => match self.chosen.and_then(joint) {
                Some((id, motion)) => Of::Joint(id, motion),
                None => return,
            },
        };
        let seconds = self.seconds;
        let way = match self.laws.as_ref().filter(|_| self.by_laws) {
            Some(laws) => Way::Laws { laws, seconds },
            None => Way::Even {
                command: self.range.chosen(),
                seconds,
            },
        };
        let over = self.over.and_then(joint);
        let steps = self.range.steps();
        let places = match graph(machine, m, &way, of, over, steps) {
            Ok(places) => places.unwrap_or_default(),
            Err(_) => {
                self.refused = Some("err_kin_law");
                return;
            }
        };
        let most = [0, 1].map(|i| {
            let size = |r: &[DVec3; 2]| self.part(r[i]).abs();
            greatest(machine, m, &way, (of, over), steps, &places, &size)
        });
        (self.places, self.most) = (places, most);
    }

    fn motion(&self) -> Motion {
        match (&self.point, self.chosen.and_then(|i| self.joints.get(i))) {
            (None, Some((_, motion, _))) => *motion,
            _ => Motion::Length,
        }
    }

    /// What of a speed or an acceleration is shown.
    fn part(&self, v: DVec3) -> f64 {
        match (&self.point, self.along) {
            (None, _) | (_, 1) => v.x,
            (_, 2) => v.y,
            (_, 3) => v.z,
            _ => v.length(),
        }
    }

    /// The curves: way, speed and acceleration in the units of the program;
    /// no number where the joints do not tell the rates.
    fn curves(&self) -> [Vec<f64>; 3] {
        let part = |v: DVec3| self.part(v);
        let whole = self.point.is_some() && self.along == 0;
        let (mut way, mut last) = (0.0, self.places.first().map(|p| p.at));
        let mut out: [Vec<f64>; 3] = Default::default();
        for p in &self.places {
            way += last.map_or(0.0, |l| l.distance(p.at));
            last = Some(p.at);
            out[0].push(if whole { way } else { part(p.at) });
            for i in 0..2 {
                out[i + 1].push(p.rates.map_or(f64::NAN, |r| part(r[i])));
            }
        }
        for (values, (_, scale)) in out.iter_mut().zip(units(self.motion())) {
            values.iter_mut().for_each(|v| *v *= scale);
        }
        out
    }

    /// The name of what the curves are over, and its quantity.
    fn base(&self) -> (String, Q) {
        match self.over.and_then(|i| self.joints.get(i)) {
            Some((_, motion, name)) => (name.clone(), units(*motion)[0].0),
            None => (tr(Lang::En, "kin_graph_time").to_owned(), Q::Time),
        }
    }

    /// What is measured, in words.
    fn name(&self) -> String {
        match (&self.point, self.chosen.and_then(|i| self.joints.get(i))) {
            (Some(_), _) => format!(
                "{}, {}",
                tr(Lang::En, "f_kin_graph_point"),
                tr(Lang::En, ALONG[self.along])
            ),
            (None, Some((_, _, name))) => name.clone(),
            _ => String::new(),
        }
    }

    fn gaps(&self) -> usize {
        self.places.iter().filter(|p| p.rates.is_none()).count()
    }

    /// Whether the motion ended before its time.
    fn short(&self) -> bool {
        let last = self.places.last().map_or(0.0, |p| p.time);
        last < self.seconds * (1.0 - 1e-6)
    }

    fn table(&self) -> Table {
        let f = &self.format;
        let quantities = units(self.motion());
        let (over, q) = self.base();
        let time = tr(Lang::En, "kin_graph_time");
        let mut heads = vec![head(time, f, Q::Time)];
        if self.over.is_some() {
            heads.push(head(&over, f, q));
        }
        for (key, (q, _)) in CHARTS.iter().zip(quantities) {
            heads.push(head(tr(Lang::En, key), f, q));
        }
        let curves = self.curves();
        let row = |(i, p): (usize, &Place)| {
            let mut cells = vec![Cell::of(f, Q::Time, p.time)];
            if self.over.is_some() {
                cells.push(Cell::of(f, q, p.over));
            }
            for (values, (q, _)) in curves.iter().zip(quantities) {
                cells.push(match values[i] {
                    v if v.is_finite() => Cell::of(f, q, v),
                    _ => Cell::text(""),
                });
            }
            cells
        };
        Table {
            heads,
            rows: self.places.iter().enumerate().map(row).collect(),
        }
    }
}

impl Command for Graph {
    fn id(&self) -> &'static str {
        "kin_graph"
    }

    fn prompt(&self) -> &'static str {
        "prompt_kin_graph"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.range.begin(cx)?;
        self.format = cx.options.reading_format();
        let id = mechanism_in_use(cx).ok_or("err_kin_no_mechanism")?;
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let m = p.mechanism(id).ok_or("err_kin_no_mechanism")?;
        let machine = self.range.machine().ok_or("err_kin_not_ready")?;
        // With a freedom that nothing drives no speed is told anywhere.
        if machine.left > 0 || !machine.assembled {
            return Err("err_kin_not_ready");
        }
        for j in &m.joints {
            if machine.broken.iter().any(|(b, _)| *b == j.id) {
                continue;
            }
            for motion in j.kind.motions() {
                let what = match motion {
                    Motion::Angle => "kin_graph_angle",
                    Motion::Length => "kin_graph_length",
                };
                let name = format!("{}, {}", j.name, tr(Lang::En, what));
                self.joints.push((j.id, *motion, name));
            }
        }
        self.laws = Laws::of(&cx.doc, m).map_err(|_| "err_kin_law")?;
        self.by_laws = self.laws.is_some();
        // The joint selected, else what the mechanism is there for: a slide
        // that no command drives, else any other joint, else the driven one.
        let driven = |id: JointId| machine.commands.iter().any(|c| c.joint == id);
        let selected = joint_in_use(cx, m).filter(|id| !driven(*id));
        let score = |(id, motion, _): &(JointId, Motion, String)| {
            let slides = *motion == Motion::Length;
            (Some(*id) == selected, !driven(*id), slides)
        };
        let best = self.joints.iter().map(score).max();
        self.chosen = self.joints.iter().position(|j| Some(score(j)) == best);
        self.mechanism = Some(m.clone());
        self.compute();
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let list = |rows, selected| FieldValue::List { rows, selected };
        let mut out = Vec::new();
        if self.laws.is_some() {
            let motion = FieldValue::Choice {
                options: &MOTIONS,
                selected: usize::from(self.by_laws),
            };
            out.push(field("f_kin_graph_motion", motion));
        }
        let [command, steps] = self.range.fields("f_kin_graph_steps");
        if !self.by_laws {
            out.push(command);
        }
        out.push(field("f_kin_graph_time", FieldValue::Number(self.seconds)));
        out.push(steps);
        let chosen = self.chosen.filter(|_| self.point.is_none());
        out.push(field("f_kin_graph_of", list(self.joints.len(), chosen)));
        let point = slot(self.point.as_ref().map(|(c, ..)| c), true);
        out.push(field("f_kin_graph_point", point));
        if self.point.is_some() {
            let along = FieldValue::Choice {
                options: &ALONG,
                selected: self.along,
            };
            out.push(field("f_kin_graph_along", along));
        }
        let over = self.over.map_or(0, |i| i + 1);
        out.push(field(
            "f_kin_graph_over",
            list(self.joints.len() + 1, Some(over)),
        ));
        if self.places.is_empty() {
            return out;
        }
        out.extend(CHARTS.map(|key| field(key, FieldValue::Chart)));
        out.push(field("f_kin_graph_most_speed", FieldValue::Text));
        out.push(field("f_kin_graph_most_acceleration", FieldValue::Text));
        if self.gaps() > 0 {
            out.push(field("f_kin_graph_gaps", FieldValue::Text));
        }
        if self.short() {
            let note = FieldValue::Info("kin_graph_short");
            out.push(field("f_kin_graph_note", note));
        }
        let enabled = true;
        out.push(field("f_kin_graph_export", FieldValue::Button { enabled }));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let joints = self.joints.iter().map(|(.., name)| text_row(name.clone()));
        match key {
            "f_kin_graph_of" => joints.collect(),
            "f_kin_graph_over" => {
                let time = ListRow {
                    key: "kin_graph_time",
                    items: Vec::new(),
                    text: None,
                };
                std::iter::once(time).chain(joints).collect()
            }
            _ => self.range.rows(),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let i = match key {
            "f_kin_graph_most_speed" => 1,
            "f_kin_graph_most_acceleration" => 2,
            "f_kin_graph_gaps" => {
                return tr(lang, "kin_graph_gaps").replacen("{}", &self.gaps().to_string(), 1);
            }
            _ => return String::new(),
        };
        let Some((place, rates)) = self.most[i - 1].and_then(|p| Some((p, p.rates?))) else {
            return String::new();
        };
        let (_, over) = self.base();
        let text = tr(lang, "kin_graph_at");
        let (q, scale) = units(self.motion())[i];
        let value = scale * self.part(rates[i - 1]);
        text.replacen("{}", &self.format.result(q, value), 1)
            .replacen("{}", &self.format.result(over, place.over), 1)
    }

    fn chart(&self, key: &str) -> Chart {
        let Some(i) = CHARTS.iter().position(|k| *k == key) else {
            return Chart::default();
        };
        let f = &self.format;
        let ((base, over), (q, _)) = (self.base(), units(self.motion())[i]);
        let axis = |title: String| Axis {
            title,
            logarithmic: false,
        };
        let values = &self.curves()[i];
        let points = self.places.iter().zip(values);
        Chart {
            x: axis(head(&base, f, over)),
            y: axis(head(tr(Lang::En, key), f, q)),
            series: vec![Series {
                name: self.name(),
                points: points
                    .map(|(p, v)| [f.to_display(over, p.over), f.to_display(q, *v)])
                    .collect(),
            }],
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            ("f_kin_graph_of", Some(i)) if i < self.joints.len() => {
                self.chosen = Some(i);
                self.point = None;
            }
            ("f_kin_graph_over", Some(i)) if i <= self.joints.len() => {
                self.over = i.checked_sub(1);
            }
            ("f_kin_commands", row) if self.range.choose(row) => {}
            _ => return,
        }
        self.compute();
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_kin_graph_steps", FieldValue::Integer { value, .. }) => self.range.set_steps(value),
            ("f_kin_graph_time", FieldValue::Number(v)) => {
                if !(v.is_finite() && v > 0.0) {
                    self.refused = Some("err_kin_graph_time");
                    return;
                }
                self.seconds = v;
            }
            ("f_kin_graph_motion", FieldValue::Choice { selected, .. }) => {
                self.by_laws = selected == 1 && self.laws.is_some();
            }
            ("f_kin_graph_along", FieldValue::Choice { selected, .. }) => {
                self.along = selected.min(ALONG.len() - 1);
            }
            ("f_kin_graph_point", FieldValue::Slot { filled: None, .. }) => self.point = None,
            _ => return,
        }
        self.compute();
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let found = choose(cx, item).and_then(|(c, part)| {
            let element = c.element.ok_or("err_asm_pick_element")?;
            let at = point_of(cx, item, &element)?;
            Ok((c, part, at))
        });
        match found {
            Ok(found) => {
                self.refused = None;
                self.point = Some(found);
                self.compute();
            }
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        refusal_of(cx, item)
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        let point = |c: Chosen| point_of(cx, item, c.element.as_ref()?).ok();
        choose(cx, item).is_ok_and(|(c, _)| point(c).is_some())
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_kin_graph_export" && !self.places.is_empty() {
            let name = format!("{} motion", cx.doc.state.name);
            cx.file_request = Some(self.table().save(&name));
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
