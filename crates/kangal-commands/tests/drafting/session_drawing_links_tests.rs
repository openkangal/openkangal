// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edit > Links of a drawing (docs/design/file-management.md): its views
//! point to another part, or keep what they show without any document.

use crate::command::FieldValue;
use crate::common::products::{bracket, shaft};
use crate::workspace::{DocumentId, Workspace};

/// The Bracket, the Shaft and a drawing of the Bracket (active).
fn drawing_of_two() -> (Workspace, DocumentId, DocumentId) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let first = ws.active_document().unwrap();
    bracket(&mut ws);
    assert!(ws.run("new"));
    let second = ws.active_document().unwrap();
    shaft(&mut ws);
    ws.activate_document(first);
    assert!(ws.run("new_drawing"));
    ws.ok();
    assert!(ws.run("drw_front_view"));
    ws.ok();
    assert_eq!(ws.error, None);
    (ws, first, second)
}

fn id_of(ws: &Workspace, doc: DocumentId) -> String {
    ws.document(doc).unwrap().cx.doc.meta.id.clone()
}

/// The document each view shows and how many lines it is drawn with.
fn views(ws: &Workspace) -> Vec<(Option<String>, usize)> {
    let d = ws.cx.doc.drawing().unwrap();
    d.views()
        .map(|v| (v.source.clone(), v.cache.edges.len()))
        .collect()
}

#[test]
fn replace_points_the_views_of_a_drawing_to_another_part() {
    let (mut ws, first, second) = drawing_of_two();
    assert!(views(&ws)
        .iter()
        .all(|v| v.0 == Some(id_of(&ws, first)) && v.1 > 0));
    assert!(ws.run("links"));
    let place = ws.documents().iter().position(|d| d.id == second);
    let rows = ws.list_rows("f_desk_with").len();
    let with = FieldValue::List {
        rows,
        selected: place,
    };
    ws.set_field("f_desk_with", with);
    ws.set_field("f_desk_different", FieldValue::Bool(true));
    ws.press("f_desk_replace");
    ws.take_file_request();
    assert_eq!(ws.error, None);
    let shown = id_of(&ws, second);
    assert!(views(&ws).iter().all(|v| v.0.as_ref() == Some(&shown)));
    let links = &ws.cx.doc.drawing().unwrap().documents;
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].id, shown);
    assert!(ws.cx.doc.drawing().unwrap().check().is_ok());
    assert!(ws.run("undo"));
    assert!(views(&ws).iter().all(|v| v.0 == Some(id_of(&ws, first))));
}

#[test]
fn isolate_leaves_the_views_as_they_are_drawn() {
    let (mut ws, first, _) = drawing_of_two();
    let drawn = views(&ws);
    assert!(ws.run("links"));
    ws.press("f_desk_isolate");
    ws.take_file_request();
    assert_eq!(ws.error, None);
    let now = views(&ws);
    assert!(now.iter().all(|v| v.0.is_none()));
    assert!(now.iter().zip(&drawn).all(|(a, b)| a.1 == b.1));
    assert!(ws.cx.doc.drawing().unwrap().documents.is_empty());
    // An update leaves them alone, and so does closing the part.
    ws.run("update");
    ws.close_document(first, true).expect("the document closes");
    ws.sync_products();
    assert!(views(&ws).iter().zip(&drawn).all(|(a, b)| a.1 == b.1));
}
