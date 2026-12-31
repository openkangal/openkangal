// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Swept Surface Definition dialog's boxes and rows, per profile type and
//! subtype (docs/design/gsd-depth.md §3).

use super::form::{choice, chosen, one, place, row, toggle_one, which, BoxDef, Form, Want};
use super::readings;
use crate::command::{Field, FieldValue, Overlay};
use crate::doc::{FeatureKind, Reference};
use crate::gsd_surface::{GsdSweep, HoldBy, SweepLaw, SweepPlace, SweepTold, SweepType};
use crate::params::ParamKind;

const PROFILE: &str = "f_gsd_sweep_profile";
const GUIDE: &str = "f_gsd_sweep_guide";
const GUIDE2: &str = "f_gsd_sweep_guide2";
const GUIDE3: &str = "f_gsd_sweep_guide3";
const GUIDE4: &str = "f_gsd_sweep_guide4";
const GUIDE5: &str = "f_gsd_sweep_guide5";
const CENTER: &str = "f_gsd_sweep_center";
const MIDDLE: &str = "f_gsd_sweep_middle";
const REFERENCE: &str = "f_gsd_sweep_reference";
const SPINE: &str = "f_gsd_sweep_spine";
const DIRECTION: &str = "f_gsd_sweep_direction";
const SUPPORT: &str = "f_gsd_sweep_support";
const TANGENCY1: &str = "f_gsd_sweep_tangency1";
const TANGENCY2: &str = "f_gsd_sweep_tangency2";
const ANGLE_BY: &str = "f_gsd_sweep_angle_by";
const SCALE_BY: &str = "f_gsd_sweep_scale_by";
const RADIUS_BY: &str = "f_gsd_sweep_radius_by";
const LENGTH1_BY: &str = "f_gsd_sweep_length1_by";
const LENGTH2_BY: &str = "f_gsd_sweep_length2_by";
const DRAFT_BY: &str = "f_gsd_sweep_draft_by";
const PARAMETER_BY: &str = "f_gsd_sweep_parameter_by";
const ANCHOR: &str = "f_gsd_sweep_anchor";
const ANCHOR2: &str = "f_gsd_sweep_anchor2";
const PLACES: &str = "f_gsd_sweep_places";
const LIMIT1: &str = "f_gsd_sweep_limit1";
const LIMIT2: &str = "f_gsd_sweep_limit2";

/// The boxes of the sweep, those that may stay empty last.
fn boxes(x: &GsdSweep) -> Vec<&'static str> {
    let mut out = own_boxes(x).to_vec();
    if x.kind == SweepType::LineDraft && x.wall {
        // The wall stands against the guide itself.
        out.retain(|k| *k != SPINE);
    }
    if x.kind == SweepType::Explicit && x.carry.moved {
        out.push(ANCHOR);
        if x.carry.hold == HoldBy::TwoGuides {
            out.push(ANCHOR2);
        }
    }
    let by_law = [&x.angle_by, &x.draft_by, &x.radius_by];
    if x.placed_kind().is_some() && by_law.iter().all(|r| r.is_none()) {
        out.push(PLACES);
    }
    out
}

/// The boxes of every type by itself.
fn own_boxes(x: &GsdSweep) -> &'static [&'static str] {
    use SweepType as T;
    match x.kind {
        T::Explicit => match x.carry.hold {
            HoldBy::Guide => &[PROFILE, GUIDE, SPINE, ANGLE_BY, SCALE_BY],
            HoldBy::Surface => &[PROFILE, GUIDE, SUPPORT, SPINE, ANGLE_BY, SCALE_BY],
            HoldBy::TwoGuides => &[PROFILE, GUIDE, GUIDE2, SPINE, SCALE_BY],
            HoldBy::Direction => &[PROFILE, GUIDE, DIRECTION, SPINE, ANGLE_BY, SCALE_BY],
        },
        T::Line => &[GUIDE, GUIDE2, SPINE, LENGTH1_BY, LENGTH2_BY],
        T::LineMiddle => &[GUIDE, MIDDLE, SPINE],
        T::LineSurface => &[GUIDE, SUPPORT, SPINE, ANGLE_BY, LENGTH1_BY, LENGTH2_BY],
        T::LineCurve => &[GUIDE, REFERENCE, SPINE, ANGLE_BY, LENGTH1_BY, LENGTH2_BY],
        T::LineTangent => &[GUIDE, SUPPORT, SPINE],
        T::LineDraft => &[GUIDE, DIRECTION, SPINE, DRAFT_BY, LENGTH1_BY, LENGTH2_BY],
        T::CircleThreeGuides => &[GUIDE, GUIDE2, GUIDE3],
        T::CircleCenterRadius => &[CENTER, SPINE, RADIUS_BY],
        T::CircleGuidesRadius => &[GUIDE, GUIDE2, SPINE, RADIUS_BY],
        T::CircleAngles => &[CENTER, REFERENCE, SPINE],
        T::CircleTangent => &[GUIDE, SUPPORT, GUIDE2, SPINE],
        T::CircleToSurface => &[GUIDE, SUPPORT, SPINE, RADIUS_BY],
        T::ConicTwoGuides => &[GUIDE, TANGENCY1, GUIDE2, TANGENCY2, SPINE, PARAMETER_BY],
        T::ConicThreeGuides => &[GUIDE, TANGENCY1, GUIDE2, GUIDE3, TANGENCY2, SPINE],
        T::ConicFourGuides => &[GUIDE, TANGENCY1, GUIDE2, GUIDE3, GUIDE4, SPINE],
        T::ConicFiveGuides => &[GUIDE, GUIDE2, GUIDE3, GUIDE4, GUIDE5, SPINE],
    }
}

