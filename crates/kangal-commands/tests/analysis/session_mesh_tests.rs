// SPDX-License-Identifier: AGPL-3.0-or-later
//! The meshing tools as a user works with them
//! (docs/design/analysis-options.md, "Mesh"): Make Mesh, limits of one's
//! own, the fineness, a size in a region and thin layers, on the bracket of
//! session_static_case_tests.rs.

use super::static_case_tests::{
    accepted, bracket_and_analysis, click_faces, hole_walls, plate_top, set_up, solve, tree_row,
};
use crate::analysis::{Fineness, Join, Region};
use crate::command::FieldValue;
use crate::workspace::Workspace;

fn value(ws: &Workspace, key: &str) -> FieldValue {
    let fields = ws.dialog().expect("a dialog");
    let found = fields.iter().find(|f| f.key == key);
    found.unwrap_or_else(|| panic!("no row {key}")).value
}

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

fn choose(ws: &mut Workspace, key: &'static str, option: &str) {
    let FieldValue::Choice { options, .. } = value(ws, key) else {
        panic!("{key} is no choice");
    };
    let selected = options.iter().position(|o| *o == option);
    let selected = selected.unwrap_or_else(|| panic!("no {option} in {options:?}"));
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn length(ws: &Workspace, key: &str) -> f64 {
    match value(ws, key) {
        FieldValue::Length(v) => v,
        v => panic!("{key} is {v:?}"),
    }
}

/// The elements Make Mesh tells of, its window closed again.
fn make_mesh(ws: &mut Workspace) -> usize {
    assert!(ws.run("ana_make_mesh"));
    assert_eq!(ws.error, None);
    let text = ws.field_text("f_ana_elements");
    let elements = text.split(' ').next().unwrap().parse();
    ws.cancel();
    elements.unwrap_or_else(|_| panic!("{text}"))
}

fn computed(ws: &Workspace) -> usize {
    let a = ws.cx.doc.analysis().unwrap();
    a.studies[0].solution.as_ref().unwrap().elements
}

#[test]
fn make_mesh_draws_it_and_compute_takes_the_same_one() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    // It needs neither a restraint nor a load.
    let will_take = |ws: &mut Workspace| {
        assert!(ws.run("ana_mesh"));
        let told = ws.field_text("f_ana_mesh_told");
        ws.cancel();
        told
    };
    assert!(will_take(&mut ws).starts_with("Not known"));
    assert!(ws.run("ana_make_mesh"));
    assert_eq!(ws.error, None);
    assert!(ws.preview.is_some());
    assert!(ws.field_text("f_ana_mesh_time").ends_with('s'));
    ws.cancel();
    // The next one is told from it.
    let told = will_take(&mut ws);
    assert!(told.contains("meshed here before"), "{told}");
    set_up(&mut ws, 0.5);
    let made = make_mesh(&mut ws);
    let kept = ws.cx.analysis.mesh.as_ref().unwrap().1.clone();
    solve(&mut ws);
    assert_eq!(computed(&ws), made);
    let now = &ws.cx.analysis.mesh.as_ref().unwrap().1;
    assert!(std::sync::Arc::ptr_eq(&kept, now), "not made again");
}

/// Whoever looks while Make Mesh runs sees its stages by name, one after the
/// other, of a number that stays, and a bar that only rises.
#[test]
fn make_mesh_goes_through_its_named_stages() {
    use crate::progress::{install, PartKind, Progress};
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    let progress = std::sync::Arc::new(Progress::new());
    let over = AtomicBool::new(false);
    let seen = std::thread::scope(|scope| {
        let look = scope.spawn(|| {
            let mut seen = Vec::new();
            while !over.load(Ordering::SeqCst) {
                let s = progress.status();
                if let Some(part) = s.part {
                    seen.push((s.line, s.total, part, s.done()));
                }
                std::thread::yield_now();
            }
            seen
        });
        let _installed = install(progress.clone());
        assert!(ws.run("ana_make_mesh"));
        over.store(true, Ordering::SeqCst);
        look.join().unwrap()
    });
    assert_eq!(ws.error, None);
    let mut names: Vec<&str> = Vec::new();
    let mut far = 0;
    for (line, total, part, done) in seen {
        assert_eq!((line, total), ("progress_work", 1));
        let PartKind::Stage { name, tried: 0 } = part.kind else {
            panic!("{part:?}");
        };
        assert_eq!(part.of, 5);
        let done = done.expect("the whole is known");
        assert!(done >= far, "{done} after {far}");
        far = done;
        if names.last() != Some(&name) {
            names.push(name);
        }
    }
    // The shortest may pass between two looks.
    let all = kangal_analysis::told_stages::MESH_STAGES;
    let mut left = all.iter();
    assert!(names.iter().all(|n| left.any(|a| a == n)), "{names:?}");
    assert!(names.len() >= 2, "{names:?}");
}

