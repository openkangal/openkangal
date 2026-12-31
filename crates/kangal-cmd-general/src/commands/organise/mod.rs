// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs that put a document in order: Search, Selection Sets, Group
//! and Show by Kind (docs/design/selection.md). They follow the dialog rules
//! of the project: they open at once with what is selected in their boxes,
//! an empty box is no error while they are open, and OK is one undo step.

pub mod group;
pub mod kinds;
pub mod search;
pub mod sets;

use crate::command::{Cx, Field, FieldValue, Pick, Request, SelFilter, SelItem};

fn dialog(pick: Option<SelFilter>) -> Request {
    Request {
        pick,
        point: false,
        dialog: true,
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// What a box holding `items` shows.
pub(super) fn shown(cx: &Cx, items: &[SelItem]) -> Option<Pick> {
    match items {
        [] => None,
        [one] => crate::measure::pick_of(cx, one).or(Some(Pick::Several(1))),
        more => Some(Pick::Several(more.len())),
    }
}

/// A click in a box of many: the object joins, or leaves when it was in.
pub(super) fn toggle(items: &mut Vec<SelItem>, item: &SelItem) {
    match items.iter().position(|i| i == item) {
        Some(at) => {
            items.remove(at);
        }
        None => items.push(item.clone()),
    }
}
