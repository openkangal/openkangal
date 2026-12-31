// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialogs of [`super::SurfaceCommand`] share: a form
//! is the feature's values as boxes and rows (docs/design/gsd-depth.md §5).

use crate::command::{Field, FieldValue, Overlay};
use crate::doc::{FeatureKind, Reference};

/// A selection box: its row key and whether it takes several elements.
pub(super) type BoxDef = (&'static str, bool);

/// What a box takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Want {
    Curve,
    Surface,
    Point,
    /// A point or a curve.
    PointOrCurve,
    /// A point or a plane: where a path ends.
    Limit,
    Direction,
    Law,
    /// An edge of a surface, or a face of it for all its edges.
    SkinEdge,
    /// A corner of a surface's edges.
    SkinVertex,
}

impl Want {
    /// Why a box refuses another element.
    pub(super) fn refusal(self) -> &'static str {
        match self {
            Want::Curve => "err_gsd_box_curve",
            Want::Surface => "err_gsd_box_surface",
            Want::Point => "err_gsd_box_point",
            Want::PointOrCurve => "err_gsd_box_point_curve",
            Want::Limit => "err_gsd_box_limit",
            Want::Direction => "err_ref_not_direction",
            Want::Law => "err_gsd_box_law",
            Want::SkinEdge => "err_gsd_box_skin_edge",
            Want::SkinVertex => "err_gsd_box_skin_vertex",
        }
    }
}

/// The values of one dialog.
pub(super) trait Form {
    /// The boxes shown for the values as they are.
    fn boxes(&self) -> Vec<BoxDef>;
    fn want(&self, key: &str) -> Want;
    /// May box `key` stay empty?
    fn optional(&self, key: &str) -> bool;
    /// What to do while box `key` is active.
    fn prompt(&self, key: &str) -> &'static str;
    /// What box `key` holds.
    fn holds(&self, key: &str) -> Vec<Reference>;
    /// Box `key` emptied.
    fn clear(&mut self, key: &str);
    /// Why box `key` does not take `r`, though it is of the right sort.
    fn refuses(&self, _key: &str, _r: &Reference) -> Option<&'static str> {
        None
    }
    /// `r` into box `key`: a single box takes it, a list box takes it or,
    /// when it is there already, takes it out.
    fn put(&mut self, key: &str, r: Reference);
    /// The rows above the boxes, and those under them.
    fn head(&self) -> Vec<Field> {
        Vec::new()
    }
    fn rows(&self) -> Vec<Field>;
    /// A row changed; `true` when the first box is to be active again.
    fn set(&mut self, key: &str, value: FieldValue) -> bool;
    fn data(&self) -> FeatureKind;
    /// What is drawn over the view with the preview.
    fn overlay(&self) -> Overlay {
        Overlay::default()
    }
}

/// `r` into the list: taken in, or out when it is there already.
pub(super) fn toggle(list: &mut Vec<Reference>, r: Reference) {
    match list.iter().position(|x| *x == r) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(r),
    }
}

/// `r` into a single box: taken, or the box emptied when it held it.
pub(super) fn toggle_one(slot: &mut Option<Reference>, r: Reference) {
    *slot = (slot.as_ref() != Some(&r)).then_some(r);
}

pub(super) fn one(r: &Option<Reference>) -> Vec<Reference> {
    r.iter().cloned().collect()
}

pub(super) fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

pub(super) fn choice(
    key: &'static str,
    options: &'static [&'static str],
    selected: usize,
) -> Field {
    row(key, FieldValue::Choice { options, selected })
}

/// The place of `x` in a dialog list.
pub(super) fn place<T: PartialEq>(all: &[T], x: &T) -> usize {
    all.iter().position(|y| y == x).unwrap_or(0)
}

/// A row that says which one of `n` the rows after it are of (from 0).
pub(super) fn which(key: &'static str, at: usize, n: usize) -> Field {
    row(
        key,
        FieldValue::Integer {
            value: at as i64 + 1,
            min: 1,
            max: n.max(1) as i64,
        },
    )
}

/// The place typed into a [`which`] row.
pub(super) fn chosen(value: i64, n: usize) -> usize {
    (value.max(1) as usize - 1).min(n.saturating_sub(1))
}