#[test]
fn limits_of_ones_own_change_the_count() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    assert!(ws.run("ana_make_mesh"));
    assert!(!has(&ws, "f_ana_limit_doubtful"), "no measure looked at");
    choose(&mut ws, "f_ana_mesh_colour", "ana_colour_min_angle");
    assert!(!ws.list_rows("f_ana_histogram").is_empty());
    let before = ws.field_text("f_ana_mesh_counts");
    ws.set_field("f_ana_limit_doubtful", FieldValue::Number(45.0));
    let after = ws.field_text("f_ana_mesh_counts");
    assert_ne!(before, after);
    // Only those beyond the limit are drawn.
    let drawn = |ws: &Workspace| ws.preview.as_ref().map_or(0, |m| m.tris.len());
    let all = drawn(&ws);
    ws.set_field("f_ana_only_doubtful", FieldValue::Bool(true));
    assert_ne!(drawn(&ws), all);
    ws.press("f_ana_limits_usual");
    assert_eq!(ws.field_text("f_ana_mesh_counts"), before);
}

#[test]
fn the_fineness_sets_the_usual_values_together() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    assert!(ws.run("ana_mesh"));
    let usual = length(&ws, "f_ana_size");
    let told = ws.field_text("f_ana_estimate");
    assert!(told.starts_with('~'), "{told}");
    choose(&mut ws, "f_ana_fineness", "ana_fine_fine");
    assert!((length(&ws, "f_ana_size") - 0.7 * usual).abs() < 1e-9);
    assert_ne!(ws.field_text("f_ana_estimate"), told);
    ws.ok();
    accepted(&ws);
    let mesh = ws.cx.doc.analysis().unwrap().meshes[0].clone();
    assert_eq!((mesh.size, mesh.detail.fineness), (None, Fineness::Fine));
    // Sizes from the walls of 8 mm and the holes of radius 4.5.
    assert!(ws.run("ana_mesh"));
    ws.press("f_ana_by_features");
    assert_eq!(ws.error, None);
    let found = ws.field_text("f_ana_found");
    assert!(
        found.contains("8 mm") && found.contains("4.5 mm"),
        "{found}"
    );
    ws.cancel();
}

/// The elements are counted once the values have come to rest, beside the
/// window: neither a value nor OK does that work or waits for it. The long
/// work asks whether it is to stop; those questions are counted.
#[test]
fn values_and_ok_do_not_wait_for_the_count_of_the_elements() {
    use kangal_kernel::interrupt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    assert!(ws.run("ana_mesh"));
    let told = ws.field_text("f_ana_estimate");
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let _check = interrupt::install(Some(Arc::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
        false
    })));
    let since = |before: usize| asked.load(Ordering::Relaxed) - before;
    ws.set_previews_later(true);
    // Small enough to count at the holes of radius 4.5: at 0.4 the eight elements
    // round a circle ask for smaller ones.
    ws.set_field("f_ana_sag", FieldValue::Length(0.05));
    assert_eq!(ws.field_text("f_ana_estimate"), "counting...");
    ws.finish_preview();
    let once = since(0);
    assert!(once > 1, "{once}");
    let finer = ws.field_text("f_ana_estimate");
    assert!(finer.starts_with('~') && finer != told, "{finer}");
    // The same value again is not counted again.
    let before = asked.load(Ordering::Relaxed);
    ws.set_field("f_ana_sag", FieldValue::Length(0.05));
    ws.set_field("f_ana_sag", FieldValue::Length(0.2));
    ws.ok();
    accepted(&ws);
    assert!(since(before) < once, "{} of {once}", since(before));
    let mesh = &ws.cx.doc.analysis().unwrap().meshes[0];
    assert_eq!(mesh.sag, Some(0.2));
}