/// Whether the sweep runs along a path that can be cut: an arc through three
/// guides runs by their length ratio.
fn has_path(kind: SweepType) -> bool {
    kind != SweepType::CircleThreeGuides
}

/// How many sheets the type chooses from (1: nothing to choose).
fn solutions(kind: SweepType) -> i64 {
    use SweepType as T;
    match kind {
        T::LineSurface | T::LineCurve | T::LineTangent | T::CircleTangent => 2,
        T::CircleGuidesRadius | T::CircleToSurface => 4,
        _ => 1,
    }
}

/// The dialog's values.
#[derive(Clone, Debug, Default)]
pub(super) struct SweepForm {
    pub data: GsdSweep,
    /// The place whose value is shown.
    place: usize,
    /// What making the sweep shown told.
    pub reading: Option<SweepTold>,
}

impl SweepForm {
    fn slot(&mut self, key: &str) -> Option<&mut Option<Reference>> {
        let x = &mut self.data;
        Some(match key {
            PROFILE => &mut x.profile,
            GUIDE | CENTER => &mut x.guide,
            GUIDE2 | MIDDLE | REFERENCE => &mut x.guide2,
            GUIDE3 => &mut x.guide3,
            GUIDE4 => &mut x.guide4,
            GUIDE5 => &mut x.guide5,
            SPINE => &mut x.spine,
            DIRECTION => &mut x.direction,
            SUPPORT | TANGENCY1 => &mut x.support,
            TANGENCY2 => &mut x.support2,
            ANGLE_BY => &mut x.angle_by,
            SCALE_BY => &mut x.carry.scale_by,
            RADIUS_BY => &mut x.radius_by,
            LENGTH1_BY => &mut x.length1_by,
            LENGTH2_BY => &mut x.length2_by,
            DRAFT_BY => &mut x.draft_by,
            PARAMETER_BY => &mut x.parameter_by,
            ANCHOR => &mut x.carry.anchor,
            ANCHOR2 => &mut x.carry.anchor2,
            LIMIT1 => &mut x.limit1,
            LIMIT2 => &mut x.limit2,
            _ => return None,
        })
    }

    fn become_type(&mut self, kind: SweepType) -> bool {
        if kind == self.data.kind {
            return false;
        }
        let x = &mut self.data;
        x.kind = kind;
        x.solution = 0;
        // Rulings of a length need one (it starts at 20 mm).
        let by_length = matches!(
            kind,
            SweepType::LineDraft | SweepType::LineSurface | SweepType::LineCurve
        );
        if by_length && x.length1 == 0.0 && x.length2 == 0.0 {
            x.length1 = 20.0;
        }
        // An arc between two angles needs them apart.
        if kind == SweepType::CircleAngles && x.angle == x.angle_end {
            x.angle_end = x.angle + std::f64::consts::FRAC_PI_2;
        }
        true
    }
}

impl Form for SweepForm {
    fn boxes(&self) -> Vec<BoxDef> {
        let limits: &[&str] = match has_path(self.data.kind) {
            true => &[LIMIT1, LIMIT2],
            false => &[],
        };
        let mut keys = boxes(&self.data);
        keys.extend(limits);
        keys.into_iter().map(|k| (k, k == PLACES)).collect()
    }

