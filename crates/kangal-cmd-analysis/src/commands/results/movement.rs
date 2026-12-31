// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the picture of Results moves: by hand or by itself, how fast, and
//! where it is. A mode swings to both sides, a loaded part goes there and
//! back.

use crate::command::{Field, FieldValue, Unit};
use crate::units::Quantity as Q;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const PHASE: &str = "f_ana_phase";
const SWING: &str = "f_ana_swing";
const PLAY: &str = "f_ana_play";
const PAUSE: &str = "f_ana_pause";
/// The shortest and the longest swing, s.
const SWINGS: [f64; 2] = [0.2, 60.0];

pub(super) struct Movement {
    /// It swings to both sides, as a mode does.
    pub(super) both_sides: bool,
    /// Every step has its whole displacement: it goes from one to the next.
    pub(super) by_steps: bool,
    /// Where in a whole swing, radians; `None`: at the largest displacement.
    phase: Option<f64>,
    playing: bool,
    /// How long a whole swing takes, s.
    swing: f64,
}

impl Default for Movement {
    fn default() -> Self {
        Movement {
            both_sides: false,
            by_steps: false,
            phase: None,
            playing: false,
            swing: 2.0,
        }
    }
}

fn phase(value: f64) -> FieldValue {
    FieldValue::Slider {
        value,
        min: 0.0,
        max: TAU,
        unit: Unit::Angle,
    }
}

impl Movement {
    /// The part of the whole displacement.
    pub(super) fn part(&self) -> f64 {
        match self.phase.filter(|_| !self.by_steps) {
            None => 1.0,
            Some(p) if self.both_sides => p.sin(),
            Some(p) => (1.0 - p.cos()) / 2.0,
        }
    }

    /// Where the displacement is largest.
    fn still(&self) -> f64 {
        if self.both_sides {
            FRAC_PI_2
        } else {
            PI
        }
    }

    /// Which of the `count` moments of a study over time it is at, while it
    /// plays: one swing goes through all. By steps also where it was put.
    pub(super) fn step(&self, count: usize) -> Option<usize> {
        let part = self.phase.filter(|_| self.playing || self.by_steps)? / TAU;
        let last = count.checked_sub(1)?;
        Some(((part * count as f64) as usize).min(last))
    }

    pub(super) fn push_buttons(&self, out: &mut Vec<Field>) {
        for (key, enabled) in [(PLAY, !self.playing), (PAUSE, self.playing)] {
            let value = FieldValue::Button { enabled };
            out.push(Field { key, value });
        }
    }

    pub(super) fn push_rows(&self, out: &mut Vec<Field>) {
        let value = phase(self.phase.unwrap_or(self.still()));
        out.push(Field { key: PHASE, value });
        out.push(Field {
            key: SWING,
            value: FieldValue::Number(self.swing),
        });
    }

    pub(super) fn quantity(&self, key: &str) -> Option<Q> {
        (key == SWING).then_some(Q::Time)
    }

    /// False when `key` is no row of these.
    pub(super) fn set(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            (PHASE, FieldValue::Slider { value, .. }) if value.is_finite() => {
                self.phase = Some(value.clamp(0.0, TAU));
            }
            (SWING, FieldValue::Number(v)) if v.is_finite() => {
                self.swing = v.clamp(SWINGS[0], SWINGS[1]);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn press(&mut self, key: &str) {
        match key {
            PLAY => {
                self.playing = true;
                self.phase = self.phase.or(Some(self.still()));
            }
            PAUSE => self.playing = false,
            _ => {}
        }
    }

    /// Where it is `seconds` later.
    pub(super) fn play(&self, seconds: f64) -> Option<(&'static str, FieldValue)> {
        let now = self.phase.filter(|_| self.playing)?;
        Some((PHASE, phase((now + TAU * seconds / self.swing) % TAU)))
    }
}
