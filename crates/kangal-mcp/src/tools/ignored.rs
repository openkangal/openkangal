// SPDX-License-Identifier: AGPL-3.0-or-later
//! A click the running command does not take is no error, as in the window,
//! where one sees that nothing happened. A script does not, so it is told.

use super::*;

/// Does `click`; notes when the running command waits for something else than
/// `what` and nothing came of it.
pub(super) fn click(
    s: &mut Workspace,
    what: &str,
    click: impl FnOnce(&mut Workspace),
) -> Vec<String> {
    let Some(command) = s.active_id() else {
        click(s);
        return Vec::new();
    };
    s.catch_up();
    let before = seen(s);
    click(s);
    s.catch_up();
    if s.active_id() != Some(command) || seen(s) != before {
        return Vec::new();
    }
    let takes = (s.request().pick).map_or("no selection now", state::filter_name);
    vec![format!(
        "nothing came of it: '{command}' does not take '{what}' here. It takes: {takes}"
    )]
}

/// What a click can change.
fn seen(
    s: &Workspace,
) -> (
    Value,
    String,
    Vec<kangal_core::command::SelItem>,
    [bool; 2],
    usize,
) {
    (
        state::dialog_json(s),
        s.prompt().to_owned(),
        s.cx.selection.clone(),
        [s.error.is_some(), s.notice_text().is_some()],
        s.cx.doc.undo_depth(),
    )
}
