// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the patterns' refinements (docs/design/part-options.md §4):
//! unequal spacing, and under More the rotation of a rectangular
//! pattern, the spacings that grow and its staggered rows.

use super::pattern_copies::stretch_rows;
use crate::command::{Field, FieldValue};
use crate::doc::pattern_steps::{set_step, step_at};
use crate::doc::{AngularMode, CircPattern, PatternDirection, RectPattern, SpacingMode, Stagger};

const GAPS: [&str; 2] = ["f_pat_gap1", "f_pat_gap2"];
const STEPS: [&str; 2] = ["f_pat_step1", "f_pat_step2"];
const CIRC_GAP: &str = "f_cp_gap";
const CIRC_STEP: &str = "f_cp_step";
const FOLLOW: [&str; 2] = ["f_pat_follow1", "f_pat_follow2"];
const ROTATION: &str = "f_pat_rotation";
const STAGGER: &str = "f_pat_stagger";
const STAGGER_STEP: &str = "f_pat_stagger_step";

/// The Staggered rows list.
pub const STAGGERS: &[&str] = &["stagger_none", "stagger_half", "stagger_step"];

/// Which spacing each unequal direction shows: 1 is from the first instance
/// to the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gaps {
    rect: [u32; 2],
    circ: u32,
}

impl Default for Gaps {
    fn default() -> Self {
        Gaps {
            rect: [1, 1],
            circ: 1,
        }
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The spacing shown, of those between `instances` instances.
fn shown(gap: u32, instances: u32) -> u32 {
    gap.clamp(1, instances.saturating_sub(1).max(1))
}

fn gap_row(key: &'static str, gap: u32, instances: u32) -> Field {
    row(
        key,
        FieldValue::Integer {
            value: i64::from(shown(gap, instances)),
            min: 1,
            max: i64::from(instances.saturating_sub(1).max(1)),
        },
    )
}

impl Gaps {
    /// The rows of an unequal direction (`n`: 0 or 1): which spacing, and
    /// its length.
    pub fn direction_rows(&self, n: usize, d: &PatternDirection) -> Vec<Field> {
        if d.mode != SpacingMode::Unequal || d.instances < 2 {
            return Vec::new();
        }
        let k = shown(self.rect[n], d.instances) as usize - 1;
        vec![
            gap_row(GAPS[n], self.rect[n], d.instances),
            row(
                STEPS[n],
                FieldValue::Length(step_at(&d.steps, k, d.spacing)),
            ),
        ]
    }

    /// The same of a circular pattern.
    pub fn circ_rows(&self, p: &CircPattern) -> Vec<Field> {
        if p.mode != AngularMode::Unequal || p.instances < 2 {
            return Vec::new();
        }
        let k = shown(self.circ, p.instances) as usize - 1;
        vec![
            gap_row(CIRC_GAP, self.circ, p.instances),
            row(CIRC_STEP, FieldValue::Angle(step_at(&p.steps, k, p.angle))),
        ]
    }

    /// Takes a row's new value; `false` when `key` is another row.
    pub fn set(
        &mut self,
        rect: &mut RectPattern,
        circ: &mut CircPattern,
        key: &str,
        value: &FieldValue,
    ) -> bool {
        let gap = |v: i64| u32::try_from(v).unwrap_or(1).max(1);
        for (n, d) in [&mut rect.first, &mut rect.second].into_iter().enumerate() {
            match value {
                FieldValue::Integer { value, .. } if key == GAPS[n] => {
                    self.rect[n] = gap(*value);
                    return true;
                }
                FieldValue::Length(v) if key == STEPS[n] => {
                    let k = shown(self.rect[n], d.instances) as usize - 1;
                    set_step(&mut d.steps, k, d.spacing, *v);
                    return true;
                }
                _ => {}
            }
        }
        match (key, value) {
            (CIRC_GAP, FieldValue::Integer { value, .. }) => self.circ = gap(*value),
            (CIRC_STEP, FieldValue::Angle(v)) => {
                let k = shown(self.circ, circ.instances) as usize - 1;
                set_step(&mut circ.steps, k, circ.angle, *v);
            }
            _ => return false,
        }
        true
    }
}

/// Whether the copies of a direction along a curve turn with it.
pub fn follow_row(n: usize, d: &PatternDirection) -> Field {
    row(FOLLOW[n], FieldValue::Bool(d.follow))
}

/// The rows of a rectangular pattern under More.
pub fn more_rows(p: &RectPattern) -> Vec<Field> {
    // Here and not beside the spacings: with them More itself fell out of
    // sight in a window 800 high.
    let mut rows = stretch_rows(0, &p.first);
    rows.extend(stretch_rows(1, &p.second));
    rows.extend([
        row(ROTATION, FieldValue::Angle(p.rotation)),
        row(
            STAGGER,
            FieldValue::Choice {
                options: STAGGERS,
                selected: match p.stagger {
                    None => 0,
                    Some(Stagger::Half) => 1,
                    Some(Stagger::Step(_)) => 2,
                },
            },
        ),
    ]);
    if let Some(Stagger::Step(v)) = p.stagger {
        rows.push(row(STAGGER_STEP, FieldValue::Length(v)));
    }
    rows
}

/// Is a row under More in use?
pub fn refined(p: &RectPattern) -> bool {
    let grows = p.first.stretch.is_some() || p.second.stretch.is_some();
    p.rotation != 0.0 || p.stagger.is_some() || grows
}

/// Takes a row's new value; `false` when `key` is another row.
pub fn set_more(p: &mut RectPattern, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (_, FieldValue::Bool(on)) if key == FOLLOW[0] => p.first.follow = *on,
        (_, FieldValue::Bool(on)) if key == FOLLOW[1] => p.second.follow = *on,
        (ROTATION, FieldValue::Angle(v)) => p.rotation = *v,
        (STAGGER, FieldValue::Choice { selected, .. }) => {
            p.stagger = match (*selected, p.stagger) {
                (1, _) => Some(Stagger::Half),
                (2, Some(Stagger::Step(v))) => Some(Stagger::Step(v)),
                // Half the spacing, to be changed from there.
                (2, _) => {
                    let spacing = p.first.layout().map_or(p.first.spacing, |(_, s)| s);
                    Some(Stagger::Step(spacing / 2.0))
                }
                _ => None,
            }
        }
        (STAGGER_STEP, FieldValue::Length(v)) => p.stagger = Some(Stagger::Step(*v)),
        _ => return false,
    }
    true
}
