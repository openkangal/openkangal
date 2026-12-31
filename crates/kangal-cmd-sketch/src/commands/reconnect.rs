// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reconnect in the Constraint Definition (docs/design/sketch-dimensions.md,
//! "Reconnect"): the elements a constraint stands on are boxes of its dialog;
//! a click on a box and then on another element puts the constraint there. A
//! dimension takes the value the geometry has, so nothing jumps.

use super::constraint::{applicable, picked_ref};
use crate::command::{Field, FieldValue, Pick, SelItem};
use crate::constrain::{measure, on_current_branch};
use crate::sketch::{ConstraintKind, Ref, Sketch};
use std::mem::discriminant;

const BOXES: [&str; 3] = ["f_element_1", "f_element_2", "f_element_3"];
const NOTE: &str = "f_reconnect_state";

/// The boxes of a constraint's elements.
#[derive(Default)]
pub(super) struct Supports {
    refs: Vec<Ref>,
    /// The box the next pick fills; none until one is clicked.
    active: Option<usize>,
    refused: bool,
}

/// The elements of `kind` in the order the tools take them (the point
/// between two others last).
fn supports(kind: &ConstraintKind) -> Vec<Ref> {
    match kind {
        ConstraintKind::Equidistant { point, a, b, .. } => vec![*a, *b, *point],
        // These hold a set of elements or a whole chain.
        ConstraintKind::Offset { .. }
        | ConstraintKind::Pattern { .. }
        | ConstraintKind::ChainLength { .. }
        | ConstraintKind::FixTogether { .. } => Vec::new(),
        kind => kind.refs(),
    }
}

/// `kind` on `refs` instead, on the branch and with the value the geometry
/// has now; `None` where this constraint does not go between them.
fn on(sketch: &Sketch, kind: &ConstraintKind, refs: &[Ref]) -> Option<ConstraintKind> {
    let same = |k: &ConstraintKind| {
        discriminant(k) == discriminant(kind)
            && match (k, kind) {
                (
                    ConstraintKind::DirectedDistance { dir: a, .. },
                    ConstraintKind::DirectedDistance { dir: b, .. },
                ) => a == b,
                _ => true,
            }
    };
    let (_, found) = applicable(sketch, refs)
        .into_iter()
        .find(|(_, k)| same(k))?;
    let mut found = on_current_branch(sketch, found);
    if let Some(v) = measure(sketch, &found) {
        // An angle reads positive: measured the other way round if need be.
        if let ConstraintKind::Angle { a, b, .. } = found {
            found = if v < 0.0 {
                ConstraintKind::Angle {
                    a: b,
                    b: a,
                    value: -v,
                }
            } else {
                ConstraintKind::Angle { a, b, value: v }
            };
        } else {
            found.set_value(v.abs());
            found = on_current_branch(sketch, found);
        }
    }
    Some(found)
}

impl Supports {
    pub fn of(kind: &ConstraintKind) -> Supports {
        let refs = supports(kind);
        Supports {
            refs: if refs.len() > BOXES.len() {
                Vec::new()
            } else {
                refs
            },
            ..Default::default()
        }
    }

    /// Has the constraint boxes at all?
    pub fn any(&self) -> bool {
        !self.refs.is_empty()
    }

    /// Does a box wait for a pick?
    pub fn waits(&self) -> bool {
        self.active.is_some()
    }

    pub fn rows(&self) -> Vec<Field> {
        let boxes = self.refs.iter().zip(BOXES).enumerate();
        let mut out: Vec<Field> = boxes
            .map(|(k, (r, key))| Field {
                key,
                value: FieldValue::Slot {
                    filled: Some(Pick::Sketch(*r)),
                    active: self.active == Some(k),
                },
            })
            .collect();
        if self.refused || self.active.is_some() {
            out.push(Field {
                key: NOTE,
                value: FieldValue::Info(if self.refused {
                    "err_reconnect"
                } else {
                    "reconnect_select"
                }),
            });
        }
        out
    }

    /// A box was clicked (or emptied, which here means: pick another).
    pub fn activate(&mut self, key: &str) -> bool {
        let Some(k) = BOXES.iter().position(|b| *b == key) else {
            return false;
        };
        if k < self.refs.len() {
            self.active = Some(k);
            self.refused = false;
        }
        true
    }

    /// The constraint after `item` was picked for the active box. The dialog
    /// goes on with it; what does not suit leaves everything as it was.
    pub fn pick(
        &mut self,
        sketch: &Sketch,
        kind: &ConstraintKind,
        item: &SelItem,
    ) -> Option<ConstraintKind> {
        let (k, r) = (self.active?, picked_ref(item)?);
        let mut refs = self.refs.clone();
        refs[k] = r;
        let twice = self.refs.iter().enumerate().any(|(n, o)| n != k && *o == r);
        let made = (!twice).then(|| on(sketch, kind, &refs)).flatten();
        self.refused = made.is_none();
        if let Some(kind) = &made {
            self.refs = supports(kind);
            self.active = None;
        }
        made
    }
}
