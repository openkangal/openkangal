// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the sketch still leaves free in Sketch Solving Status: each motion
//! can be watched, and held by the size that changes most along it
//! (docs/design/sketch-clashes.md, "Free motions").

use crate::command::{Cx, Field, FieldValue, ListRow, Pick, SelItem, Unit};
use crate::constrain::{self, Motion, Way};
use crate::doc::FeatureId;
use crate::sketch::{ConstraintKind, Ref, Sketch, SketchEntity};
use kangal_solve::Status;
use std::f64::consts::{PI, TAU};

pub(super) const LIST: &str = "f_motions";
/// The place in the swing, as an angle of a full round.
pub(super) const PLACE: &str = "f_motion_place";
pub(super) const PLAY: &str = "f_motion_play";
pub(super) const PAUSE: &str = "f_motion_pause";
pub(super) const HOLD: &str = "f_motion_hold";

/// The most motions listed; the count of the freedoms tells the rest.
const MOST: usize = 40;
/// The swing as a share of the size of the drawing.
const SWING: f64 = 0.05;

#[derive(Default)]
pub(super) struct Free {
    start: Option<Sketch>,
    motions: Vec<Motion>,
    chosen: Option<usize>,
    /// How far it swings (mm).
    reach: f64,
    place: f64,
    playing: bool,
    moved: Option<Sketch>,
}

impl Free {
    /// The motions of a sketch that is solved.
    pub fn of(sketch: &Sketch, status: Status) -> Free {
        if status == Status::Inconsistent || sketch.elements.is_empty() {
            return Free::default();
        }
        let mut motions = constrain::free_motions(sketch);
        motions.truncate(MOST);
        let ids: Vec<_> = sketch.elements.iter().map(|e| e.id).collect();
        let (min, max) = crate::sketch_analysis::bounds(sketch, &ids, &[]);
        Free {
            start: Some(sketch.clone()),
            motions,
            reach: SWING * min.distance(max),
            ..Free::default()
        }
    }

    fn motion(&self) -> Option<&Motion> {
        self.motions.get(self.chosen?)
    }

    fn slider(&self, value: f64) -> FieldValue {
        FieldValue::Slider {
            value,
            min: 0.0,
            max: TAU,
            unit: Unit::Angle,
        }
    }

    pub fn fields(&self) -> Vec<Field> {
        if self.motions.is_empty() {
            return Vec::new();
        }
        let field = |key, value| Field { key, value };
        let button = |key, enabled| field(key, FieldValue::Button { enabled });
        let mut out = vec![field(
            LIST,
            FieldValue::List {
                rows: self.motions.len(),
                selected: self.chosen,
            },
        )];
        if let Some(motion) = self.motion() {
            out.push(button(if self.playing { PAUSE } else { PLAY }, true));
            out.push(field(PLACE, self.slider(self.place)));
            out.push(button(HOLD, motion.size.is_some()));
        }
        out
    }

    pub fn rows(&self) -> Vec<ListRow> {
        self.motions
            .iter()
            .map(|m| ListRow {
                key: name(m),
                items: named_by(m),
                text: None,
            })
            .collect()
    }

    pub fn choose(&mut self, cx: &mut Cx, sketch: FeatureId, row: Option<usize>) {
        self.chosen = row.filter(|r| *r < self.motions.len());
        self.playing = false;
        self.place = 0.0;
        self.moved = None;
        cx.selection.clear();
        for id in self.motion().iter().flat_map(|m| &m.elements) {
            cx.selection.push(SelItem::Element { sketch, id: *id });
        }
    }

    pub fn play(&mut self, on: bool) {
        self.playing = on && self.chosen.is_some();
    }

    /// Puts the drawing at `place` of the swing, solved from where it stands.
    pub fn put(&mut self, place: f64) {
        let Some((start, motion)) = self.start.as_ref().zip(self.motion()) else {
            return;
        };
        // Where it cannot go it waits at the last place it could.
        if let Some(moved) = constrain::pushed(start, motion, self.reach * place.sin()) {
            self.moved = Some(moved);
        }
        self.place = place.rem_euclid(TAU);
    }

    /// The next place after `seconds`: a swing takes two of them.
    pub fn next(&self, seconds: f64) -> Option<(&'static str, FieldValue)> {
        let next = (self.place + PI * seconds).rem_euclid(TAU);
        self.playing.then(|| (PLACE, self.slider(next)))
    }

    pub fn rubber(&self) -> Vec<SketchEntity> {
        self.moved.as_ref().map_or_else(Vec::new, |s| {
            s.elements.iter().map(|e| e.curve.clone()).collect()
        })
    }

    /// Adds the size that holds the chosen motion, as one undo step.
    pub fn hold(&self, cx: &mut Cx, sketch: FeatureId) -> Result<(), &'static str> {
        let size = self.motion().and_then(|m| m.size.clone());
        let size = size.ok_or("err_motion_choose")?;
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch) {
            s.constrain(size);
        }
        cx.selection.clear();
        Ok(())
    }
}

/// What the motion is, in the list.
fn name(motion: &Motion) -> &'static str {
    match (motion.way, &motion.size) {
        (Way::AlongH, _) => "motion_along_h",
        (Way::AlongV, _) => "motion_along_v",
        (Way::Shift, _) => "motion_shift",
        (Way::Turn, _) => "motion_turn",
        (Way::Shape, Some(ConstraintKind::Length { .. })) => "motion_length",
        (Way::Shape, Some(ConstraintKind::Radius { .. })) => "motion_radius",
        (Way::Shape, Some(ConstraintKind::Angle { .. })) => "motion_angle",
        (Way::Shape, _) => "motion_shape",
    }
}

/// The elements the row names: the one whose size changes, else all that move.
fn named_by(motion: &Motion) -> Vec<Pick> {
    let of_size = motion.size.iter().flat_map(ConstraintKind::refs);
    let sized = of_size.filter_map(|r| r.element()).map(Ref::curve);
    let refs: Vec<Ref> = match motion.way {
        Way::Shape if motion.size.is_some() => sized.collect(),
        _ => motion.elements.iter().map(|id| Ref::curve(*id)).collect(),
    };
    refs.into_iter().map(Pick::Sketch).collect()
}