    fn want(&self, key: &str) -> Want {
        match key {
            SUPPORT | TANGENCY1 | TANGENCY2 => Want::Surface,
            DIRECTION => Want::Direction,
            LIMIT1 | LIMIT2 => Want::Limit,
            ANCHOR | ANCHOR2 | PLACES => Want::Point,
            ANGLE_BY | SCALE_BY | RADIUS_BY | LENGTH1_BY | LENGTH2_BY | DRAFT_BY | PARAMETER_BY => {
                Want::Law
            }
            _ => Want::Curve,
        }
    }

    fn optional(&self, key: &str) -> bool {
        key == SPINE || matches!(self.want(key), Want::Law | Want::Limit | Want::Point)
    }

    fn prompt(&self, key: &str) -> &'static str {
        match key {
            PROFILE => "prompt_gsd_sweep_profile",
            CENTER => "prompt_gsd_sweep_center",
            MIDDLE => "prompt_gsd_sweep_middle",
            REFERENCE => "prompt_gsd_sweep_reference",
            SPINE => "prompt_gsd_sweep_spine",
            LIMIT1 | LIMIT2 => "prompt_gsd_sweep_limit",
            DIRECTION => "prompt_gsd_sweep_direction",
            SUPPORT => "prompt_gsd_sweep_support",
            TANGENCY1 | TANGENCY2 => "prompt_gsd_sweep_tangency",
            ANGLE_BY | SCALE_BY | RADIUS_BY | LENGTH1_BY | LENGTH2_BY | DRAFT_BY | PARAMETER_BY => {
                "prompt_gsd_sweep_law"
            }
            ANCHOR | ANCHOR2 => "prompt_gsd_sweep_anchor",
            PLACES => "prompt_gsd_sweep_places",
            _ => "prompt_gsd_sweep_guide",
        }
    }

    fn holds(&self, key: &str) -> Vec<Reference> {
        if key == PLACES {
            return self.data.places.iter().map(|p| p.at.clone()).collect();
        }
        self.clone().slot(key).map_or_else(Vec::new, |r| one(r))
    }

    fn clear(&mut self, key: &str) {
        if key == PLACES {
            self.data.places.clear();
            self.place = 0;
        }
        if let Some(r) = self.slot(key) {
            *r = None;
        }
    }

    fn put(&mut self, key: &str, r: Reference) {
        if key == PLACES {
            let x = &mut self.data;
            match x.places.iter().position(|p| p.at == r) {
                Some(k) => {
                    x.places.remove(k);
                }
                // It starts with the value the sweep has everywhere.
                None => x.places.push(SweepPlace {
                    at: r,
                    angle: if x.kind == SweepType::LineDraft {
                        x.draft
                    } else {
                        x.angle
                    },
                    radius: x.radius,
                }),
            }
            self.place = x.places.len().saturating_sub(1);
            return;
        }
        if let Some(slot) = self.slot(key) {
            toggle_one(slot, r);
        }
    }

    fn head(&self) -> Vec<Field> {
        let kind = self.data.kind;
        let mut rows = vec![choice(
            "f_gsd_sweep_type",
            SweepType::PROFILES,
            kind.profile(),
        )];
        if kind == SweepType::Explicit {
            rows.push(choice(
                "f_gsd_sweep_subtype",
                HoldBy::LABELS,
                place(&HoldBy::ALL, &self.data.carry.hold),
            ));
        } else if !kind.subtypes().is_empty() {
            rows.push(choice(
                "f_gsd_sweep_subtype",
                kind.subtypes(),
                kind.subtype(),
            ));
        }
        rows
    }

    fn rows(&self) -> Vec<Field> {
        use SweepType as T;
        let x = &self.data;
        let mut rows = Vec::new();
        let length = |key, v| row(key, FieldValue::Length(v));
        let angle = |key, v| row(key, FieldValue::Angle(v));
        if matches!(x.kind, T::Explicit | T::LineSurface | T::LineCurve)
            && boxes(x).contains(&ANGLE_BY)
            && x.angle_by.is_none()
            && x.places.is_empty()
        {
            rows.push(angle("f_gsd_sweep_angle", x.angle));
            rows.push(choice(
                "f_gsd_sweep_law",
                SweepLaw::LABELS,
                place(&SweepLaw::ALL, &x.law),
            ));
            if x.law != SweepLaw::Constant {
                rows.push(angle("f_gsd_sweep_angle_end", x.angle_end));
            }
        }
        if boxes(x).contains(&PLACES) {
            if let Some(p) = x.places.get(self.place) {
                rows.push(which("f_gsd_sweep_place", self.place, x.places.len()));
                rows.push(match x.placed_kind() {
                    Some(ParamKind::Angle) => angle("f_gsd_sweep_place_angle", p.angle),
                    _ => length("f_gsd_sweep_place_radius", p.radius),
                });
            }
        }
        if x.kind == T::Explicit {
            let c = &x.carry;
            rows.push(row("f_gsd_sweep_moved", FieldValue::Bool(c.moved)));
            if c.hold == HoldBy::TwoGuides {
                rows.push(row(
                    "f_gsd_sweep_width_only",
                    FieldValue::Bool(c.width_only),
                ));
            }
            if c.scale_by.is_none() {
                rows.push(row("f_gsd_sweep_scale", FieldValue::Number(c.scale)));
                rows.push(choice(
                    "f_gsd_sweep_scale_law",
                    SweepLaw::LABELS,
                    place(&SweepLaw::ALL, &c.scale_law),
                ));
                if c.scale_law != SweepLaw::Constant {
                    rows.push(row(
                        "f_gsd_sweep_scale_end",
                        FieldValue::Number(c.scale_end),
                    ));
                }
            }
        }
        match x.kind {
            T::CircleAngles => {
                rows.push(angle("f_gsd_sweep_angle1", x.angle));
                rows.push(angle("f_gsd_sweep_angle2", x.angle_end));
            }
            T::ConicTwoGuides | T::ConicThreeGuides => {
                rows.push(angle("f_gsd_sweep_angle1", x.angle));
                rows.push(angle("f_gsd_sweep_angle2", x.angle_end));
            }
            T::ConicFourGuides => rows.push(angle("f_gsd_sweep_angle1", x.angle)),
            T::LineDraft => {
                if x.draft_by.is_none() && x.places.is_empty() {
                    rows.push(angle("f_gsd_draft_angle", x.draft));
                    rows.push(choice(
                        "f_gsd_sweep_draft_law",
                        SweepLaw::LABELS,
                        place(&SweepLaw::ALL, &x.draft_law),
                    ));
                    if x.draft_law != SweepLaw::Constant {
                        rows.push(angle("f_gsd_draft_angle_end", x.draft_end));
                    }
                }
                rows.push(row("f_gsd_sweep_wall", FieldValue::Bool(x.wall)));
            }
            _ => {}
        }
        if x.kind == T::ConicTwoGuides && x.parameter_by.is_none() {
            rows.push(row(
                "f_gsd_sweep_parameter",
                FieldValue::Number(x.parameter),
            ));
        }
        if boxes(x).contains(&LENGTH1_BY) {
            if x.length1_by.is_none() {
                rows.push(length("f_gsd_length1", x.length1));
            }
            if x.length2_by.is_none() {
                rows.push(length("f_gsd_length2", x.length2));
            }
        }
        if boxes(x).contains(&RADIUS_BY) && x.radius_by.is_none() && x.places.is_empty() {
            rows.push(length("f_gsd_radius", x.radius));
        }
        if solutions(x.kind) > 1 {
            rows.push(row(
                "f_gsd_sweep_solution",
                FieldValue::Integer {
                    value: i64::from(x.solution) + 1,
                    min: 1,
                    max: solutions(x.kind),
                },
            ));
        }
        rows.push(length("f_gsd_path_smooth", x.smooth));
        rows.push(length("f_gsd_lighter", x.lighter));
        let told = self.reading.as_ref();
        if let Some(l) = told.and_then(|t| t.light) {
            rows.extend(readings::light(&l));
        }
        let folds = told.map_or(&[][..], |t| t.folds.as_slice());
        rows.extend(readings::folds(folds));
        if x.kind == T::Explicit {
            rows.push(row(
                "f_gsd_sweep_leave_folds",
                FieldValue::Bool(x.carry.leave_folds),
            ));
        }
        rows
    }

    /// The stretches of the path the profile folds along, in red.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        for f in self.reading.iter().flat_map(|t| &t.folds) {
            let lines = f.path.windows(2).map(|w| ([w[0], w[1]], readings::FOLD));
            out.coloured.extend(lines);
        }
        out
    }

    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        let most = solutions(self.data.kind);
        let x = &mut self.data;
        match (key, value) {
            ("f_gsd_sweep_type", FieldValue::Choice { selected, .. }) => {
                if selected == x.kind.profile() {
                    return false;
                }
                return self.become_type(SweepType::at(selected, 0));
            }
            ("f_gsd_sweep_subtype", FieldValue::Choice { selected, .. })
                if x.kind == SweepType::Explicit =>
            {
                if let Some(h) = HoldBy::ALL.get(selected).filter(|h| **h != x.carry.hold) {
                    x.carry.hold = *h;
                }
            }
            ("f_gsd_sweep_width_only", FieldValue::Bool(v)) => x.carry.width_only = v,
            ("f_gsd_sweep_scale", FieldValue::Number(v)) => x.carry.scale = v,
            ("f_gsd_sweep_scale_end", FieldValue::Number(v)) => x.carry.scale_end = v,
            ("f_gsd_sweep_scale_law", FieldValue::Choice { selected, .. }) => {
                if let Some(l) = SweepLaw::ALL.get(selected) {
                    x.carry.scale_law = *l;
                }
            }
            ("f_gsd_sweep_subtype", FieldValue::Choice { selected, .. }) => {
                let kind = SweepType::at(x.kind.profile(), selected);
                return self.become_type(kind);
            }
            ("f_gsd_radius", FieldValue::Length(v)) => x.radius = v,
            ("f_gsd_path_smooth", FieldValue::Length(v)) => x.smooth = v,
            ("f_gsd_sweep_angle" | "f_gsd_sweep_angle1", FieldValue::Angle(v)) => x.angle = v,
            ("f_gsd_sweep_angle_end" | "f_gsd_sweep_angle2", FieldValue::Angle(v)) => {
                x.angle_end = v;
            }
            ("f_gsd_sweep_law", FieldValue::Choice { selected, .. }) => {
                if let Some(l) = SweepLaw::ALL.get(selected) {
                    x.law = *l;
                }
            }
            ("f_gsd_length1", FieldValue::Length(v)) => x.length1 = v,
            ("f_gsd_length2", FieldValue::Length(v)) => x.length2 = v,
            ("f_gsd_draft_angle", FieldValue::Angle(v)) => x.draft = v,
            ("f_gsd_draft_angle_end", FieldValue::Angle(v)) => x.draft_end = v,
            ("f_gsd_sweep_draft_law", FieldValue::Choice { selected, .. }) => {
                if let Some(l) = SweepLaw::ALL.get(selected) {
                    x.draft_law = *l;
                }
            }
            ("f_gsd_sweep_wall", FieldValue::Bool(v)) => x.wall = v,
            ("f_gsd_sweep_moved", FieldValue::Bool(v)) => x.carry.moved = v,
            ("f_gsd_sweep_leave_folds", FieldValue::Bool(v)) => x.carry.leave_folds = v,
            ("f_gsd_lighter", FieldValue::Length(v)) => x.lighter = v,
            ("f_gsd_sweep_place", FieldValue::Integer { value, .. }) => {
                self.place = chosen(value, x.places.len());
            }
            ("f_gsd_sweep_place_angle", FieldValue::Angle(v)) => {
                if let Some(p) = x.places.get_mut(self.place) {
                    p.angle = v;
                }
            }
            ("f_gsd_sweep_place_radius", FieldValue::Length(v)) => {
                if let Some(p) = x.places.get_mut(self.place) {
                    p.radius = v;
                }
            }
            ("f_gsd_sweep_parameter", FieldValue::Number(v)) => x.parameter = v,
            ("f_gsd_sweep_solution", FieldValue::Integer { value, .. }) => {
                x.solution = (value.clamp(1, most) - 1) as u32;
            }
            _ => {}
        }
        false
    }

    /// Only what the type uses: a box or law of another type left behind
    /// would be an input nothing shows.
    fn data(&self) -> FeatureKind {
        let mut out = self.clone();
        let used = boxes(&out.data);
        if out.data.kind != SweepType::Explicit {
            out.data.carry = Default::default();
        }
        if out.data.kind != SweepType::LineDraft {
            out.data.wall = false;
            out.data.draft_law = SweepLaw::Constant;
        }
        if !has_path(out.data.kind) {
            out.clear(LIMIT1);
            out.clear(LIMIT2);
        }
        for keys in [
            &[PROFILE][..],
            &[GUIDE, CENTER],
            &[GUIDE2, MIDDLE, REFERENCE],
            &[GUIDE3],
            &[GUIDE4],
            &[GUIDE5],
            &[SPINE],
            &[DIRECTION],
            &[SUPPORT, TANGENCY1],
            &[TANGENCY2],
            &[ANGLE_BY],
            &[SCALE_BY],
            &[RADIUS_BY],
            &[LENGTH1_BY],
            &[LENGTH2_BY],
            &[DRAFT_BY],
            &[PARAMETER_BY],
            &[ANCHOR],
            &[ANCHOR2],
            &[PLACES],
        ] {
            if !keys.iter().any(|k| used.contains(k)) {
                out.clear(keys[0]);
            }
        }
        FeatureKind::Sweep(out.data)
    }
}
