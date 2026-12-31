// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Design > Connect Curve: its dialog (docs/design/curve-laws.md).

use super::*;

const BASE: usize = 4;
const CONNECT_BOXES: [&str; 5] = [
    "f_connect_curve1",
    "f_connect_point1",
    "f_connect_curve2",
    "f_connect_point2",
    "f_connect_base",
];

/// The least tension a drag gives.
const LEAST: f64 = 0.05;

/// Surface Design > Connect Curve.
pub struct ConnectCommand {
    editing: Option<FeatureId>,
    data: ConnectCurve,
    active: usize,
    picks: [Option<Pick>; 5],
    /// Where the tensions are dragged in the view.
    pulls: Option<[Pull; 2]>,
    result: Outcome<Mesh>,
}

impl ConnectCommand {
    pub fn new() -> ConnectCommand {
        ConnectCommand {
            editing: None,
            data: ConnectCurve::default(),
            active: 0,
            picks: Default::default(),
            pulls: None,
            result: Outcome::Missing("err_gsd_missing"),
        }
    }

    pub fn edit(id: FeatureId, x: &ConnectCurve) -> ConnectCommand {
        ConnectCommand {
            editing: Some(id),
            data: x.clone(),
            ..ConnectCommand::new()
        }
    }

    fn end(&mut self, i: usize) -> &mut ConnectEnd {
        if i == 0 {
            &mut self.data.first
        } else {
            &mut self.data.second
        }
    }

    /// The reference box `i` holds (curve 1, point 1, curve 2, point 2).
    fn slot(&mut self, i: usize) -> &mut Option<Reference> {
        if i == BASE {
            return &mut self.data.base;
        }
        let end = self.end(i / 2);
        if i % 2 == 0 {
            &mut end.curve
        } else {
            &mut end.point
        }
    }

    fn holds(&self, i: usize) -> Option<&Reference> {
        if i == BASE {
            return self.data.base.as_ref();
        }
        let end = if i < 2 {
            &self.data.first
        } else {
            &self.data.second
        };
        if i % 2 == 0 {
            end.curve.as_ref()
        } else {
            end.point.as_ref()
        }
    }

    /// The handle of end `e`.
    fn handle(&self, e: usize, pull: &Pull) -> DVec3 {
        let end = [&self.data.first, &self.data.second][e];
        pull.at + pull.way * (pull.reach * end.tension)
    }

    fn outcome(&self, cx: &Cx) -> Outcome<Body> {
        if self.data.first.curve.is_none() || self.data.second.curve.is_none() {
            return Outcome::Missing("err_gsd_missing");
        }
        if upstream(
            cx,
            self.editing,
            &FeatureKind::ConnectCurve(self.data.clone()),
        ) {
            return Outcome::Failed("err_ref_later".into());
        }
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        Outcome::of(crate::law::connect(
            &cx.doc,
            &cx.build,
            &self.data,
            self.editing.unwrap_or(FeatureId(0)),
            &body,
        ))
    }
}

impl Default for ConnectCommand {
    fn default() -> Self {
        ConnectCommand::new()
    }
}

/// The row keys of end `i`: continuity, tension, reverse.
const END_ROWS: [[&str; 3]; 2] = [
    [
        "f_connect_continuity1",
        "f_connect_tension1",
        "f_connect_reverse1",
    ],
    [
        "f_connect_continuity2",
        "f_connect_tension2",
        "f_connect_reverse2",
    ],
];

