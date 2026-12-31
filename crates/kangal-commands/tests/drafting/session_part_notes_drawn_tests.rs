// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes of a part on its drawing (docs/design/part-notes.md, "In a
//! drawing"), and the check of frames drawn by hand.

use super::drawn_parts::*;
use crate::command::FieldValue;
use crate::drawing_check::Finding;
use crate::drawing_dim::{Attach, NoteKind};
use crate::part_notes::frame_check::Wrong;
use crate::part_notes::NoteKind as Said;
use crate::parts::click_face;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec3;

const LEFT: DVec3 = DVec3::new(0.0, 25.0, 10.0);
const RIGHT: DVec3 = DVec3::new(80.0, 25.0, 10.0);
const TOP: DVec3 = DVec3::new(40.0, 25.0, 20.0);

/// A block 80 x 50 x 20: its width, a datum on its left and a texture on top.
fn noted_block(s: &mut Session) {
    block(s, 80.0, 50.0, 20.0);
    let kinds: [(usize, &[DVec3]); 3] = [(0, &[LEFT, RIGHT]), (2, &[LEFT]), (3, &[TOP])];
    for (selected, faces) in kinds {
        s.click_empty();
        assert!(s.run("part_note"));
        let options: &[&str] = &[];
        s.set_field("f_note_kind", FieldValue::Choice { options, selected });
        for p in faces {
            click_face(s, *p, false);
        }
        s.ok();
        assert_eq!(s.error, None);
    }
}

fn labels(ws: &Workspace, id: u64) -> Vec<String> {
    view(ws, id).gdt.iter().map(|n| n.label()).collect()
}

#[test]
fn a_drawing_takes_the_notes_of_its_part() {
    let mut ws = drawing_of(noted_block);
    let id = front(&mut ws, 0, "1:1");
    assert!(ws.run("drw_part_notes"), "{:?}", ws.error);
    // Seen from above the top is no edge.
    assert_eq!(ws.list_rows("f_drw_part_notes").len(), 2);
    ok(&mut ws);
    assert_eq!(labels(&ws, id), ["80", "Datum A"]);
    let taken = view(&ws, id).gdt;
    assert!(taken
        .iter()
        .all(|n| matches!(n.attach, Attach::Part { .. })));
    round_trip(&ws);
    // The part says something else: the drawing follows.
    let dwg = ws.active_document().unwrap();
    let part = ws.documents()[0].id;
    ws.activate_document(part);
    ws.cx.doc.checkpoint();
    ws.cx.doc.state.notes.notes[0].kind = Said::Size {
        upper: Some(0.0),
        lower: Some(-0.2),
        class: String::new(),
    };
    ws.cx.doc.state.notes.notes.remove(1);
    ws.refresh();
    ws.activate_document(dwg);
    // As the window does between two events.
    ws.sync_products();
    assert!(ws.run("update"));
    assert_eq!(labels(&ws, id)[0], "80 0 / -0.2");
    let lost: Vec<bool> = view(&ws, id).gdt.iter().map(|n| n.lost).collect();
    assert_eq!(lost, [false, true]);
}

#[test]
fn a_frame_drawn_by_hand_is_checked() {
    let mut ws = drawing_of(|s| block(s, 80.0, 50.0, 20.0));
    let id = front(&mut ws, 0, "1:1");
    assert!(ws.run("drw_gdt"));
    // A new frame names datum A, which no note gives yet.
    assert!(ws.field_text("f_drw_gdt_wrong").contains('A'));
    click(&mut ws, id, DVec3::new(40.0, 0.0, 20.0));
    click(&mut ws, id, DVec3::new(50.0, -20.0, 20.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let found = |ws: &Workspace| {
        let all = crate::drawing_check::check(ws.cx.doc.drawing().unwrap(), &ws.cx.drawing);
        let frame = |f| match f {
            Finding::Frame { wrong, .. } => Some(wrong),
            _ => None,
        };
        all.into_iter().filter_map(frame).collect::<Vec<_>>()
    };
    assert_eq!(found(&ws), [[Wrong::UnknownLetter("A".into())]]);
    // The datum is drawn: nothing is left to say.
    ws.click_empty();
    assert!(ws.run("drw_datum_feature"));
    click(&mut ws, id, DVec3::new(0.0, 25.0, 20.0));
    click(&mut ws, id, DVec3::new(-15.0, 25.0, 20.0));
    let last = view(&ws, id).gdt.last().unwrap().kind.clone();
    assert_eq!(last, NoteKind::Datum { letter: "A".into() });
    assert!(found(&ws).is_empty());
}
