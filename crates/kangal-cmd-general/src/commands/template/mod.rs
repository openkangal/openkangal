// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs of templates (docs/design/feature-templates.md): Save as
//! Template names the elements and values of the selected features, Insert
//! Template makes them again on other elements.

pub mod block;
mod held;
pub mod insert;
mod pictures;
mod points;
pub mod renew;
pub mod save;

use crate::command::{Cx, Field, FieldValue, Request, SelFilter};
use crate::template::TemplateSource;

fn dialog(pick: SelFilter) -> Request {
    Request {
        pick: Some(pick),
        point: false,
        dialog: true,
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// Keeps `source` for the other open parts, over an older one of its name
/// from the same document.
fn remember(cx: &mut Cx, source: TemplateSource) {
    let kept = &mut cx.memory.templates;
    kept.retain(|t| *t != source);
    kept.push(source);
}