#[test]
fn a_region_is_placed_by_a_click_and_makes_the_mesh_finer() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let coarse = make_mesh(&mut ws);
    assert!(ws.run("ana_size_region"));
    let walls = hole_walls(&ws);
    click_faces(&mut ws, &walls[..1]);
    // A round face: a cylinder about its axis, a quarter wider.
    assert!((length(&ws, "f_ana_region_radius") - 5.625).abs() < 1e-9);
    ws.set_field("f_ana_local_size", FieldValue::Length(2.0));
    ws.ok();
    accepted(&ws);
    tree_row(&ws, "Size Region.1");
    let a = ws.cx.doc.analysis().unwrap();
    let what = a.meshes[0].local_sizes[0].what;
    assert!(matches!(what.region, Some(Region::Cylinder { .. })));
    assert!(make_mesh(&mut ws) > coarse);
    // Its Definition opens the same dialog.
    let row = tree_row(&ws, "Size Region.1").item.unwrap();
    ws.click(row, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_size_region"));
    choose(&mut ws, "f_ana_region_shape", "ana_region_box");
    assert!(has(&ws, "f_ana_side_x"));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.meshes[0].local_sizes.len(), 1);
}

#[test]
fn thin_layers_lie_on_the_faces_chosen() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let plain = make_mesh(&mut ws);
    let usual = solve(&mut ws);
    assert!(ws.run("ana_layers"));
    let top = plate_top(&ws);
    click_faces(&mut ws, &[top]);
    ws.set_field("f_ana_layer_first", FieldValue::Length(0.6));
    ws.ok();
    accepted(&ws);
    tree_row(&ws, "Thin Layers.1");
    assert!(make_mesh(&mut ws) > plain);
    let layered = solve(&mut ws);
    let ratio = layered.max_displacement / usual.max_displacement;
    assert!((0.98..1.05).contains(&ratio), "{ratio}");
    let fixed = [usual.reaction[2], layered.reaction[2]];
    assert!((fixed[0] - fixed[1]).abs() < 0.5, "{fixed:?}");
}

/// The bracket cannot be swept: asked for, that is said and no mesh is made; where
/// possible only, it gets the tetrahedra it had.
#[test]
fn swept_layers_are_refused_with_a_reason() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let plain = make_mesh(&mut ws);
    assert!(ws.run("ana_swept_layers"));
    let top = plate_top(&ws);
    click_faces(&mut ws, &[top]);
    assert!(!has(&ws, "f_ana_swept_count"));
    ws.set_field("f_ana_swept_by_size", FieldValue::Bool(false));
    assert!(has(&ws, "f_ana_swept_count"));
    ws.ok();
    accepted(&ws);
    tree_row(&ws, "Swept Layers.1");
    let a = ws.cx.doc.analysis().unwrap();
    let what = a.meshes[0].local_sizes[0].what;
    assert_eq!(what.swept.unwrap().count, Some(4));
    ws.run("ana_make_mesh");
    let said = ws.field_text("f_ana_status");
    assert!(said.contains("cannot be swept"), "{said}");
    ws.cancel();
    assert!(ws.run("ana_mesh"));
    choose(&mut ws, "f_ana_filling", "ana_fill_where_possible");
    ws.ok();
    accepted(&ws);
    assert_eq!(make_mesh(&mut ws), plain);
}

/// Rings are kept below the mesh; nought leaves width and number to the program. A flat
/// face is no hole, and that is said.
#[test]
fn hole_rings_are_kept_and_want_a_hole() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    assert!(ws.run("ana_hole_rings"));
    let top = plate_top(&ws);
    click_faces(&mut ws, &[top]);
    ws.set_field("f_ana_rings_width", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    tree_row(&ws, "Hole Rings.1");
    let a = ws.cx.doc.analysis().unwrap();
    let rings = a.meshes[0].local_sizes[0].what.rings.unwrap();
    assert_eq!(
        (rings.around, rings.width, rings.count),
        (24, Some(4.0), None)
    );
    ws.run("ana_make_mesh");
    let said = ws.field_text("f_ana_status");
    assert!(said.contains("cylindrical hole"), "{said}");
}

