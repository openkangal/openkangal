// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of messages (docs/design/messages.md): what reaches the person by its
//! usual way is in it once, however often a front end looks.

use crate::messages::{Kind, Message};
use crate::update_tests::{pocket_over_block, thin_the_block};
use crate::workspace::Workspace;

/// What a front end does after every event, several times.
fn followed(ws: &mut Workspace) -> Vec<Message> {
    for _ in 0..3 {
        ws.follow_messages();
    }
    ws.messages().iter().cloned().collect()
}

#[test]
fn a_file_that_is_refused_is_told_once() {
    let mut ws = Workspace::new();
    assert!(followed(&mut ws).is_empty());
    ws.opened("garbage", None);
    let told = ws.notice_text().unwrap();
    let list = followed(&mut ws);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(
        (list[0].kind, &list[0].text, list[0].count),
        (Kind::Error, &told, 1)
    );
    ws.dismiss_notice();
    assert_eq!(followed(&mut ws), list, "the list is the memory");
    // Once more is counted, and unread again.
    ws.messages_mut().mark_read();
    ws.opened("garbage", None);
    let list = followed(&mut ws);
    assert_eq!((list.len(), list[0].count, list[0].read), (1, 2, false));
}

#[test]
fn a_refused_ok_stands_in_its_dialog_and_counts_as_read() {
    let mut ws = Workspace::new();
    assert!(ws.run("export"));
    ws.ok();
    assert_eq!(ws.error, Some("err_nothing_to_export"));
    let list = followed(&mut ws);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!((list[0].kind, list[0].read), (Kind::Error, true));
    assert_eq!(list[0].source.command, Some("export"));
    ws.ok();
    assert_eq!(followed(&mut ws)[0].count, 2);
    ws.cancel();
    assert_eq!(followed(&mut ws).len(), 1);
}

#[test]
fn it_leads_back_to_its_document() {
    let mut ws = Workspace::new();
    let first = ws.active_document().unwrap();
    ws.opened("garbage", None);
    let number = followed(&mut ws)[0].number;
    let second = ws.new_document();
    assert!(ws.can_go_to_message(number) && ws.go_to_message(number));
    assert_eq!(ws.active_document(), Some(first));
    // A command that runs there would take the click.
    ws.run("export");
    assert!(!ws.can_go_to_message(number));
    ws.cancel();
    ws.activate_document(second);
    let _ = ws.close_document(first, true);
    assert!(!ws.go_to_message(number), "it is closed");
    assert_eq!(followed(&mut ws).len(), 1);
}

/// The tree, the status bar and Update Diagnosis show it; the list has it once, with
/// the reason and the feature. Mended and broken again it is counted.
#[test]
fn a_feature_that_fails_is_told_once() {
    let (mut s, pad, pocket) = pocket_over_block();
    let name = s.cx.doc.feature(pocket).unwrap().name.clone();
    s.diagnosis_close();
    let mut ws = Workspace::from(s);
    let before = followed(&mut ws).len();
    thin_the_block(&mut ws, pad);
    assert_eq!(ws.failed_features(), [pocket]);
    let list = followed(&mut ws);
    assert_eq!(list.len(), before + 1, "{list:?}");
    let told = &list[0];
    assert_eq!((told.kind, told.count, told.read), (Kind::Error, 1, false));
    assert_eq!(told.source.item, Some(pocket));
    assert!(told.text.starts_with(&format!("{name}: ")) && told.text.len() > name.len() + 4);
    assert!(ws.can_go_to_message(told.number));
    assert!(ws.run("undo"));
    assert!(ws.failed_features().is_empty());
    followed(&mut ws);
    assert!(ws.run("redo"));
    let list = followed(&mut ws);
    let again: Vec<u32> = list
        .iter()
        .filter(|m| m.source.item == Some(pocket) && m.kind == Kind::Error)
        .map(|m| m.count)
        .collect();
    assert_eq!(again, [2]);
}
