// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of an Edge Fillet for single edges and for corners: edges with a
//! size of their own, what closes a corner, and its setbacks (docs/design/
//! fillet-setback.md §4).

use super::dress_up_command::{BoxPick, PickBox};
use crate::command::{Field, FieldValue, SelFilter};
use crate::doc::{CornerKind, EdgeSetback, FilletOptions, OwnSize, OWN_SIZE_ROWS, SETBACK_ROWS};
use crate::naming::{Meet, SubName};

/// The Corners list, in the order of [`CornerKind::ALL`].
pub const CORNERS: &[&str] = &[
    "w_corner_automatic",
    "w_corner_tangent",
    "w_corner_curvature",
];

/// The box of edges with a size of their own.
pub const OWN: PickBox = PickBox {
    more: true,
    key: "f_fillet_own",
    filter: SelFilter::Edge,
};

/// The box of edges with a setback of their own.
pub const SETBACKS: PickBox = PickBox {
    more: true,
    key: "f_fillet_setbacks",
    filter: SelFilter::Edge,
};

/// The rows after the boxes: a size per edge, the corners and their setbacks.
pub fn rows(o: &FilletOptions) -> Vec<Field> {
    let length = |key, v| Field {
        key,
        value: FieldValue::Length(v),
    };
    let at = CornerKind::ALL.iter().position(|k| *k == o.corners.kind);
    let own = o.own.iter().zip(OWN_SIZE_ROWS);
    let mut rows: Vec<Field> = own.map(|(x, key)| length(key, x.size)).collect();
    rows.push(Field {
        key: "f_fillet_corners",
        value: FieldValue::Choice {
            options: CORNERS,
            selected: at.unwrap_or(0),
        },
    });
    rows.push(length("f_fillet_setback", o.corners.setback));
    let own = o.corners.own.iter().zip(SETBACK_ROWS);
    rows.extend(own.map(|(x, key)| length(key, x.length)));
    rows
}

/// Is a value of these rows in use?
pub fn refined(o: &FilletOptions) -> bool {
    !o.own.is_empty() || !o.corners.is_default()
}

/// A row of [`rows`] changed; `false`: it is none of them.
pub fn set(o: &mut FilletOptions, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        ("f_fillet_corners", FieldValue::Choice { selected, .. }) => {
            o.corners.kind = CornerKind::ALL.get(*selected).copied().unwrap_or_default();
        }
        ("f_fillet_setback", FieldValue::Length(v)) => o.corners.setback = *v,
        (key, FieldValue::Length(v)) => {
            let row = |rows: &[&str]| rows.iter().position(|k| *k == key);
            let own = row(OWN_SIZE_ROWS).and_then(|i| o.own.get_mut(i));
            let setback = row(SETBACK_ROWS).and_then(|i| o.corners.own.get_mut(i));
            match (own, setback) {
                (Some(x), _) => x.size = *v,
                (_, Some(x)) => x.length = *v,
                _ => return false,
            }
        }
        _ => return false,
    }
    true
}

fn edge_of<'a>(pick: &BoxPick<'a>) -> Result<&'a Meet, &'static str> {
    match pick.name {
        Some(SubName::Edge(edge)) => Ok(edge),
        _ => Err("err_fillet_own_edge"),
    }
}

/// A pick into the box of own sizes: the edge takes `size`, or goes out when
/// it is there.
pub fn toggle_own(o: &mut FilletOptions, size: f64, pick: &BoxPick) -> Result<(), &'static str> {
    let edge = edge_of(pick)?;
    if let Some(i) = o.own.iter().position(|x| x.edge == *edge) {
        o.own.remove(i);
        return Ok(());
    }
    if o.own.len() >= OWN_SIZE_ROWS.len() {
        return Err("err_fillet_own_full");
    }
    o.own.push(OwnSize {
        edge: edge.clone(),
        size,
    });
    Ok(())
}

/// A pick into the box of setbacks: the nearer corner of the edge takes one,
/// or loses it when it is there.
pub fn toggle_setback(
    o: &mut FilletOptions,
    size: f64,
    pick: &BoxPick,
) -> Result<(), &'static str> {
    let edge = edge_of(pick)?;
    let Some((at, false)) = pick.on_edge else {
        return Err("err_fillet_setback_closed");
    };
    let own = &mut o.corners.own;
    // Within one radius of the place picked before.
    let same = |x: &EdgeSetback| x.edge == *edge && x.at.distance(at) <= size;
    if let Some(i) = own.iter().position(same) {
        own.remove(i);
        return Ok(());
    }
    if own.len() >= SETBACK_ROWS.len() {
        return Err("err_fillet_own_full");
    }
    // Room enough to begin with: twice the radius.
    let length = if o.corners.setback > 0.0 {
        o.corners.setback
    } else {
        2.0 * size
    };
    own.push(EdgeSetback {
        edge: edge.clone(),
        at,
        length,
    });
    Ok(())
}
