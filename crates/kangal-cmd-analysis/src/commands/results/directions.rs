// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that say which directions the components of a result are along:
//! the axes of the part or of one of its axis systems, or radial, tangential
//! and axial about one of them.

use super::super::analysis_cases::text_row;
use crate::analysis::SystemAxes;
use crate::analysis_reference::ReferenceGeometry;
use crate::command::{Field, FieldValue, ListRow};
use crate::i18n::{tr, Lang};

const ALONG: &str = "f_ana_directions";
pub(super) const SYSTEM: &str = "f_ana_axis_system";
const ALONG_AS: &[&str] = &[
    "ana_dir_straight",
    "ana_dir_round_x",
    "ana_dir_round_y",
    "ana_dir_round_z",
];

pub(super) fn push_rows(axes: Option<SystemAxes>, of: &ReferenceGeometry, out: &mut Vec<Field>) {
    let axes = axes.unwrap_or_default();
    out.push(Field {
        key: ALONG,
        value: FieldValue::Choice {
            options: ALONG_AS,
            selected: axes.about.map_or(0, |axis| 1 + usize::from(axis)),
        },
    });
    if of.systems.is_empty() {
        return;
    }
    let own = |id| of.systems.iter().position(|s| s.id == id);
    out.push(Field {
        key: SYSTEM,
        value: FieldValue::List {
            rows: of.systems.len() + 1,
            selected: match axes.system {
                Some(id) => own(id).map(|i| i + 1),
                None => Some(0),
            },
        },
    });
}

/// The part's own axes and the axis systems.
pub(super) fn rows(of: &ReferenceGeometry, lang: Lang) -> Vec<ListRow> {
    let names = of.systems.iter().map(|s| s.name.clone());
    let all = std::iter::once(tr(lang, "ana_axes_part").to_owned()).chain(names);
    all.map(text_row).collect()
}

/// Takes what the user set; false when `key` is no row of these.
pub(super) fn set(axes: &mut Option<SystemAxes>, key: &str, value: FieldValue) -> bool {
    let (ALONG, FieldValue::Choice { selected, .. }) = (key, value) else {
        return false;
    };
    let mut next = axes.unwrap_or_default();
    next.about = selected.checked_sub(1).map(|axis| axis.min(2) as u8);
    *axes = Some(next).filter(SystemAxes::is_own);
    true
}

/// Row `row` of the axis systems was chosen.
pub(super) fn choose(axes: &mut Option<SystemAxes>, of: &ReferenceGeometry, row: usize) {
    let mut next = axes.unwrap_or_default();
    let own = row.checked_sub(1).and_then(|i| of.systems.get(i));
    next.system = own.map(|s| s.id);
    *axes = Some(next).filter(SystemAxes::is_own);
}
