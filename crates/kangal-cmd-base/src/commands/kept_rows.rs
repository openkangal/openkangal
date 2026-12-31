// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dialog rows a command keeps from one run to the next (docs/design/
//! product-drawing-options.md): the values of the rows named, as shown when
//! the command last did its work, set again when it opens. What says which
//! object is meant (a letter, a number, a picked element) is not named.

use crate::command::{Command, Cx, FieldValue};
use crate::i18n::Lang;

/// Keeps the rows `keys` of `command`, as they stand now.
pub fn remember(cx: &mut Cx, command: &dyn Command, keys: &[&'static str]) {
    let fields = command.fields();
    let mut kept = Vec::new();
    for key in keys {
        let Some(f) = fields.iter().find(|f| f.key == *key) else {
            continue;
        };
        let text = match f.value {
            FieldValue::Edit => command.text(key, Lang::En),
            _ => String::new(),
        };
        kept.push((*key, f.value.clone(), text));
    }
    let old = cx.memory.rows.entry(command.id()).or_default();
    // A row not shown this time keeps what it had.
    old.retain(|(k, ..)| !kept.iter().any(|(n, ..)| n == k));
    old.extend(kept);
}

/// Sets the rows kept of `command`, in the order of `keys`.
pub fn recall(cx: &mut Cx, command: &mut dyn Command, keys: &[&'static str]) {
    let Some(kept) = cx.memory.rows.get(command.id()).cloned() else {
        return;
    };
    for key in keys {
        let Some((_, value, text)) = kept.iter().find(|(k, ..)| k == key) else {
            continue;
        };
        match value {
            // A text that no longer fits is left as the command had it.
            FieldValue::Edit => drop(command.set_text(cx, key, text)),
            v => command.set_field(key, v.clone()),
        }
    }
}
