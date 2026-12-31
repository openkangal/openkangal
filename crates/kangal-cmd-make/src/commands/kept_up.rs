// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way up the user chose for the printer: the windows for printing take
//! it over from each other while the part is open.

use crate::command::{Cx, FieldValue};
use glam::DVec3;

const OF: &str = "make_way_up";
const AXES: [&str; 3] = ["x", "y", "z"];

pub(super) fn keep(cx: &mut Cx, up: DVec3) {
    let own = AXES.iter().zip(up.to_array());
    let own = own.map(|(key, v)| (*key, FieldValue::Number(v), String::new()));
    let rows = cx.memory.rows.entry(OF).or_default();
    rows.retain(|r| !AXES.contains(&r.0));
    rows.extend(own);
}

/// None: none was chosen yet.
pub(super) fn of(cx: &Cx) -> Option<DVec3> {
    let rows = cx.memory.rows.get(OF)?;
    let along = |key: &str| {
        rows.iter().find_map(|r| match &r.1 {
            FieldValue::Number(v) if r.0 == key => Some(*v),
            _ => None,
        })
    };
    let up = DVec3::new(along(AXES[0])?, along(AXES[1])?, along(AXES[2])?);
    up.try_normalize()
}