impl Command for ConnectCommand {
    fn id(&self) -> &'static str {
        "gsd_connect"
    }

    fn prompt(&self) -> &'static str {
        if self.active == BASE {
            "prompt_connect_base"
        } else if self.active % 2 == 0 {
            "prompt_gsd_wire_curve"
        } else {
            "prompt_gsd_point"
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        for (e, end) in [&self.data.first, &self.data.second]
            .into_iter()
            .enumerate()
        {
            for i in [2 * e, 2 * e + 1] {
                rows.push(row(
                    CONNECT_BOXES[i],
                    FieldValue::Slot {
                        filled: self.picks[i],
                        active: self.active == i,
                    },
                ));
            }
            let [continuity, tension, reverse] = END_ROWS[e];
            rows.push(choice(
                continuity,
                Continuity::LABELS,
                end.continuity.index(),
            ));
            rows.push(row(tension, FieldValue::Number(end.tension)));
            rows.push(row(reverse, FieldValue::Bool(end.reversed)));
        }
        rows.push(row(
            CONNECT_BOXES[BASE],
            FieldValue::Slot {
                filled: self.picks[BASE],
                active: self.active == BASE,
            },
        ));
        rows.push(row("f_connect_trim", FieldValue::Bool(self.data.trim)));
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let FieldValue::Slot { filled, active } = value {
            if let Some(i) = CONNECT_BOXES.iter().position(|k| *k == key) {
                if filled.is_none() {
                    *self.slot(i) = None;
                }
                if active {
                    self.active = i;
                }
            }
            return;
        }
        if let ("f_connect_trim", FieldValue::Bool(v)) = (key, &value) {
            self.data.trim = *v;
            return;
        }
        for (e, keys) in END_ROWS.iter().enumerate() {
            let Some(k) = keys.iter().position(|x| *x == key) else {
                continue;
            };
            let end = self.end(e);
            match (k, &value) {
                (0, FieldValue::Choice { selected, .. }) => {
                    end.continuity = Continuity::ALL[(*selected).min(Continuity::ALL.len() - 1)];
                }
                (1, FieldValue::Number(v)) => end.tension = *v,
                (2, FieldValue::Bool(v)) => end.reversed = *v,
                _ => {}
            }
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        for i in 0..CONNECT_BOXES.len() {
            self.picks[i] = self.holds(i).map(|r| crate::transformation::pick_of(cx, r));
        }
        self.result = self.outcome(cx).map(|b| preview_mesh(&b.solid));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        self.pulls = crate::law::pulls(&cx.doc, &cx.build, &self.data, &body).ok();
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let i = self.active;
        let r = if i % 2 == 0 {
            curve_pick(cx, item)
        } else {
            crate::transformation::reference_of(item)
                .filter(|r| wf::point(&cx.doc, &cx.build, &final_body(&cx.build), r).is_ok())
        };
        let Some(r) = r.filter(|r| !cyclic(cx, self.editing, r)) else {
            return Flow::Continue;
        };
        let slot = self.slot(i);
        *slot = (slot.as_ref() != Some(&r)).then_some(r);
        // On to the other curve while it is empty.
        if i == 0 && self.data.second.curve.is_none() {
            self.active = 2;
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    /// A handle at each end that has a direction to pull in.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        for (e, pull) in self.pulls.iter().flatten().enumerate() {
            let at = self.handle(e, pull);
            out.curves.push([pull.at, at]);
            out.handles.push(at);
        }
        out
    }

    fn drags_handles(&self) -> bool {
        self.pulls.is_some()
    }

    fn drag_handle(&mut self, cx: &mut Cx, index: usize, by: DVec3) -> bool {
        let Some(pull) = self.pulls.and_then(|p| p.get(index).copied()) else {
            return false;
        };
        // The cursor moves square to the view: of a direction seen at a
        // slant it shows only a part of the way.
        let seen = cx
            .camera
            .map_or(1.0, |c| 1.0 - (c.rot * pull.way).z.powi(2));
        let more = by.dot(pull.way) / (seen.max(0.05) * pull.reach);
        let end = self.end(index);
        // Two decimals: a drag gives a number one can read.
        end.tension = ((end.tension + more).max(LEAST) * 100.0).round() / 100.0;
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        feature::commit(
            cx,
            self.editing,
            "Connect",
            FeatureKind::ConnectCurve(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
