// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places of a draft whose angle varies, as rows of the Draft
//! Definition dialog (docs/design/draft_angle.md §1.6): a box of vertices
//! and points on edges, and a row for the angle at each.

use crate::command::{Field, FieldValue};
use crate::doc::{AngleAt, DraftAngle, DRAFT_POINT_ROWS};
use crate::naming::SubName;
use glam::DVec3;

/// How near a point on an edge a click takes that point out (mm).
const POINT_PICK: f64 = 0.5;

/// A row for the angle at every place.
pub fn rows(data: &DraftAngle) -> impl Iterator<Item = Field> + '_ {
    let places = data.points.iter().zip(DRAFT_POINT_ROWS);
    places.map(|(p, &key)| Field {
        key,
        value: FieldValue::Angle(p.angle),
    })
}

/// Takes the value of a place's row; whether `key` is one.
pub fn set(data: &mut DraftAngle, key: &str, value: &FieldValue) -> bool {
    let row = DRAFT_POINT_ROWS.iter().position(|r| *r == key);
    let (Some(i), FieldValue::Angle(v)) = (row, value) else {
        return false;
    };
    if let Some(p) = data.points.get_mut(i) {
        p.angle = *v;
    }
    true
}

/// Puts the picked vertex or point on an edge (`spot`: where, and whether
/// the edge is closed) into the box with the draft's angle, or takes it out.
pub fn toggle(
    data: &mut DraftAngle,
    name: &SubName,
    spot: Option<(DVec3, bool)>,
) -> Result<(), &'static str> {
    let (vertex, at) = match (name, spot) {
        (SubName::Vertex(v), _) => (v.clone(), None),
        (SubName::Edge(e), Some((p, false))) => (e.clone(), Some(p)),
        _ => return Err("err_draft_angle_point"),
    };
    let same = |q: &AngleAt| {
        q.vertex == vertex
            && match (q.at, at) {
                (None, None) => true,
                (Some(a), Some(b)) => a.distance(b) <= POINT_PICK,
                _ => false,
            }
    };
    if let Some(i) = data.points.iter().position(same) {
        data.points.remove(i);
        return Ok(());
    }
    if data.points.len() >= DRAFT_POINT_ROWS.len() {
        return Err("err_draft_angle_points_full");
    }
    let angle = data.angle;
    data.points.push(AngleAt { vertex, angle, at });
    Ok(())
}
