// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies in the tests: a new analysis has none, and a new study is
//! connected to nothing (docs/design/study-map.md, "Open inputs"). These do
//! by one call what a user does on the map or in the dialog.

use crate::analysis::{ItemId, StudyKind};
use crate::command::FieldValue;
use crate::study_map::MapEdit;
use crate::workspace::Workspace;

/// A study of `kind` on all there is to compute on. Its id.
pub(crate) fn study_on_all(ws: &mut Workspace, kind: StudyKind) -> ItemId {
    let (after, at) = (None, None);
    let made = ws.map_edit(&MapEdit::Add { kind, after, at });
    let to = made.expect("a study can be added").expect("its id");
    let connect = MapEdit::Connect {
        bases: ws.cx.doc.analysis().unwrap().bases(),
        card: None,
        to,
    };
    ws.map_edit(&connect).expect("all of it is connected");
    to
}

/// OK of New Analysis, then a static case on all there is.
pub(crate) fn begin_with_static_case(ws: &mut Workspace) {
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    study_on_all(ws, StudyKind::Static);
}

fn choose_row(ws: &mut Workspace, key: &'static str, row: usize) {
    let rows = ws.list_rows(key).len();
    let selected = Some(row);
    ws.set_field(key, FieldValue::List { rows, selected });
}

/// Runs the command `id` of a kind of study and fills its dialog as far as
/// it is plain: what the current study is computed on, and a result it needs
/// when only one study has it. The dialog stays open.
pub(crate) fn begin_study(ws: &mut Workspace, id: &str) -> bool {
    let a = ws.cx.doc.analysis().unwrap();
    let study = ws.current_study().and_then(|id| a.study(id));
    let like = study.map(|s| s.name.clone());
    if !ws.run(id) {
        return false;
    }
    let base = "f_ana_base";
    if ws.dialog().unwrap().iter().any(|f| f.key == base) {
        let rows = ws.list_rows(base);
        let named = |name: &String| rows.iter().position(|r| r.text.as_ref() == Some(name));
        // The second row is the part itself.
        let row = like.as_ref().and_then(named).unwrap_or(1);
        choose_row(ws, base, row);
    }
    let kind = StudyKind::all_new().find(|k| k.command() == id);
    let feeds = kind.map_or(&[][..], |k| k.about().feeds).iter();
    for feed in feeds.filter(|f| f.needed.is_some() && !f.adds_up) {
        // The first row is none.
        if ws.list_rows(feed.row).len() == 2 {
            choose_row(ws, feed.row, 1);
        }
    }
    true
}
