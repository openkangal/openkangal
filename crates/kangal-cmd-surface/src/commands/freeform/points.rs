// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Control Points part of the freeform dialog: which points a click takes,
//! the rows of the last edit, joints, how far the shape moved
//! (docs/design/freeform-core.md §12).

use super::joints::{joints, Joint};
use super::*;
use crate::command::{number_text, Legend, Shaded, READING_DECIMALS};
use crate::freeform::{moved, CpAxis, CpBox, CpReach, Moved, MOST_HELD};
use std::sync::Arc;

const PICK: &str = "f_ff_cp_pick";
const ALIKE: &str = "f_ff_cp_alike";
const LAW_V: &str = "f_ff_cp_law_v";
const RADIUS_V: &str = "f_ff_cp_radius_v";
const ANGLE_BY: &str = "f_ff_cp_angle";
const ABOUT: &str = "f_ff_cp_about";
const FACTORS: [&str; 3] = ["f_ff_cp_factor_x", "f_ff_cp_factor_y", "f_ff_cp_factor_z"];
const ROUNDS: &str = "f_ff_cp_rounds";
const HELD: [&str; 4] = [
    "f_ff_cp_held_u0",
    "f_ff_cp_held_u1",
    "f_ff_cp_held_v0",
    "f_ff_cp_held_v1",
];
const STEP: &str = "f_ff_cp_step";
const SMOOTH: &str = "f_ff_half_smooth";
const SHOW: &str = "f_ff_cp_show_moved";
const NET_MOVE: &str = "f_ff_cp_net_move";
const OUT: &str = "f_ff_cp_out";
const IN: &str = "f_ff_cp_in";
const JOINTS: &str = "f_ff_cp_joints";
const HOLD: &str = "f_ff_cp_hold";

/// The bands of the picture of the distance, either side of none.
const BANDS: i32 = 4;

/// What a click on a control point takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Take {
    /// The point alone, for a next edit when the last one moves already.
    #[default]
    One,
    /// The point too, or no more when it is taken.
    More,
    /// The row through it along the first direction.
    RowU,
    /// The row through it along the second direction.
    RowV,
    /// All from the last point clicked to this one.
    Box,
}

impl Take {
    const ALL: [Take; 5] = [Take::One, Take::More, Take::RowU, Take::RowV, Take::Box];
    const LABELS: &'static [&'static str] = &[
        "opt_ff_take_one",
        "opt_ff_take_more",
        "opt_ff_take_row_u",
        "opt_ff_take_row_v",
        "opt_ff_take_box",
    ];
}

/// The dialog's state beside the feature it makes.
pub(super) struct PointsForm {
    take: Take,
    /// What an arrow key moves the picked points by, mm.
    step: f64,
    show: bool,
    pub half: Option<Reference>,
    pub half_smooth: bool,
    /// The held rows were typed: they are not set from the joints.
    held_by_hand: bool,
    joints: Vec<Joint>,
    /// The element the joints were looked for on.
    joints_of: Option<Reference>,
    /// The element itself, without the rows put in.
    pub element: Option<Input>,
    moved: Option<Moved>,
    picture: Overlay,
}

