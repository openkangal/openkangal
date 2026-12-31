// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a fillet's options, shared by the fillet dialogs: what the
//! size measures and the shape of the section, with the values the choices
//! need; a value that does not apply has no row. And the boxes of the Edge
//! Fillet for the edges it keeps and the elements it stops at (docs/design/
//! fillet-options.md §7).

use super::dress_up_command::{BoxPick, PickBox};
use super::fillet_corners;
use crate::command::{Field, FieldValue, SelFilter};
use crate::doc::{EdgeFillet, FilletLimit, FilletOptions, FilletSection, FilletSize, Reference};
use crate::naming::SubName;

/// The Section list, in the order of [`FilletSection::ALL`].
pub const SECTIONS: &[&str] = &[
    "w_section_circular",
    "w_section_conic",
    "w_section_curvature",
];
/// The Size list, in the order of [`FilletSize::ALL`].
pub const SIZES: &[&str] = &["w_size_radius", "w_size_width", "w_size_kept_edges"];

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    let value = FieldValue::Choice { options, selected };
    Field { key, value }
}

/// The length of the fillet, when it has one: its radius, or the width
/// between its edges.
pub fn length_row(f: &EdgeFillet) -> Option<Field> {
    let (key, value) = match f.options.size {
        FilletSize::Radius => ("f_fillet_radius", f.radius),
        FilletSize::Width => ("f_fillet_width", f.options.width),
        FilletSize::KeptEdges => return None,
    };
    let value = FieldValue::Length(value);
    Some(Field { key, value })
}

/// Size: what the length measures.
pub fn size_row(size: FilletSize) -> Field {
    let at = FilletSize::ALL.iter().position(|x| *x == size);
    choice("f_fillet_size", SIZES, at.unwrap_or(0))
}

/// The radius of the hollow edges, where the size is a radius; 0: the same.
pub fn hollow_row(o: &FilletOptions) -> Option<Field> {
    (o.size == FilletSize::Radius).then_some(Field {
        key: "f_fillet_hollow",
        value: FieldValue::Length(o.hollow),
    })
}

/// Whether fillets that overlap may meet in an edge, where that applies.
pub fn ridge_row(o: &FilletOptions) -> Option<Field> {
    o.may_overlap().then_some(Field {
        key: "f_fillet_ridge",
        value: FieldValue::Bool(o.ridge),
    })
}

/// Is a value under More in use?
pub fn refined(o: &FilletOptions) -> bool {
    o.size != FilletSize::Radius
        || o.section != FilletSection::Circular
        || !o.keep.is_empty()
        || !o.limits.is_empty()
        || o.hollow > 0.0
        || o.ridge
        || fillet_corners::refined(o)
}

/// Section, and the value its shape takes.
pub fn section_rows(section: FilletSection, conic: f64, tension: f64) -> Vec<Field> {
    let at = FilletSection::ALL.iter().position(|x| *x == section);
    let mut rows = vec![choice("f_fillet_section", SECTIONS, at.unwrap_or(0))];
    let value = match section {
        FilletSection::Circular => None,
        FilletSection::Conic => Some(("f_fillet_conic", conic)),
        FilletSection::Curvature => Some(("f_fillet_tension", tension)),
    };
    rows.extend(value.map(|(key, v)| Field {
        key,
        value: FieldValue::Number(v),
    }));
    rows
}

/// A row of [`size_row`] or [`section_rows`] changed; `false`: it is none
/// of them.
pub fn set(o: &mut FilletOptions, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        ("f_fillet_size", FieldValue::Choice { selected, .. }) => {
            o.size = FilletSize::ALL.get(*selected).copied().unwrap_or_default();
        }
        ("f_fillet_width", FieldValue::Length(v)) => o.width = *v,
        ("f_fillet_hollow", FieldValue::Length(v)) => o.hollow = *v,
        ("f_fillet_ridge", FieldValue::Bool(v)) => o.ridge = *v,
        (_, FieldValue::Bool(_)) => return set_limit(&mut o.limits, key, value),
        _ => {
            let shape = (&mut o.section, &mut o.conic, &mut o.tension);
            return set_section(shape, key, value);
        }
    }
    true
}

/// A row of [`limit_rows`] changed; `false`: it is none of them.
pub fn set_limit(limits: &mut [FilletLimit], key: &str, value: &FieldValue) -> bool {
    let limit = LIMIT_ROWS.iter().position(|k| *k == key);
    match (limit.and_then(|i| limits.get_mut(i)), value) {
        (Some(l), FieldValue::Bool(other)) => {
            l.other_side = *other;
            true
        }
        _ => false,
    }
}