/// Joined faces are kept below the mesh with a line of their own; what the mesh will
/// leave out is told in the Mesh dialog, and a bracket without slivers loses nothing.
#[test]
fn faces_are_joined_for_the_mesh_and_what_goes_is_told() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let plain = make_mesh(&mut ws);
    assert!(ws.run("ana_join_faces"));
    let walls = hole_walls(&ws);
    click_faces(&mut ws, &walls[..1]);
    choose(&mut ws, "f_ana_join_how", "ana_join_below");
    assert!(has(&ws, "f_ana_join_below"));
    choose(&mut ws, "f_ana_join_how", "ana_join_kept");
    assert!(!has(&ws, "f_ana_join_below"));
    ws.ok();
    accepted(&ws);
    tree_row(&ws, "Joined Faces.1");
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.meshes[0].local_sizes[0].what.joined, Some(Join::Kept));
    // Keeping what was not in danger changes nothing.
    assert_eq!(make_mesh(&mut ws), plain);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_join_slivers", FieldValue::Bool(true));
    ws.press("f_ana_details");
    let said = ws.field_text("f_ana_details_said");
    assert!(said.contains("Nothing of the part is left out"), "{said}");
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert!(a.meshes[0].detail.join_slivers);
}

/// A mesh in any case is asked for in the settings; a part that can be meshed
/// keeps its exact mesh, and only a rough one is marked.
#[test]
fn a_rough_mesh_is_only_for_parts_without_another() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let plain = make_mesh(&mut ws);
    assert!(ws.run("ana_mesh"));
    assert!(!has(&ws, "f_ana_close_gaps"));
    ws.set_field("f_ana_in_any_case", FieldValue::Bool(true));
    ws.set_field("f_ana_close_gaps", FieldValue::Length(0.2));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let detail = a.meshes[0].detail;
    assert!(detail.in_any_case);
    assert_eq!(detail.close_gaps, Some(0.2));
    assert_eq!(make_mesh(&mut ws), plain);
    assert!(ws.run("ana_quality"));
    assert!(!ws.field_text("f_ana_quality").contains("Not exact"));
}

/// OK keeps limits of one's own in the document, as one step that Undo takes
/// back; Cancel does not.
#[test]
fn limits_of_ones_own_stay_with_the_document() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let limits = |ws: &Workspace| ws.cx.doc.analysis().unwrap().mesh_limits.clone();
    for ok in [false, true] {
        assert!(ws.run("ana_make_mesh"));
        choose(&mut ws, "f_ana_mesh_colour", "ana_colour_jump_size");
        assert!(has(&ws, "f_ana_note"), "told only");
        ws.set_field("f_ana_limit_doubtful", FieldValue::Number(1.5));
        assert!(!has(&ws, "f_ana_note"));
        if ok {
            ws.ok();
            accepted(&ws);
        } else {
            ws.cancel();
        }
        assert_eq!(limits(&ws).len(), usize::from(ok));
    }
    assert_eq!(limits(&ws)[0].measure, "size_jump");
    // They judge the mesh when it is looked at again.
    assert!(ws.run("ana_quality"));
    assert!(ws
        .field_text("f_ana_quality")
        .contains("by limits of this document"));
    choose(&mut ws, "f_ana_mesh_colour", "ana_colour_jump_size");
    ws.press("f_ana_limits_usual");
    ws.ok();
    accepted(&ws);
    assert!(limits(&ws).is_empty());
    assert!(ws.run("undo"));
    assert_eq!(limits(&ws).len(), 1);
}

#[test]
fn the_mesh_can_follow_the_kind_of_study() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    assert!(ws.run("ana_mesh"));
    ws.press("f_ana_by_study");
    assert_eq!(ws.error, None);
    assert!(ws.field_text("f_ana_found").contains("bending"));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.meshes[0].detail.across, Some(2));
}

/// The body of the part itself as the region: the size holds everywhere.
#[test]
fn a_body_can_be_the_region() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let coarse = make_mesh(&mut ws);
    let body = ws.cx.analysis.source.as_ref().unwrap().solid(None);
    let body = body.unwrap().feature;
    assert!(ws.run("ana_size_region"));
    choose(&mut ws, "f_ana_region_shape", "ana_region_body");
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_region_no_body"));
    ws.click(body, false);
    ws.set_field("f_ana_local_size", FieldValue::Length(2.0));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let region = a.meshes[0].local_sizes[0].what.region;
    assert!(matches!(region, Some(Region::Body { body: b, .. }) if b == body));
    assert!(make_mesh(&mut ws) > coarse);
}
