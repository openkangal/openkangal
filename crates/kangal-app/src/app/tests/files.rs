// SPDX-License-Identifier: AGPL-3.0-or-later
//! The File menu: save, open, export.

use super::*;

#[test]
fn file_menu_saves_opens_another_document_and_reopens() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    assert!(h.state().title.starts_with("Part1* - "));

    // New on a modified document asks nothing: another document.
    press(&mut h, "New");
    assert!(h.state().session.confirm.is_none());
    assert!(h.state().session.cx.build.shapes.is_empty());
    assert!(h.state().title.starts_with("Part2 - "));
    assert_eq!(h.state().session.documents().len(), 2);
    h.state_mut().session.activate_document(1);
    h.run_steps(3);

    menu(&mut h, "File", "Save As...");
    assert!(files.stored.borrow().is_some());
    assert_eq!(h.state().title, "Part1 - OpenKangal");

    // In the next run: a file whose document is open is only shown.
    let mut h = harness_with(files.clone());
    press(&mut h, "Open...");
    let s = &h.state().session;
    assert_eq!(s.cx.build.shapes.len(), 1);
    assert!((s.cx.build.shapes[0].mesh.volume() - 16000.0).abs() < 160.0);
    assert_eq!(h.state().title, "memory - OpenKangal");
    h.get_by_label("Pad.1");
}

#[test]
fn opening_a_broken_file_shows_a_notice() {
    let files = MemoryFiles::default();
    *files.stored.borrow_mut() = Some("garbage".into());
    let mut h = harness_with(files);
    press(&mut h, "Open...");
    h.run_steps(5);
    h.get_by_label("This is not a valid OpenKangal part file.");
    assert!(
        h.state().session.notice.is_some(),
        "agents read it meanwhile"
    );
    press(&mut h, "Dismiss");
    assert_eq!(h.state().session.notice, None);
    // The panel keeps it.
    press(&mut h, "Messages");
    h.get_by_label("This is not a valid OpenKangal part file.");
}

#[test]
fn export_from_the_file_menu_stores_a_mesh_file() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");

    menu(&mut h, "File", "Export...");
    h.get_by_label("Export");
    h.get_by_label("Triangles");
    h.get_by_label("Linear tolerance");
    // The chosen format is binary STL; switch to OBJ in the list.
    // The other list in sight is the quality of the mesh.
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| (n.accesskit_node().value()).is_some_and(|v| v.contains("STL")))
        .expect("the format list")
        .click();
    h.run_steps(3);
    press(&mut h, "OBJ");
    press(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
    let (name, bytes) = files.exported.borrow().clone().expect("a file was stored");
    assert_eq!(name, "PartBody.obj");
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("o PartBody\n"), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("f ")).count(), 12);
}
