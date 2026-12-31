// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kept clash checks, exploded views and sections of a product in its
//! specification tree, a row for each (docs/design/taking-apart.md, "In the
//! tree").

use crate::i18n::{tr, Lang};
use crate::kinematics_rows::row;
use crate::product::Product;
use crate::workspace::assembly::{ProductRow, RowKind};

pub(crate) fn tree_rows(lang: Lang, p: &Product) -> Vec<ProductRow> {
    let line = |(id, look, name): (u64, crate::kept_looks::Look, &str)| {
        let command = look.command();
        let kind = RowKind::Kinematic {
            id,
            icon: command,
            edit: command,
        };
        let name = if name.is_empty() {
            tr(lang, command)
        } else {
            name
        };
        row(1, kind, name.to_owned(), None)
    };
    p.looks().into_iter().map(line).collect()
}