impl Default for PointsForm {
    fn default() -> PointsForm {
        PointsForm {
            take: Take::default(),
            step: 0.1,
            show: false,
            half: None,
            half_smooth: false,
            held_by_hand: false,
            joints: Vec::new(),
            joints_of: None,
            element: None,
            moved: None,
            picture: Overlay::default(),
        }
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn whole(key: &'static str, value: u32, min: i64, max: i64) -> Field {
    let value = i64::from(value);
    row(key, FieldValue::Integer { value, min, max })
}

fn list(key: &'static str, options: &'static [&'static str], selected: Option<usize>) -> Field {
    let selected = selected.unwrap_or(0);
    row(key, FieldValue::Choice { options, selected })
}

fn read(key: &'static str, value: f64) -> Field {
    let value = FieldValue::Reading {
        value,
        unit: Unit::Length,
        approx: true,
    };
    row(key, value)
}

impl FreeformCommand {
    /// The last edit, made when there is none (keyed to the net as it is).
    pub(super) fn current(&mut self) -> &mut CpEdit {
        if self.points.edits.is_empty() {
            if let Some(input) = &self.input {
                self.points.net = input.net();
            }
            self.points.edits.push(CpEdit {
                apart: true,
                ..CpEdit::default()
            });
            self.aimless = true;
        }
        self.points.edits.last_mut().expect("an edit")
    }

    /// Point `at` picked: the last edit's point while it moves nothing, else a
    /// new edit at the point with the last one's mode, laws and reach.
    pub(super) fn pick_point(&mut self, at: [u32; 2]) {
        let last = self.current().clone();
        if last.moves() && !std::mem::take(&mut self.aimless) {
            self.points.edits.push(last.anew(at));
        } else {
            let e = self.current();
            e.index = at;
            e.also.clear();
            self.aimless = false;
        }
        if !self.form.held_by_hand {
            self.hold_joints();
        }
    }

    /// The last edit holds as many rows of every border as the joint there
    /// needs, but not where it picks a point of these rows.
    fn hold_joints(&mut self) {
        let net = self.net_counts();
        let mut held = [0; 4];
        for j in &self.form.joints {
            held[j.side] = held[j.side].max(j.rows());
        }
        let e = self.current();
        for (side, rows) in held.into_iter().enumerate() {
            let mut alone = CpEdit::default();
            alone.held[side] = rows;
            if !alone.keeps(e.index, net) {
                e.held[side] = rows;
            }
        }
    }

    pub(super) fn net_counts(&self) -> [u32; 2] {
        self.input.as_ref().map_or([1, 1], Input::net)
    }

    /// Point `at` clicked in the view.
    pub(super) fn take_point(&mut self, at: [u32; 2]) {
        let [n, m] = self.net_counts();
        match self.form.take {
            Take::One => self.pick_point(at),
            Take::RowU | Take::RowV => {
                self.pick_point(at);
                let along = self.form.take == Take::RowU;
                self.current().also = vec![if along {
                    CpBox::over([0, at[1]], [n.max(1) - 1, at[1]])
                } else {
                    CpBox::over([at[0], 0], [at[0], m.max(1) - 1])
                }];
            }
            Take::More if self.points.edits.is_empty() || self.aimless => self.pick_point(at),
            Take::More => {
                let e = self.current();
                let point = CpBox::point(at);
                if let Some(k) = e.also.iter().position(|b| *b == point) {
                    e.also.remove(k);
                } else if !e.takes(at) {
                    e.also.push(point);
                }
            }
            Take::Box if self.points.edits.is_empty() || self.aimless => self.pick_point(at),
            Take::Box => {
                let e = self.current();
                e.also = vec![CpBox::over(e.index, at)];
            }
        }
    }

    /// The handle at `at` dragged by `by`: what is picked with it goes too.
    pub(super) fn drag_point(&mut self, at: [u32; 2], by: DVec3) {
        let last = self.points.edits.last();
        let taken = last.is_some_and(|e| e.takes(at)) && !self.aimless;
        if !taken {
            self.pick_point(at);
        }
        let e = self.current();
        if e.mode != CpMode::Plane {
            if e.moves() {
                // A further move of the same points.
                let mut next = e.anew(e.index);
                next.also = e.also.clone();
                next.mode = CpMode::Plane;
                self.points.edits.push(next);
            } else {
                e.mode = CpMode::Plane;
                e.vector = [0.0; 3];
            }
        }
        let e = self.current();
        // Counted steps add up to what was typed: a nanometre is rounding.
        let sum = DVec3::from_array(e.vector) + by;
        e.vector = sum.to_array().map(|v| (v * 1e9).round() / 1e9);
    }

    /// The handle and the move of one step the way `way` points: along the
    /// nearest axis of the model.
    pub(super) fn step_by(&self, way: DVec3) -> Option<(usize, DVec3)> {
        let e = self.points.edits.last().filter(|_| !self.aimless)?;
        let [n, m] = self.net.as_ref()?.net();
        if e.index[0] >= n || e.index[1] >= m || self.form.step <= 0.0 {
            return None;
        }
        let axis = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .max_by(|a, b| way.dot(*a).abs().total_cmp(&way.dot(*b).abs()))?;
        let along = way.dot(axis);
        let by = axis * self.form.step.copysign(along);
        (along != 0.0).then_some((e.index[0] as usize * m as usize + e.index[1] as usize, by))
    }

    pub(super) fn point_rows(&self) -> Vec<Field> {
        let form = &self.form;
        let [n, m] = self.net_counts();
        let skin = m > 1;
        let e = self.points.edits.last().cloned().unwrap_or(CpEdit {
            apart: true,
            ..CpEdit::default()
        });
        let law = |l: CpLaw| CpLaw::ALL.iter().position(|x| *x == l);
        let length = |key, v| row(key, FieldValue::Length(v));
        let mut rows = vec![list(
            PICK,
            Take::LABELS,
            Take::ALL.iter().position(|x| *x == form.take),
        )];
        rows.push(whole(INDEX_I, e.index[0] + 1, 1, i64::from(n.max(1))));
        rows.push(whole(INDEX_J, e.index[1] + 1, 1, i64::from(m.max(1))));
        rows.push(list(
            MODE,
            CpMode::LABELS,
            CpMode::ALL.iter().position(|x| *x == e.mode),
        ));
        match e.mode {
            CpMode::Normal => rows.push(length(DISTANCE, e.distance)),
            CpMode::Plane | CpMode::MeshLines => {
                rows.push(length(X, e.vector[0]));
                rows.push(length(Y, e.vector[1]));
                rows.push(length(Z, e.vector[2]));
            }
            CpMode::Turn => {
                rows.push(row(ANGLE_BY, FieldValue::Angle(e.angle)));
                rows.push(list(
                    ABOUT,
                    CpAxis::LABELS,
                    CpAxis::ALL.iter().position(|x| *x == e.about),
                ));
            }
            CpMode::Scale => {
                for (key, f) in FACTORS.into_iter().zip(e.factors) {
                    rows.push(row(key, FieldValue::Number(f)));
                }
            }
            CpMode::Smooth => rows.push(whole(ROUNDS, e.rounds, 1, 50)),
            CpMode::StraightU | CpMode::StraightV | CpMode::Flatten | CpMode::Between => {}
        }
        rows.push(list(LAW, CpLaw::LABELS, law(e.law)));
        rows.push(whole(RADIUS, e.radius, 0, 100));
        if skin && e.mode.reaches() {
            rows.push(row(ALIKE, FieldValue::Bool(e.across.is_none())));
            if let Some(a) = e.across {
                rows.push(list(LAW_V, CpLaw::LABELS, law(a.law)));
                rows.push(whole(RADIUS_V, a.radius, 0, 100));
            }
        }
        let most = i64::from(MOST_HELD);
        for (side, key) in HELD.into_iter().enumerate() {
            if side < 2 || skin {
                rows.push(whole(key, e.held[side], 0, most));
            }
        }
        if !form.joints.is_empty() {
            rows.push(row(JOINTS, FieldValue::Text));
            rows.push(row(HOLD, FieldValue::Button { enabled: true }));
        }
        rows.push(row(EDITS, FieldValue::Count(self.points.edits.len())));
        for key in [NEW_EDIT, REMOVE_EDIT, APPLY] {
            let enabled = self.field_enabled(key);
            rows.push(row(key, FieldValue::Button { enabled }));
        }
        rows.extend(self.stage_rows(skin));
        if form.half.is_some() {
            rows.push(row(SMOOTH, FieldValue::Bool(form.half_smooth)));
        }
        rows.push(length(STEP, form.step));
        rows.push(row(SHOW, FieldValue::Bool(form.show)));
        if let Some(d) = &form.moved {
            rows.push(read(OUT, d.out.0));
            if skin {
                rows.push(read(IN, d.inward.0));
            }
            rows.push(read(NET_MOVE, d.net));
        }
        rows
    }

    /// Takes a value of one of the rows here; false when it is none of them.
    pub(super) fn set_point_field(&mut self, key: &str, value: &FieldValue) -> bool {
        let whole = |v: i64, lo: i64, hi: i64| v.clamp(lo, hi) as u32;
        match (key, value) {
            (PICK, FieldValue::Choice { selected, .. }) => {
                if let Some(t) = Take::ALL.get(*selected) {
                    self.form.take = *t;
                }
            }
            (ALIKE, FieldValue::Bool(alike)) => {
                let e = self.current();
                e.across = (!alike).then_some(CpReach {
                    radius: e.radius,
                    law: e.law,
                });
                e.apart |= !alike;
            }
            (LAW_V, FieldValue::Choice { selected, .. }) => {
                if let (Some(l), Some(a)) = (CpLaw::ALL.get(*selected), &mut self.current().across)
                {
                    a.law = *l;
                }
            }
            (RADIUS_V, FieldValue::Integer { value, .. }) => {
                if let Some(a) = &mut self.current().across {
                    a.radius = whole(*value, 0, 100);
                }
            }
            (ANGLE_BY, FieldValue::Angle(v)) => self.current().angle = *v,
            (ABOUT, FieldValue::Choice { selected, .. }) => {
                if let Some(a) = CpAxis::ALL.get(*selected) {
                    self.current().about = *a;
                }
            }
            (ROUNDS, FieldValue::Integer { value, .. }) => {
                self.current().rounds = whole(*value, 1, 50);
            }
            (STEP, FieldValue::Length(v)) => self.form.step = v.max(0.0),
            (SMOOTH, FieldValue::Bool(b)) => self.form.half_smooth = *b,
            (SHOW, FieldValue::Bool(b)) => {
                self.form.show = *b;
                // The picture is made with the result.
                self.made_from = None;
            }
            (_, FieldValue::Number(v)) => {
                let Some(k) = FACTORS.iter().position(|f| *f == key) else {
                    return false;
                };
                self.current().factors[k] = *v;
            }
            (_, FieldValue::Integer { value, .. }) => {
                let Some(k) = HELD.iter().position(|f| *f == key) else {
                    return false;
                };
                self.current().held[k] = whole(*value, 0, i64::from(MOST_HELD));
                self.form.held_by_hand = true;
            }
            _ => return false,
        }
        true
    }

    /// The Hold button.
    pub(super) fn press_point(&mut self, key: &str) {
        if key == HOLD {
            self.hold_joints();
            self.form.held_by_hand = false;
        }
    }

    pub(super) fn point_text(&self, key: &str, lang: Lang) -> Option<String> {
        if key != JOINTS {
            return self.stage_text(key);
        }
        let Some(Input::Surface(now, _)) = &self.net else {
            return Some(String::new());
        };
        let told: Vec<String> = (self.form.joints.iter())
            .filter_map(|j| j.told(now, lang))
            .collect();
        Some(if told.is_empty() {
            crate::i18n::tr(lang, "ff_joints_kept").to_string()
        } else {
            told.join(" ")
        })
    }

    /// Looks for the joints of another element, and reads how far the shape
    /// moved.
    pub(super) fn sync_points(&mut self, cx: &Cx) {
        if self.form.joints_of != self.points.element {
            self.form.joints_of = self.points.element.clone();
            let owner = (self.points.element.as_ref()).and_then(|r| r.features().last().copied());
            self.form.joints = match (&self.input, owner) {
                (Some(input), Some(owner)) => joints(cx, input, owner, self.editing),
                _ => Vec::new(),
            };
        }
    }

    pub(super) fn sync_moved(&mut self) {
        self.form.moved = match (&self.form.element, &self.net) {
            (Some(old), Some(new)) if self.form.show => moved(old, new),
            _ => None,
        };
        self.form.picture = self
            .form
            .moved
            .as_ref()
            .map_or_else(Overlay::default, picture);
    }

    /// What the view shows beside the net: the picked points and how far the
    /// shape moved.
    pub(super) fn point_overlay(&self, points: &[DVec3]) -> Overlay {
        let mut out = self.form.picture.clone();
        let [_, m] = self.net.as_ref().map_or([1, 1], Input::net);
        if let Some(e) = self.points.edits.last().filter(|e| !e.also.is_empty()) {
            let taken = |k: &usize| e.takes([(*k as u32) / m, (*k as u32) % m]);
            out.points = (0..points.len()).filter(taken).map(|k| points[k]).collect();
        }
        out
    }
}

/// The distances in colours: red out, blue in, green where it stayed.
fn picture(d: &Moved) -> Overlay {
    let most = d.out.0.max(d.inward.0);
    if d.shape.is_empty() || most <= 0.0 {
        return Overlay::default();
    }
    let colour = |e: f64| crate::commands::surface_analysis::ramp(0.5 + 0.5 * e / most);
    let shaded: Vec<Shaded> = (d.shape.iter()).map(|(p, e)| (*p, e.map(colour))).collect();
    let level = |k: i32| most * f64::from(k) / f64::from(BANDS);
    let mark = |(v, at): (f64, DVec3), sign: f64| {
        (v > 0.0).then(|| (at, number_text(sign * v, READING_DECIMALS)))
    };
    Overlay {
        shaded: Arc::new(shaded),
        labels: (mark(d.out, 1.0).into_iter())
            .chain(mark(d.inward, -1.0))
            .collect(),
        legend: Some(Legend {
            title: "Moved (mm)".into(),
            bands: (-BANDS..BANDS)
                .map(|k| colour(0.5 * (level(k) + level(k + 1))))
                .collect(),
            labels: (-BANDS..=BANDS).map(|k| number_text(level(k), 3)).collect(),
        }),
        ..Overlay::default()
    }
}