/// A row of [`section_rows`] changed: the section, the conic parameter and
/// the tension it is of; `false`: it is none of them.
pub fn set_section(
    (section, conic, tension): (&mut FilletSection, &mut f64, &mut f64),
    key: &str,
    value: &FieldValue,
) -> bool {
    match (key, value) {
        ("f_fillet_section", FieldValue::Choice { selected, .. }) => {
            *section = FilletSection::ALL
                .get(*selected)
                .copied()
                .unwrap_or_default();
        }
        ("f_fillet_conic", FieldValue::Number(v)) => *conic = *v,
        ("f_fillet_tension", FieldValue::Number(v)) => *tension = *v,
        _ => return false,
    }
    true
}

/// The Edge Fillet's own boxes.
pub const BOXES: &[PickBox] = &[KEEP, LIMITS, fillet_corners::OWN, fillet_corners::SETBACKS];

/// The box of edges to keep.
pub const KEEP: PickBox = PickBox {
    more: true,
    key: "f_fillet_keep",
    filter: SelFilter::Edge,
};

/// The box of limiting elements, of a fillet or a chamfer.
pub const LIMITS: PickBox = PickBox {
    more: true,
    key: "f_fillet_limits",
    filter: SelFilter::Geometry,
};

/// The keys of the limits' Other side rows, in order: the dialog shows one
/// per limit, so the box holds at most this many.
pub const LIMIT_ROWS: &[&str] = &[
    "f_fillet_limit_1",
    "f_fillet_limit_2",
    "f_fillet_limit_3",
    "f_fillet_limit_4",
    "f_fillet_limit_5",
    "f_fillet_limit_6",
    "f_fillet_limit_7",
    "f_fillet_limit_8",
];

/// How near a point on an edge a click takes that point out (mm).
const NEAR: f64 = 0.5;

/// Other side, for every limit.
pub fn limit_rows(limits: &[FilletLimit]) -> Vec<Field> {
    let rows = limits.iter().zip(LIMIT_ROWS);
    rows.map(|(l, key)| Field {
        key,
        value: FieldValue::Bool(l.other_side),
    })
    .collect()
}

pub fn box_len(o: &FilletOptions, i: usize) -> usize {
    match i {
        0 => o.keep.len(),
        1 => o.limits.len(),
        2 => o.own.len(),
        _ => o.corners.own.len(),
    }
}

pub fn clear_box(o: &mut FilletOptions, i: usize) {
    match i {
        0 => o.keep.clear(),
        1 => o.limits.clear(),
        2 => o.own.clear(),
        _ => o.corners.own.clear(),
    }
}

/// A pick into box `i`: added, or taken out when it is there.
pub fn toggle(f: &mut EdgeFillet, i: usize, pick: &BoxPick) -> Result<(), &'static str> {
    let size = match f.options.size {
        FilletSize::Radius | FilletSize::KeptEdges => f.radius,
        FilletSize::Width => f.options.width,
    };
    let o = &mut f.options;
    match i {
        0 => toggle_kept(o, pick),
        1 => toggle_limit(&mut o.limits, pick),
        2 => fillet_corners::toggle_own(o, size, pick),
        _ => fillet_corners::toggle_setback(o, size, pick),
    }
}

fn toggle_kept(o: &mut FilletOptions, pick: &BoxPick) -> Result<(), &'static str> {
    let Some(SubName::Edge(edge)) = pick.name else {
        return Err("err_fillet_keep_edge");
    };
    match o.keep.iter().position(|e| e == edge) {
        Some(k) => {
            o.keep.remove(k);
        }
        None => o.keep.push(edge.clone()),
    }
    Ok(())
}

/// A pick into a box of limiting elements: added, or taken out when it is
/// there.
pub fn toggle_limit(limits: &mut Vec<FilletLimit>, pick: &BoxPick) -> Result<(), &'static str> {
    // A click on an edge is a point on it.
    let at = match pick.name {
        Some(SubName::Edge(_)) => pick.on_edge.map(|(p, _)| p),
        _ => None,
    };
    let element = match pick.name {
        Some(name) => Reference::Sub(name.clone()),
        None => crate::transformation::reference_of(pick.item).ok_or("err_fillet_limit_kind")?,
    };
    let same = |l: &FilletLimit| {
        l.element == element
            && match (l.at, at) {
                (None, None) => true,
                (Some(a), Some(b)) => a.distance(b) <= NEAR,
                _ => false,
            }
    };
    if let Some(k) = limits.iter().position(same) {
        limits.remove(k);
        return Ok(());
    }
    if limits.len() >= LIMIT_ROWS.len() {
        return Err("err_fillet_limits_full");
    }
    limits.push(FilletLimit {
        element,
        at,
        other_side: false,
    });
    Ok(())
}
