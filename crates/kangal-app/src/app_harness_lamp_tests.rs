// SPDX-License-Identifier: AGPL-3.0-or-later
//! A parametric table lamp modelled in the window the way a person models it,
//! with the workbenches no whole design had used yet.
//!
//! - Base: a weighted turned base (Shaft, two Grooves, a wrench flat by
//!   Pocket), the stem padded to a user parameter `StemLength` typed in
//!   the Formula dialog, its top threaded (Thread/Tap); three sizes of the
//!   stem in place of a design table; a drawing of it with dimensions.
//! - Shade: an Artisan node graph built on the canvas (sliders for the
//!   height, the radius, the bulge of the profile, the twist and the rib
//!   count; a rib curve piped, turned round in a series, two rings), three
//!   variants of the sliders pictured, the result pasted as a dead solid.
//! - Gyroid shade: a turned shell split flat at the top (Split, the
//!   cutting tools), filled with a gyroid of no skin (TPMS Fill), meshed
//!   (Convert to Mesh) and exported as STL.
//! - Arm: a sleeve with a flat, a tube swept along a 3D polyline (Rib).
//! - Socket holder: a cup by Shaft with three snap hooks (Pad, Circular
//!   Pattern).
//! - Bracket: a sheet metal wall with a flange (Wall, Wall On Edge), shown
//!   flat.
//! - Product: the parts placed with Coincidence, Contact and an Angle
//!   constraint on the arm's joint, the lamp head fixed together with the
//!   arm, the angle changed from 30 to 75 degrees.
//!
//! Ignored and behind the `trials` feature (they render):
//!
//! ```text
//! KANGAL_TRIAL_OUT=<folder> cargo test -p kangal-app --features trials \
//!     lamp_ -- --ignored --test-threads 1
//! ```
//!
//! The lamp's frame: z up, the base's axis on z, its bottom at z = 0.

use super::harness_bicycle_tests::{
    circle, deselect, finish_sketch, hide_references, issue, line_through, newest, offset_plane,
    ok_or_log, out_dir, out_location, pick_row, point3, polygon, shot, sketch_on, solids, tool,
    view_shot,
};
use super::harness_parts_tests::{
    choose, click3d, double_click, field_of_check, field_of_slot, key, key_mod, names, pause,
    type_into, type_keys, type_point, H,
};
use super::harness_vice_product_tests::{first_seen, pick3d, round, scrolled_to_row, update_all};
use super::tests::{click_at, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::artisan::engine::{NodeId, PortRef};
use kangal_core::DVec3;

// ---------------------------------------------------------------- window

/// A large window that renders, its files in memory.
fn lamp_harness(files: &MemoryFiles) -> H {
    let files = files.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(2400.0, 1350.0))
        .with_step_dt(1.0 / 60.0)
        .with_theme(egui::Theme::Dark)
        .renderer(super::test_gpu::renderer())
        .build_eframe(move |cc| App::with_context(cc, Box::new(files.clone())));
    h.run_steps(3);
    h
}

/// The part number typed into File > Properties, then File > Save As.
fn save(h: &mut H, files: &MemoryFiles, name: &str, ext: &str) {
    deselect(h);
    if ext == "kpart" {
        menu(h, "File", "Properties...");
        h.run_steps(3);
        type_into(h, "Part number", name);
        press(h, "OK");
        h.run_steps(3);
    }
    let location = out_location(&format!("{name}.{ext}"));
    *files.save_as.borrow_mut() = Some(location.clone());
    menu(h, "File", "Save As...");
    h.run_steps(10);
    let text = files.files.borrow().get(&location).cloned();
    match text {
        Some(text) => {
            std::fs::write(&location, text).expect("the file is written");
            eprintln!("saved {location}");
        }
        None => issue(&format!(
            "File > Save As {name}.{ext} | nothing saved at {location}: {:?} | blocks | none",
            files.files.borrow().keys().collect::<Vec<_>>()
        )),
    }
}

/// The last export (File > Export...) written to `<out>/<file>`.
fn write_export(files: &MemoryFiles, file: &str) -> bool {
    match files.exported.borrow().clone() {
        Some((name, bytes)) => {
            let path = out_dir().join(file);
            std::fs::write(&path, &bytes).expect("the export is written");
            eprintln!(
                "exported {name} ({} bytes) as {}",
                bytes.len(),
                path.display()
            );
            true
        }
        None => false,
    }
}

/// Shows the ribbon tab `key` (tab_gen_texture, tab_sheet_metal): a row
/// of the Workbench switcher, as a person picks it.
fn tab(h: &mut H, key: &str) {
    pause(h);
    super::tests::choose_workbench(h, key);
    if h.state().session.ribbon_tab() != Some(key) {
        issue(&format!(
            "Workbench switcher row {key} | the tab did not show | blocks | none"
        ));
    }
}

/// The topmost widget labelled `label` clicked (a ribbon button whose
/// name the bottom bar or the tree also shows).
fn ribbon(h: &mut H, label: &str) -> bool {
    let pos = h
        .query_all_by_label(label)
        .map(|n| n.rect())
        .min_by(|a, b| a.top().total_cmp(&b.top()));
    match pos {
        Some(r) => {
            pause(h);
            click_at(h, r.center());
            h.run_steps(5);
            true
        }
        None => false,
    }
}

/// A Pocket of the sketch just finished, through both ways (Mirrored
/// extent) by `length`.
fn pocket_both(h: &mut H, length: f64, what: &str) -> bool {
    press(h, "Pocket");
    type_into(h, "Length", &format!("{length}"));
    let m = field_of_check(h, "Mirrored extent");
    pause(h);
    click_at(h, m);
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, what, "workaround", "left out")
}

/// A Pad of the sketch just finished, its length typed (a number or a
/// formula such as `=StemLength`).
fn pad_typed(h: &mut H, length: &str, mirrored: bool, what: &str) -> bool {
    press(h, "Pad");
    type_into(h, "Length", length);
    if mirrored {
        let m = field_of_check(h, "Mirrored extent");
        pause(h);
        click_at(h, m);
    }
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, what, "blocks the lamp", "none")
}

/// Shaft or Groove of the sketch just finished, about its axis.
fn turn(h: &mut H, tool_label: &str, what: &str) -> bool {
    press(h, tool_label);
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, what, "blocks the lamp", "none")
}

/// A closed polygon in the zx plane's sketch given as (z, r) pairs (the
/// sketch's x is the world z, its y the world x), with the axis along z.
fn turned_profile(h: &mut H, zr: &[(f64, f64)], z_span: (f64, f64)) {
    sketch_on(h, "zx plane");
    polygon(h, zr);
    menu(h, "CREATE", "Axis");
    type_point(h, z_span.0, 0.0);
    type_point(h, z_span.1, 0.0);
    key(h, Key::Escape);
    finish_sketch(h);
}

/// The volume of the active part's PartBody, if it has a valid solid.
fn part_volume(h: &H) -> Option<f64> {
    let s = &h.state().session;
    let body = s.cx.doc.main_body()?;
    let shape = s.cx.build.shape(body)?;
    kangal_core::kernel::check_solid(&shape.solid).ok()?;
    kangal_core::measure::solid_properties(&shape.solid).map(|p| p.volume)
}

// ------------------------------------------------------------------ base

/// The base's half section (z, r): a weighted foot Ø160, its shoulder
/// coned in to the stem's Ø24 at z = 34.
const FOOT: &[(f64, f64)] = &[
    (0.0, 0.0),
    (0.0, 80.0),
    (8.0, 80.0),
    (20.0, 70.0),
    (28.0, 34.0),
    (34.0, 14.0),
    (34.0, 0.0),
];

/// The stem's length of the three sizes (S, M, L); M is the one saved.
const STEM: [(&str, f64); 3] = [("S", 150.0), ("M", 200.0), ("L", 260.0)];

/// The user parameter `name` of kind Length made in Tools > Formula...
/// with the value `value`: New Parameter, the Name and Value rows typed.
fn user_parameter(h: &mut H, name: &str, value: f64) -> bool {
    deselect(h);
    menu(h, "Tools", "Formula...");
    h.run_steps(5);
    press(h, "New Parameter");
    h.run_steps(3);
    type_into(h, "Name", name);
    type_into(h, "Value", &format!("{value}"));
    press(h, "OK");
    h.run_steps(5);
    let s = &h.state().session;
    let made =
        s.cx.doc
            .state
            .parameters
            .user
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.value);
    match made {
        Some(v) if (v - value).abs() < 1e-9 => true,
        other => {
            issue(&format!(
                "Formula... New Parameter {name} = {value} | the parameter is {other:?} | blocks the size table | none"
            ));
            false
        }
    }
}

/// Sets the user parameter `name` to `value`: its tree row double-clicked
/// opens the Formula dialog on it, the Value row typed.
fn set_user_parameter(h: &mut H, name: &str, value: f64) {
    deselect(h);
    let row = h
        .query_all_by(|n| {
            n.label()
                .is_some_and(|l| l.starts_with(&format!("{name} = ")))
        })
        .map(|n| n.rect().center())
        .next();
    let Some(row) = row else {
        issue(&format!(
            "tree row of the parameter {name} | not found | workaround | Tools > Formula"
        ));
        return;
    };
    pause(h);
    double_click(h, row);
    h.run_steps(5);
    type_into(h, "Value", &format!("{value}"));
    press(h, "OK");
    h.run_steps(10);
    let got = h
        .state()
        .session
        .cx
        .doc
        .state
        .parameters
        .user
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.value);
    if got != Some(value) {
        issue(&format!(
            "{name} = {value} in the Formula dialog | it is {got:?} | blocks the size table | none"
        ));
    }
    ok_or_log(
        h,
        &format!("update after {name} = {value}"),
        "blocks",
        "none",
    );
}

/// The base: foot and shoulder by Shaft, a decorative Groove round the
/// foot's rim and one round the stem, a wrench flat (the arm's angle is
/// measured from it), the stem padded to `StemLength`, the top Ø16
/// threaded. Three stem sizes pictured; a drawing with dimensions.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn lamp_01_base() {
    let files = MemoryFiles::default();
    let mut h = lamp_harness(&files);

    turned_profile(&mut h, FOOT, (-10.0, 60.0));
    turn(&mut h, "Shaft", "Shaft of the foot");
    eprintln!("foot volume {:?}", part_volume(&h));
    shot(&mut h, "01_base_a_foot");

    // A groove round the rim: z 2..5, r 77..85.
    sketch_on(&mut h, "zx plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, 2.5, 77.0);
    type_point(&mut h, 5.0, 85.0);
    key(&mut h, Key::Escape);
    menu(&mut h, "CREATE", "Axis");
    type_point(&mut h, -10.0, 0.0);
    type_point(&mut h, 20.0, 0.0);
    key(&mut h, Key::Escape);
    finish_sketch(&mut h);
    turn(&mut h, "Groove", "Groove round the foot's rim");

    // The wrench flat: x 74..90 cut through the foot.
    sketch_on(&mut h, "xy plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, 74.0, -50.0);
    type_point(&mut h, 95.0, 50.0);
    key(&mut h, Key::Escape);
    finish_sketch(&mut h);
    pocket_both(&mut h, 50.0, "Pocket of the wrench flat");

    // Knowledge: the stem's length is a user parameter.
    let param = user_parameter(&mut h, "StemLength", 200.0);
    let shoulder = offset_plane(&mut h, "xy plane", 34.0);
    sketch_on(&mut h, &shoulder);
    circle(&mut h, 0.0, 0.0, 12.0);
    finish_sketch(&mut h);
    let length = if param { "=StemLength" } else { "200" };
    pad_typed(&mut h, length, false, "Pad of the stem to =StemLength");
    // The top Ø16 x 20 on a plane at 34 + StemLength.
    press(&mut h, "Plane");
    h.run_steps(3);
    pick_row(&mut h, "xy plane");
    type_into(
        &mut h,
        "Offset",
        if param { "=StemLength + 34mm" } else { "234" },
    );
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Plane offset =StemLength + 34mm",
        "workaround",
        "typed 234",
    );
    let top_plane = newest(&h);
    sketch_on(&mut h, &top_plane);
    circle(&mut h, 0.0, 0.0, 8.0);
    finish_sketch(&mut h);
    pad_typed(&mut h, "20", false, "Pad of the threaded top");
    shot(&mut h, "01_base_b_stem");

    // A groove round the stem: z 60..63, r 10..13.
    sketch_on(&mut h, "zx plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, 60.0, 10.0);
    type_point(&mut h, 63.0, 13.0);
    key(&mut h, Key::Escape);
    menu(&mut h, "CREATE", "Axis");
    type_point(&mut h, 40.0, 0.0);
    type_point(&mut h, 80.0, 0.0);
    key(&mut h, Key::Escape);
    finish_sketch(&mut h);
    turn(&mut h, "Groove", "Groove round the stem");

    // Thread M16 on the top: its cylinder, limited by the top face.
    deselect(&mut h);
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    let top = 34.0 + 200.0 + 20.0;
    press(&mut h, "Thread/Tap");
    h.run_steps(3);
    let lateral = first_seen(&h, round(DVec3::new(0.0, 0.0, top - 10.0), DVec3::Z, 8.0));
    click3d(&mut h, lateral);
    let limit = field_of_slot(&h, "Limit Face");
    pause(&mut h);
    click_at(&mut h, limit);
    click3d(&mut h, DVec3::new(2.0, 2.0, top));
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Thread/Tap on the Ø16 top, limited by its end face",
        "cosmetic",
        "no thread",
    );
    eprintln!("base volume {:?}", part_volume(&h));
    eprintln!("solids {:?}", solids(&h));
    eprintln!("tree {:?}", names(&h));

    // Three sizes: the stem's length changed in the Formula dialog.
    issue("Knowledge > Design Table | no design table command exists (a sheet of sizes driving parameters) | workaround | the three sizes set one by one in the Formula dialog and pictured");
    hide_references(&mut h);
    for (size, length) in STEM {
        if param {
            set_user_parameter(&mut h, "StemLength", length);
        }
        eprintln!("size {size}: stem {length}, volume {:?}", part_volume(&h));
        view_shot(&mut h, "Front View", &format!("01_base_size_{size}"));
    }
    view_shot(&mut h, "Isometric View", "01_base_iso");
    view_shot(&mut h, "Front View", "01_base_side");
    save(&mut h, &files, "Base", "kpart");

    drawing_of_base(&mut h, &files);
}

/// File > New Drawing, the base's front and top views, dimensions on
/// its longest lines and its circles, exported to PDF and saved.
fn drawing_of_base(h: &mut H, files: &MemoryFiles) {
    menu(h, "File", "New Drawing");
    h.run_steps(5);
    if h.state().session.active_id().is_some() {
        choose(h, "Format", "A3 ISO");
        choose(h, "Orientation", "Landscape");
        // The base stands 294 high: half size fits the A3 sheet.
        type_into(h, "Scale", "1:2");
        press(h, "OK");
        h.run_steps(10);
    }
    if !h.state().session.is_drawing() {
        issue("File > New Drawing | no drawing became active | blocks the drawing | none");
        return;
    }
    ribbon(h, "Front View");
    if h.state().session.active_id().is_some() {
        press(h, "OK");
        h.run_steps(10);
    }
    ok_or_log(h, "Drafting Front View of the base", "blocks", "none");
    let views = h.state().session.drawing_views();
    eprintln!(
        "views {:?}",
        views.iter().map(|v| v.name.clone()).collect::<Vec<_>>()
    );
    // Projection View of the front, seen from the top (the foot's
    // outline with the wrench flat).
    if let Some(front) = views.first() {
        let c = (front.min + front.max) / 2.0;
        ribbon(h, "Projection View");
        if let Some(p) = sheet_px(h, c) {
            click_at(h, p);
            h.run_steps(5);
        }
        if h.state().session.active_id().is_some() {
            choose(h, "Seen from", "Top");
            press(h, "OK");
            h.run_steps(10);
        }
        ok_or_log(
            h,
            "Projection View (top) of the base",
            "workaround",
            "front only",
        );
    }
    arrange_views(h);
    shot(h, "01_base_drawing_a_views");

    // Generate Dimensions, then a dimension on the longest lines of the
    // front view clicked by hand.
    let before = dimension_count(h);
    if ribbon(h, "Generate Dimensions") {
        if h.state().session.active_id().is_some() {
            press(h, "OK");
            h.run_steps(10);
        }
        ok_or_log(
            h,
            "Generate Dimensions on the base drawing",
            "workaround",
            "dimensions by hand",
        );
    }
    eprintln!("generated dimensions {}", dimension_count(h) - before);
    let lines = longest_lines(h, "Front view", 4);
    for (a, b) in lines {
        let v = view_of(h, "Front view").expect("the front view");
        let mid = v.to_sheet((a + b) / 2.0);
        // The dimension line 12 mm off the edge, away from the view's
        // middle.
        let centre = v.to_sheet(kangal_core::DVec2::ZERO);
        let away = (mid - centre).normalize_or_zero();
        let along = (b - a).normalize_or_zero();
        let side = if along.x.abs() > along.y.abs() {
            kangal_core::DVec2::new(0.0, away.y.signum() * 12.0)
        } else {
            kangal_core::DVec2::new(away.x.signum() * 12.0, 0.0)
        };
        let n0 = dimension_count(h);
        ribbon(h, "Dimensions");
        if let Some(p) = sheet_px(h, mid) {
            click_at(h, p);
            h.run_steps(5);
        }
        if let Some(p) = sheet_px(h, mid + side) {
            click_at(h, p);
            h.run_steps(5);
        }
        if h.state().session.active_id().is_some() {
            press(h, "OK");
            h.run_steps(5);
        }
        ok_or_log(
            h,
            "Dimensions on a line of the front view",
            "workaround",
            "fewer dimensions",
        );
        eprintln!(
            "dimension on the line {a} - {b} (length {:.1}): {} made",
            a.distance(b),
            dimension_count(h) - n0
        );
        if h.state().session.active_id().is_some() {
            key(h, Key::Escape);
        }
    }
    // Diameters of the circles of the top view: a click on each circle.
    if let Some(top) = view_of(h, "Top view") {
        let circles: Vec<(kangal_core::DVec2, f64)> = top
            .cache
            .edges
            .iter()
            .filter(|e| e.source.is_some())
            .filter_map(|e| match e.prim {
                kangal_core::drawing::CachedPrim::Circle { center, radius } => {
                    Some((kangal_core::DVec2::from_array(center), radius))
                }
                _ => None,
            })
            .collect();
        eprintln!("top view circles {circles:?}");
        for (k, (c, r)) in circles.into_iter().take(4).enumerate() {
            let v = view_of(h, "Top view").expect("the top view");
            let ang = 0.5 + k as f64 * 0.7;
            let dir = kangal_core::DVec2::new(ang.cos(), ang.sin());
            let on = v.to_sheet(c + dir * r);
            let n0 = dimension_count(h);
            ribbon(h, "Dimensions");
            if let Some(p) = sheet_px(h, on) {
                click_at(h, p);
                h.run_steps(5);
            }
            if let Some(p) = sheet_px(h, on + dir * 10.0) {
                click_at(h, p);
                h.run_steps(5);
            }
            if h.state().session.active_id().is_some() {
                press(h, "OK");
                h.run_steps(5);
            }
            ok_or_log(
                h,
                "Dimensions on a circle of the top view",
                "workaround",
                "fewer dimensions",
            );
            eprintln!(
                "diameter of the circle R{r:.1}: {} made",
                dimension_count(h) - n0
            );
            if h.state().session.active_id().is_some() {
                key(h, Key::Escape);
            }
        }
    }
    eprintln!("dimensions {}", dimension_count(h));
    if dimension_count(h) == 0 {
        issue(
            "Drafting Dimensions on the base | no dimension was made | blocks the drawing | none",
        );
    }
    shot(h, "01_base_drawing_b_dimensions");
    menu(h, "File", "Export PDF...");
    h.run_steps(10);
    if h.state().session.active_id().is_some() {
        press(h, "OK");
        h.run_steps(10);
    }
    write_export(files, "Base_drawing.pdf");
    save(h, files, "Base_drawing", "kdraw");
}

/// The top view goes below the front one, past the sheet's bottom edge:
/// the front view dragged up (the top view comes along), then the top
/// view dragged up under it, as a person tidies a sheet.
fn arrange_views(h: &mut H) {
    let find = |h: &H, n: &str| {
        h.state()
            .session
            .drawing_views()
            .into_iter()
            .find(|v| v.name == n)
    };
    let (Some(front), Some(top)) = (find(h, "Front view"), find(h, "Top view")) else {
        return;
    };
    let size = h
        .state()
        .session
        .drawing_sheet()
        .map(|s| s.size)
        .unwrap_or_default();
    eprintln!(
        "before arranging: front {:?}-{:?}, top {:?}-{:?}, sheet {size:?}",
        front.min, front.max, top.min, top.max
    );
    if top.min.y >= 12.0 {
        return;
    }
    issue(&format!(
        "Projection View (top) | placed below the front view at {:.0} mm, past the sheet's bottom edge (it should be placeable with the mouse) | cosmetic | dragged up by hand",
        top.min.y
    ));
    let grab = |v: &kangal_core::drawing_display::SheetView| {
        kangal_core::DVec2::new(v.min.x + 2.0, v.max.y - 2.0)
    };
    let lift = (size.y - 22.0 - front.max.y).max(0.0);
    if let (Some(a), Some(b)) = (
        sheet_px(h, grab(&front)),
        sheet_px(h, grab(&front) + kangal_core::DVec2::new(0.0, lift)),
    ) {
        drag(h, a, b, Modifiers::NONE);
    }
    let (Some(front), Some(top)) = (find(h, "Front view"), find(h, "Top view")) else {
        return;
    };
    let up = (front.min.y - 14.0 - top.max.y).max(0.0);
    if let (Some(a), Some(b)) = (
        sheet_px(h, grab(&top)),
        sheet_px(h, grab(&top) + kangal_core::DVec2::new(0.0, up)),
    ) {
        drag(h, a, b, Modifiers::NONE);
    }
    let (Some(front), Some(top)) = (find(h, "Front view"), find(h, "Top view")) else {
        return;
    };
    eprintln!(
        "after arranging: front {:?}-{:?}, top {:?}-{:?}",
        front.min, front.max, top.min, top.max
    );
}

/// Isometric View, then Fit All In, as a person does before picking. A picture
/// that may fail on the GPU (a gyroid of a million triangles takes longer than
/// the test renderer waits): logged, and the test goes on without it.
fn safe_shot(h: &mut H, name: &str) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shot(h, name)));
    if let Err(e) = r {
        let why = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        issue(&format!(
            "picture {name} of the gyroid | the test renderer gave up: {why} | workaround | no picture (the 3D view itself draws it)"
        ));
    }
}

fn safe_view_shot(h: &mut H, view: &str, name: &str) {
    press(h, view);
    press(h, "Fit All In");
    h.run_steps(3);
    safe_shot(h, name);
}

/// A command pressed on the ribbon, or from its group's menu (the
/// group's name) when the ribbon has no room for its icon.
fn press_via_group(h: &mut H, group: &str, label: &str) {
    if h.query_by_label(label).is_none() {
        press(h, group);
        h.run_steps(3);
    }
    press(h, label);
}

fn iso_fit(h: &mut H) {
    pause(h);
    press(h, "Isometric View");
    h.run_steps(3);
    pause(h);
    press(h, "Fit All In");
    h.run_steps(5);
}

fn view_of<'a>(h: &'a H, name: &str) -> Option<&'a kangal_core::drawing::View> {
    let d = h.state().session.cx.doc.drawing()?;
    d.views().find(|v| v.name == name)
}

fn dimension_count(h: &H) -> usize {
    h.state()
        .session
        .cx
        .doc
        .drawing()
        .map(|d| d.views().map(|v| v.dimensions.len()).sum())
        .unwrap_or(0)
}

/// The `n` longest model lines of view `name` (view-plane mm), the
/// distinct lengths first.
fn longest_lines(h: &H, name: &str, n: usize) -> Vec<(kangal_core::DVec2, kangal_core::DVec2)> {
    use kangal_core::drawing::CachedPrim;
    use kangal_core::DVec2;
    let Some(v) = view_of(h, name) else {
        return Vec::new();
    };
    let census = |src: bool| {
        let mut c = [0usize; 4];
        for e in v.cache.edges.iter().filter(|e| e.source.is_some() == src) {
            c[match e.prim {
                CachedPrim::Line { .. } => 0,
                CachedPrim::Arc { .. } => 1,
                CachedPrim::Circle { .. } => 2,
                CachedPrim::Polyline { .. } => 3,
            }] += 1;
        }
        c
    };
    eprintln!(
        "{name} edges (line, arc, circle, polyline): model {:?}, silhouettes {:?}",
        census(true),
        census(false)
    );
    // A straight polyline (a circle seen edge on) counts as a line.
    let mut lines: Vec<(DVec2, DVec2)> = v
        .cache
        .edges
        .iter()
        .filter(|e| e.source.is_some())
        .filter_map(|e| match &e.prim {
            CachedPrim::Line { a, b } => Some((DVec2::from_array(*a), DVec2::from_array(*b))),
            CachedPrim::Polyline {
                points,
                closed: false,
            } if points.len() >= 2 => {
                let a = DVec2::from_array(points[0]);
                let b = DVec2::from_array(*points.last().unwrap());
                let d = (b - a).normalize_or_zero();
                let straight = points.iter().all(|q| {
                    let q = DVec2::from_array(*q) - a;
                    (q - d * q.dot(d)).length() < 0.05
                });
                straight.then_some((a, b))
            }
            _ => None,
        })
        .collect();
    lines.sort_by(|p, q| q.0.distance(q.1).total_cmp(&p.0.distance(p.1)));
    let mut out: Vec<(DVec2, DVec2)> = Vec::new();
    for l in lines {
        let len = l.0.distance(l.1);
        if out.iter().all(|o| (o.0.distance(o.1) - len).abs() > 0.5) {
            out.push(l);
        }
        if out.len() == n {
            break;
        }
    }
    out
}

/// Where the sheet point `p` (mm) is on screen (the canvas fitted to the
/// paper, as after New Drawing), if it can be clicked.
fn sheet_px(h: &H, p: kangal_core::DVec2) -> Option<Pos2> {
    let size = h.state().session.drawing_sheet()?.size;
    let rect = h.state().sheet_canvas.rect();
    let zoom = (rect.width() as f64 / size.x).min(rect.height() as f64 / size.y) * 0.92;
    let c = rect.center();
    let pos = Pos2::new(
        c.x + ((p.x - size.x / 2.0) * zoom) as f32,
        c.y - ((p.y - size.y / 2.0) * zoom) as f32,
    );
    let ok = rect.contains(pos) && !h.state().dialog_rect.contains(pos);
    if !ok {
        eprintln!("drawing click at {p}: off the sheet canvas or under the dialog, skipped");
    }
    ok.then_some(pos)
}

// ----------------------------------------------------------------- shade

/// The graph open in the canvas.
fn graph(h: &H) -> kangal_core::artisan::engine::GraphDoc {
    let id = h
        .state()
        .artisan_canvas
        .feature()
        .expect("the canvas is open");
    h.state().session.artisan(id).unwrap().graph.clone()
}

/// Turns the wheel over the middle of the canvas (negative zooms out).
fn zoom_canvas(h: &mut H, delta: f32) {
    let mid = h.state().artisan_canvas.rect().center();
    h.event(egui::Event::PointerMoved(mid));
    h.run_steps(2);
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, delta),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(30);
}

/// A point of the canvas, from its top left.
fn at(h: &H, x: f32, y: f32) -> Pos2 {
    h.state().artisan_canvas.rect().min + egui::vec2(x, y)
}

/// Double-clicks empty canvas at (x, y), types `text` into the finder and
/// presses Enter; returns the node made.
fn add(h: &mut H, x: f32, y: f32, text: &str) -> NodeId {
    let before = graph(h).graph.nodes.len();
    let p = at(h, x, y);
    assert!(
        h.state().artisan_canvas.rect().contains(p),
        "({x}, {y}) is off the canvas {:?}",
        h.state().artisan_canvas.rect()
    );
    pause(h);
    double_click(h, p);
    type_keys(h, text);
    key(h, Key::Enter);
    h.run_steps(3);
    let g = graph(h);
    assert_eq!(g.graph.nodes.len(), before + 1, "'{text}' made no node");
    eprintln!("node {} '{text}' at ({x}, {y})", before + 1);
    g.graph.nodes.last().unwrap().id
}

fn port(h: &H, node: NodeId, name: &str, output: bool) -> Pos2 {
    h.state()
        .artisan_canvas
        .port_screen(node, name, output)
        .unwrap_or_else(|| panic!("no port {node}.{name}"))
}

/// A primary-button drag from `from` to `to` in small steps.
fn drag(h: &mut H, from: Pos2, to: Pos2, modifiers: Modifiers) {
    pause(h);
    let ev = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    h.event(ev(from, true));
    h.run_steps(1);
    for k in 1..=12 {
        h.event(egui::Event::PointerMoved(from.lerp(to, k as f32 / 12.0)));
        h.run_steps(1);
    }
    h.event(ev(to, false));
    h.run_steps(3);
}

/// Drags a wire from output `a` to input `b`; Shift adds it to the
/// input's wires. A refused wire is logged.
fn wire_with(h: &mut H, a: (NodeId, &str), b: (NodeId, &str), shift: bool) {
    eprintln!("wire {}.{} -> {}.{}", a.0, a.1, b.0, b.1);
    let (from, to) = (port(h, a.0, a.1, true), port(h, b.0, b.1, false));
    let m = if shift {
        Modifiers::SHIFT
    } else {
        Modifiers::default()
    };
    drag(h, from, to, m);
    let want = (PortRef::new(a.0, a.1), PortRef::new(b.0, b.1));
    let made = graph(h)
        .graph
        .wires
        .iter()
        .any(|w| (w.from.clone(), w.to.clone()) == want);
    if !made {
        issue(&format!(
            "Artisan canvas wire {}.{} -> {}.{} | not made: {:?} | blocks the shade | none",
            a.0,
            a.1,
            b.0,
            b.1,
            h.state().artisan_canvas.message()
        ));
    }
}

fn wire(h: &mut H, a: (NodeId, &str), b: (NodeId, &str)) {
    wire_with(h, a, b, false);
}

/// Selects `node` by a click on its header.
fn select(h: &mut H, node: NodeId) {
    let r = h.state().artisan_canvas.node_screen(node).unwrap();
    pause(h);
    click_at(h, r.left_top() + egui::vec2(30.0, 10.0));
}

/// Types `text` into the inspector field `label` of `node` and presses
/// Enter.
fn type_cell(h: &mut H, node: NodeId, label: &str, text: &str) {
    select(h, node);
    let canvas = h.state().artisan_canvas.rect();
    let pos = h
        .query_all_by_label(label)
        .filter(|n| n.accesskit_node().role() == egui::Role::TextInput)
        .filter(|n| n.accesskit_node().value().is_none_or(|v| v != label))
        .map(|n| n.rect())
        .find(|r| r.left() > canvas.right() - 5.0);
    let Some(pos) = pos else {
        issue(&format!(
            "Artisan inspector field {label} of node {node} | not found | blocks | none"
        ));
        return;
    };
    pause(h);
    click_at(h, pos.center());
    h.run_steps(1);
    key_mod(h, Modifiers::COMMAND, Key::A);
    type_keys(h, text);
    key(h, Key::Enter);
    h.run_steps(5);
}

/// The nodes of the shade graph.
struct Shade {
    height: NodeId,
    radius: NodeId,
    bulge: NodeId,
    twist: NodeId,
    ribs: NodeId,
}

/// The lamp shade as a graph: a rib is a spline through nine points of
/// a series t = 0..1, at the height H t, the radius R (1 - 0.4 t) + B sin
/// (180 t) and the angle T t (degrees); it is piped (R2, capped) and
/// turned round N times; a ring R ± 4 at the bottom, the same ring
/// scaled 0.6 and lifted to H at the top; all to the part.
fn build_shade_graph(h: &mut H) -> Shade {
    // The canvas beside the 3D view is narrower than five columns of
    // nodes: zoom out with the wheel first, as a person would.
    zoom_canvas(h, -160.0);
    let (c0, c1, c2, c3) = (10.0, 170.0, 330.0, 490.0);
    let height = add(h, c0, 10.0, "60..180..300");
    let radius = add(h, c0, 80.0, "30..80..150");
    let bulge = add(h, c0, 150.0, "-20..12..40");
    let twist = add(h, c0, 220.0, "-180..90..180");
    let ribs = add(h, c0, 290.0, "3..12..36");
    let t = add(h, c0, 370.0, "series");

    let rad = add(h, c1, 10.0, "=a*(1-0.4*b)+c*sin(b*180deg)");
    let ang = add(h, c1, 130.0, "=a*b");
    let z = add(h, c1, 250.0, "=a*b");
    let step = add(h, c1, 370.0, "=2*pi/a");

    let x = add(h, c2, 10.0, "=a*cos(b*1deg)");
    let y = add(h, c2, 130.0, "=a*sin(b*1deg)");
    let angles = add(h, c2, 250.0, "series");
    let r_out = add(h, c2, 370.0, "=a+4");
    let r_in = add(h, c2, 490.0, "=a-4");

    let point = add(h, c3, 10.0, "construct point");
    let spline = add(h, c3, 120.0, "spline");
    let pipe = add(h, c3, 210.0, "pipe");
    let rotate = add(h, c3, 320.0, "rotate");
    let output = add(h, c3, 470.0, "output to part");

    let c_out = add(h, c3, 600.0, "circle");
    let c_in = add(h, c3, 680.0, "circle");
    let ring = add(h, c3, 760.0, "extrude");
    let scale = add(h, c3, 870.0, "scale");
    let lift = add(h, c3, 980.0, "0,0,0");
    let mv = add(h, c3, 1080.0, "move");
    shot(h, "02_shade_a_nodes_placed");
    {
        let g = graph(h);
        let types: Vec<(NodeId, String)> =
            g.graph.nodes.iter().map(|n| (n.id, n.ty.clone())).collect();
        eprintln!("node types {types:?}");
    }

    // t = 0, 1/8, ..., 1.
    type_cell(h, t, "start", "0");
    type_cell(h, t, "step", "0.125");
    type_cell(h, t, "count", "9");

    wire(h, (radius, "value"), (rad, "a"));
    wire(h, (t, "series"), (rad, "b"));
    wire(h, (bulge, "value"), (rad, "c"));
    wire(h, (twist, "value"), (ang, "a"));
    wire(h, (t, "series"), (ang, "b"));
    wire(h, (height, "value"), (z, "a"));
    wire(h, (t, "series"), (z, "b"));
    wire(h, (rad, "result"), (x, "a"));
    wire(h, (ang, "result"), (x, "b"));
    wire(h, (rad, "result"), (y, "a"));
    wire(h, (ang, "result"), (y, "b"));
    wire(h, (x, "result"), (point, "x"));
    wire(h, (y, "result"), (point, "y"));
    wire(h, (z, "result"), (point, "z"));
    wire(h, (point, "point"), (spline, "points"));
    wire(h, (spline, "curve"), (pipe, "curve"));
    type_cell(h, pipe, "radius", "2");
    type_cell(h, pipe, "cap", "true");

    // The ribs round the axis: N angles 2 pi / N apart.
    wire(h, (ribs, "value"), (step, "a"));
    type_cell(h, angles, "start", "0");
    wire(h, (step, "result"), (angles, "step"));
    wire(h, (ribs, "value"), (angles, "count"));
    wire(h, (pipe, "geometry"), (rotate, "geometry"));
    wire(h, (angles, "series"), (rotate, "angle"));

    // The rings.
    wire(h, (radius, "value"), (r_out, "a"));
    wire(h, (radius, "value"), (r_in, "a"));
    wire(h, (r_out, "result"), (c_out, "radius"));
    wire(h, (r_in, "result"), (c_in, "radius"));
    wire(h, (c_out, "curve"), (ring, "profile"));
    wire_with(h, (c_in, "curve"), (ring, "profile"), true);
    type_cell(h, ring, "height", "8");
    type_cell(h, ring, "symmetric", "true");
    wire(h, (ring, "body"), (scale, "geometry"));
    type_cell(h, scale, "factor", "0.6");
    wire(h, (height, "value"), (lift, "z"));
    wire(h, (scale, "geometry"), (mv, "geometry"));
    wire(h, (lift, "point"), (mv, "vector"));

    wire(h, (rotate, "geometry"), (output, "geometry"));
    wire_with(h, (ring, "body"), (output, "geometry"), true);
    wire_with(h, (mv, "geometry"), (output, "geometry"), true);
    h.run_steps(30);
    Shade {
        height,
        radius,
        bulge,
        twist,
        ribs,
    }
}

/// The state of the graph's nodes that are not Ok, for the log.
fn graph_trouble(h: &H) -> Vec<String> {
    let Some(id) = h.state().artisan_canvas.feature() else {
        return Vec::new();
    };
    match h.state().session.artisan_report(id, false) {
        Ok(r) => r
            .nodes
            .iter()
            .map(|n| (n.node, format!("{:?}", n.state)))
            .filter(|(_, s)| !s.starts_with("Ok"))
            .map(|(id, s)| format!("#{id} {}", s.chars().take(240).collect::<String>()))
            .collect(),
        Err(e) => vec![format!("{e:?}")],
    }
}

/// The Artisan feature's body volume, if it has a solid.
fn artisan_volume(h: &H) -> Option<f64> {
    let s = &h.state().session;
    let id =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name.starts_with("Artisan."))?
            .id;
    let shape = s.cx.build.shape(id)?;
    kangal_core::measure::solid_properties(&shape.solid).map(|p| p.volume)
}

/// The shade built on the Artisan canvas; three variants of its sliders.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn lamp_02_shade_graph() {
    let files = MemoryFiles::default();
    let mut h = lamp_harness(&files);
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let rect = h.state().artisan_canvas.rect();
    eprintln!("canvas {rect:?}");
    let started = std::time::Instant::now();
    let shade = build_shade_graph(&mut h);
    eprintln!("graph built in {:.1?}", started.elapsed());
    let trouble = graph_trouble(&h);
    if !trouble.is_empty() {
        issue(&format!(
            "Artisan shade graph | nodes in error: {trouble:?} | blocks the shade | none"
        ));
    }
    eprintln!("shade volume {:?}", artisan_volume(&h));
    if ribbon(&mut h, "Fit") {
        h.run_steps(10);
    }
    deselect(&mut h);
    press(&mut h, "Isometric View");
    press(&mut h, "Fit All In");
    shot(&mut h, "02_shade_b_canvas_and_part");

    // Three variants: (ribs, twist, bulge, height, radius).
    let variants = [
        ("1_twelve_ribs", 12.0, 90.0, 12.0, 180.0, 80.0),
        ("2_eight_ribs_reverse_twist", 8.0, -150.0, 30.0, 160.0, 90.0),
        ("3_twenty_ribs_waisted", 20.0, 45.0, -15.0, 220.0, 70.0),
    ];
    for (name, n, tw, b, ht, r) in variants {
        let t0 = std::time::Instant::now();
        type_cell(&mut h, shade.ribs, "value", &format!("{n}"));
        type_cell(&mut h, shade.twist, "value", &format!("{tw}"));
        type_cell(&mut h, shade.bulge, "value", &format!("{b}"));
        type_cell(&mut h, shade.height, "value", &format!("{ht}"));
        type_cell(&mut h, shade.radius, "value", &format!("{r}"));
        h.run_steps(30);
        eprintln!(
            "variant {name}: {:.1?}, volume {:?}",
            t0.elapsed(),
            artisan_volume(&h)
        );
        let trouble = graph_trouble(&h);
        if !trouble.is_empty() {
            issue(&format!(
                "Artisan shade variant {name} | nodes in error: {trouble:?} | workaround | other variant"
            ));
        }
        deselect(&mut h);
        press(&mut h, "Isometric View");
        press(&mut h, "Fit All In");
        shot(&mut h, &format!("02_shade_variant_{name}"));
    }
    // Back to the first variant, the one the lamp uses.
    type_cell(&mut h, shade.ribs, "value", "12");
    type_cell(&mut h, shade.twist, "value", "90");
    type_cell(&mut h, shade.bulge, "value", "12");
    type_cell(&mut h, shade.height, "value", "180");
    type_cell(&mut h, shade.radius, "value", "80");
    h.run_steps(30);

    // Close the canvas; bake: Copy the graph's feature, Paste Special As
    // Result into PartBody (a dead solid).
    let close = h
        .query_all_by_label("Close")
        .map(|n| n.rect())
        .find(|r| r.left() > h.state().artisan_canvas.rect().left())
        .map(|r| r.center());
    if let Some(c) = close {
        click_at(&mut h, c);
        h.run_steps(5);
    }
    bake_artisan(&mut h);
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "02_shade_iso");
    view_shot(&mut h, "Front View", "02_shade_side");
    save(&mut h, &files, "Shade", "kpart");
}

/// Copy Artisan.1, select PartBody, Edit > Paste Special... As Result.
fn bake_artisan(h: &mut H) {
    deselect(h);
    pick_row(h, "Artisan.1");
    key_mod(h, Modifiers::COMMAND, Key::C);
    h.run_steps(3);
    pick_row(h, "PartBody");
    menu(h, "Edit", "Paste Special...");
    h.run_steps(5);
    if h.state().session.active_id().is_some() {
        choose(h, "Paste as", "As Result");
        press(h, "OK");
        h.run_steps(10);
    }
    let made = ok_or_log(
        h,
        "Copy Artisan.1, Paste Special As Result into PartBody",
        "workaround",
        "the Artisan body stays the shade",
    );
    let solid = part_volume(h);
    eprintln!("PartBody after the paste: {solid:?}");
    if made && solid.is_none() {
        issue(&format!(
            "Paste Special As Result of Artisan.1 | PartBody has no solid after it (names {:?}) | workaround | the Artisan body stays the shade",
            names(h)
        ));
    }
    if solid.is_some() {
        // The graph's own body hidden: the dead solid is what is seen.
        pick_row(h, "Artisan.1");
        press(h, "Hide/Show");
        h.run_steps(5);
    }
}

// ----------------------------------------------------------- gyroid shade

/// A turned shell 6 thick (Shaft), its top cut flat by Split with a
/// plane, filled with a gyroid of no skin (a perforated shade), meshed and
/// exported as STL.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn lamp_03_gyroid_shade() {
    let files = MemoryFiles::default();
    let mut h = lamp_harness(&files);
    turned_profile(
        &mut h,
        &[(0.0, 80.0), (0.0, 86.0), (170.0, 50.0), (170.0, 44.0)],
        (-10.0, 190.0),
    );
    turn(&mut h, "Shaft", "Shaft of the shade shell");

    // Cutting: Split by a plane at 150, the lower side kept.
    let cut = offset_plane(&mut h, "xy plane", 150.0);
    deselect(&mut h);
    press(&mut h, "Split");
    h.run_steps(3);
    pick_row(&mut h, &cut);
    h.run_steps(5);
    // The arrow points along the plane's normal (up), the side kept:
    // the lower side is the other one.
    let other = field_of_check(&h, "Keep the other side");
    pause(&mut h);
    click_at(&mut h, other);
    h.run_steps(3);
    let v0 = part_volume(&h);
    press(&mut h, "OK");
    h.run_steps(10);
    if ok_or_log(
        &mut h,
        "Split of the shell by a plane at 150",
        "workaround",
        "full shell",
    ) {
        let c = h
            .state()
            .session
            .cx
            .doc
            .main_body()
            .and_then(|b| h.state().session.cx.build.shape(b))
            .and_then(|k| kangal_core::measure::solid_properties(&k.solid))
            .map(|p| p.centroid);
        eprintln!(
            "after the split: volume {v0:?} -> {:?}, centroid {c:?}",
            part_volume(&h)
        );
    }
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "03_gyroid_a_shell_split");

    // TPMS Fill: gyroid, cell 16, wall 1.6, no skin.
    tab(&mut h, "tab_gen_texture");
    deselect(&mut h);
    press(&mut h, "TPMS Fill");
    h.run_steps(3);
    pick_row(&mut h, "PartBody");
    choose(&mut h, "Type", "Gyroid");
    type_into(&mut h, "Cell size", "24");
    type_into(&mut h, "Wall thickness", "1.6");
    type_into(&mut h, "Skin", "0");
    let t0 = std::time::Instant::now();
    press(&mut h, "OK");
    h.run_steps(20);
    let took = t0.elapsed();
    eprintln!("TPMS fill in {took:.1?}");
    if took.as_secs() > 15 {
        issue(&format!(
            "TPMS Fill (gyroid, cell 24, wall 1.6, skin 0) of a 170 mm shade shell | slow: {took:.0?} at OK (cell 16 took about 60 s and its render then timed out on the GPU) | workaround | a coarser cell"
        ));
    }
    let filled = ok_or_log(
        &mut h,
        "TPMS Fill gyroid of the shade shell, skin 0",
        "blocks the texture",
        "none",
    );
    if filled {
        pick_row(&mut h, "PartBody");
        press(&mut h, "Hide/Show");
        h.run_steps(5);
    }
    safe_view_shot(&mut h, "Isometric View", "03_gyroid_b_filled_iso");
    safe_view_shot(&mut h, "Top View", "03_gyroid_c_filled_top");
    deselect(&mut h);
    press(&mut h, "Front View");
    press(&mut h, "Fit All In");
    super::harness_vice_product_tests::zoom_on(
        &mut h,
        &[DVec3::new(-90.0, 0.0, 0.0), DVec3::new(-20.0, 0.0, 70.0)],
    );
    safe_shot(&mut h, "03_gyroid_d_closeup");

    // Convert to Mesh, File > Export (STL).
    let fill = names(&h).into_iter().find(|n| n.starts_with("TPMS Fill."));
    if let Some(fill) = fill {
        deselect(&mut h);
        press(&mut h, "Convert to Mesh");
        h.run_steps(3);
        pick_row(&mut h, &fill);
        type_into(&mut h, "Tolerance", "0.4");
        let t0 = std::time::Instant::now();
        press(&mut h, "OK");
        h.run_steps(20);
        eprintln!("convert to mesh in {:.1?}", t0.elapsed());
        ok_or_log(
            &mut h,
            "Convert to Mesh of the gyroid, tolerance 0.4",
            "workaround",
            "no STL",
        );
        pick_row(&mut h, &fill);
        press(&mut h, "Hide/Show");
        h.run_steps(5);
        safe_view_shot(&mut h, "Isometric View", "03_gyroid_e_mesh");
        deselect(&mut h);
        menu(&mut h, "File", "Export...");
        h.run_steps(5);
        if h.state().session.active_id().is_some() {
            press(&mut h, "OK");
            h.run_steps(20);
        }
        if !write_export(&files, "GyroidShade.stl") {
            issue("File > Export of the gyroid mesh | nothing exported | blocks the STL | none");
        }
    }
    issue("Generative Texture: surface texture | no surface texture (knurl, emboss, displacement) nor Voronoi tool exists; only TPMS and beam lattices filling a body | workaround | the gyroid perforates the shade; the base keeps its turned grooves");
    save(&mut h, &files, "GyroidShade", "kpart");
}

// ------------------------------------------------------------------- arm

/// The arm's centre line: from the sleeve's wall out, up and over.
const ARM: &[(f64, f64, f64)] = &[
    (12.0, 0.0, 10.0),
    (70.0, 0.0, 10.0),
    (120.0, 0.0, 150.0),
    (170.0, 40.0, 210.0),
    (260.0, 40.0, 210.0),
];

/// The arm's end in its own frame: where the socket hangs.
pub(super) const ARM_END: (f64, f64, f64) = (260.0, 40.0, 210.0);

/// The arm: a sleeve Ø28 bore Ø16 over z 0..20 with a flat at x = -12, and
/// a tube Ø10 wall 1.2 swept by Rib along a polyline through five points
/// with R25 bends.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn lamp_04_arm() {
    let files = MemoryFiles::default();
    let mut h = lamp_harness(&files);
    // The tube's section on the yz plane (square to the first run).
    sketch_on(&mut h, "yz plane");
    circle(&mut h, 0.0, 0.0, 5.0);
    finish_sketch(&mut h);
    let section = newest(&h);

    sketch_on(&mut h, "xy plane");
    circle(&mut h, 0.0, 0.0, 14.0);
    circle(&mut h, 0.0, 0.0, 8.0);
    finish_sketch(&mut h);
    pad_typed(&mut h, "20", false, "Pad of the arm's sleeve");
    sketch_on(&mut h, "xy plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, -20.0, -20.0);
    type_point(&mut h, -12.0, 20.0);
    key(&mut h, Key::Escape);
    finish_sketch(&mut h);
    pocket_both(&mut h, 30.0, "Pocket of the sleeve's flat");

    let mut rows = Vec::new();
    for p in ARM {
        rows.push(point3(&mut h, p.0, p.1, p.2));
    }
    super::tests::choose_workbench(&mut h, "wb_generative_shape_design");
    tool(&mut h, "Polyline");
    for r in &rows {
        pick_row(&mut h, r);
    }
    type_into(&mut h, "Radius", "25");
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Polyline through five points, R25",
        "blocks the arm",
        "none",
    );
    super::tests::choose_workbench(&mut h, "wb_part_design");
    let path = newest(&h);

    // Rib: the circle moved to the path, kept at its angle to it, hollow.
    let t0 = std::time::Instant::now();
    tool(&mut h, "Rib");
    pick_row(&mut h, &section);
    pick_row(&mut h, &path);
    let mv = field_of_check(&h, "Move profile to path");
    pause(&mut h);
    click_at(&mut h, mv);
    let thick = field_of_check(&h, "Thick Profile");
    pause(&mut h);
    click_at(&mut h, thick);
    type_into(&mut h, "Thickness1", "1.2");
    press(&mut h, "OK");
    h.run_steps(5);
    let made = ok_or_log(
        &mut h,
        "Rib of a Ø10 circle along the 3D polyline (Keep angle, thick 1.2)",
        "workaround",
        "Pulling direction",
    );
    eprintln!("rib in {:.1?}", t0.elapsed());
    if !made {
        // As the bicycle did: kept square by the pulling direction.
        tool(&mut h, "Rib");
        pick_row(&mut h, &section);
        pick_row(&mut h, &path);
        choose(&mut h, "Profile control", "Pulling direction");
        let sel = field_of_slot(&h, "Selection");
        pause(&mut h);
        click_at(&mut h, sel);
        pick_row(&mut h, "xy plane");
        let mv = field_of_check(&h, "Move profile to path");
        pause(&mut h);
        click_at(&mut h, mv);
        press(&mut h, "OK");
        h.run_steps(5);
        ok_or_log(
            &mut h,
            "Rib along the polyline, pulling direction xy",
            "blocks the arm",
            "none",
        );
    }
    eprintln!("arm volume {:?}", part_volume(&h));
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "04_arm_iso");
    view_shot(&mut h, "Front View", "04_arm_side");
    save(&mut h, &files, "Arm", "kpart");
}

// ---------------------------------------------------------------- socket

/// The socket holder: a cup Ø40 x 40, wall 3, a cable hole Ø12 in its
/// bottom (Shaft); a snap hook (an arm with a barb, Pad mirrored 3)
/// patterned three times round the axis.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn lamp_05_socket() {
    let files = MemoryFiles::default();
    let mut h = lamp_harness(&files);
    turned_profile(
        &mut h,
        &[
            (0.0, 6.0),
            (0.0, 20.0),
            (40.0, 20.0),
            (40.0, 17.0),
            (4.0, 17.0),
            (4.0, 6.0),
        ],
        (-10.0, 60.0),
    );
    turn(&mut h, "Shaft", "Shaft of the socket cup");
    // The hook in the zx plane: (z, x).
    sketch_on(&mut h, "zx plane");
    polygon(
        &mut h,
        &[
            (30.0, 19.0),
            (54.0, 19.0),
            (54.0, 21.5),
            (48.0, 24.0),
            (48.0, 21.5),
            (30.0, 21.5),
        ],
    );
    finish_sketch(&mut h);
    pad_typed(&mut h, "3", true, "Pad of the snap hook, mirrored 3");
    shot(&mut h, "05_socket_a_one_hook");
    let axis = line_through(&mut h, (0.0, 0.0, -10.0), (0.0, 0.0, 70.0));
    deselect(&mut h);
    press(&mut h, "Circular Pattern");
    h.run_steps(3);
    choose(&mut h, "Parameters", "Complete crown");
    type_into(&mut h, "Instance(s)", "3");
    let r = field_of_slot(&h, "Reference element");
    pause(&mut h);
    click_at(&mut h, r);
    pick_row(&mut h, &axis);
    press(&mut h, "OK");
    h.run_steps(10);
    ok_or_log(
        &mut h,
        "Circular Pattern of the hook, 3 round z",
        "blocks the snaps",
        "none",
    );
    eprintln!("socket volume {:?}", part_volume(&h));
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "05_socket_iso");
    view_shot(&mut h, "Front View", "05_socket_side");
    save(&mut h, &files, "Socket", "kpart");
}

// --------------------------------------------------------------- bracket

/// The shade bracket in sheet metal: parameters T 1.5 R 2, a wall 40 x 30
/// with the socket's Ø40.4 hole, a flange 50 high bent up at 90 degrees on
/// its far edge; shown flat (the blank for laser cutting).
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn lamp_06_bracket() {
    let files = MemoryFiles::default();
    let mut h = lamp_harness(&files);
    tab(&mut h, "tab_sheet_metal");
    deselect(&mut h);
    press(&mut h, "Sheet Metal Parameters");
    h.run_steps(3);
    type_into(&mut h, "Thickness", "1.5");
    type_into(&mut h, "Default Bend Radius", "2");
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Sheet Metal Parameters T 1.5 R 2",
        "blocks the bracket",
        "none",
    );

    sketch_on(&mut h, "xy plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, -35.0, -30.0);
    type_point(&mut h, 45.0, 30.0);
    key(&mut h, Key::Escape);
    circle(&mut h, 0.0, 0.0, 20.2);
    finish_sketch(&mut h);
    let sketch = newest(&h);
    tab(&mut h, "tab_sheet_metal");
    deselect(&mut h);
    press(&mut h, "Wall");
    h.run_steps(3);
    pick_row(&mut h, &sketch);
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Wall of the bracket's plate with the socket hole",
        "blocks the bracket",
        "none",
    );
    shot(&mut h, "06_bracket_a_wall");

    // Wall On Edge on the plate's +x edge, top face.
    deselect(&mut h);
    press(&mut h, "Isometric View");
    press(&mut h, "Fit All In");
    press(&mut h, "Wall On Edge");
    h.run_steps(3);
    pick3d(&mut h, DVec3::new(45.0, 10.0, 1.5));
    type_into(&mut h, "Height", "50");
    type_into(&mut h, "Angle", "90");
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Wall On Edge 50 at 90 degrees on the +x edge",
        "blocks the bracket",
        "none",
    );
    eprintln!("bracket solids {:?}", solids(&h));
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "06_bracket_iso");
    press(&mut h, "Fold/Unfold");
    h.run_steps(10);
    view_shot(&mut h, "Top View", "06_bracket_flat_for_laser");
    press(&mut h, "Fold/Unfold");
    h.run_steps(10);
    save(&mut h, &files, "Bracket", "kpart");
}

// --------------------------------------------------------------- product

/// The placement of the instance `instance`: rotation rows, translation.
fn placement(h: &H, instance: &str) -> ([[f64; 3]; 3], [f64; 3]) {
    super::harness_bicycle_tests::placement(h, instance)
}

/// The world point of the part point `q` of `instance`.
fn world(h: &H, instance: &str, q: DVec3) -> DVec3 {
    let (r, t) = placement(h, instance);
    DVec3::new(
        r[0][0] * q.x + r[0][1] * q.y + r[0][2] * q.z,
        r[1][0] * q.x + r[1][1] * q.y + r[1][2] * q.z,
        r[2][0] * q.x + r[2][1] * q.y + r[2][2] * q.z,
    ) + DVec3::from_array(t)
}

/// A constraint tool, two picks, OK, Update All; logged if it fails.
fn constrain_ok(h: &mut H, tool_label: &str, a: DVec3, b: DVec3, angle: Option<f64>) -> bool {
    let before = constraint_states(h).len();
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        super::harness_vice_product_tests::constrain(h, tool_label, a, b);
    }));
    if made.is_err() {
        issue(&format!(
            "{tool_label} at {a} and {b} | a face could not be clicked in any standard view | workaround | Edit Compass"
        ));
        if h.state().session.active_id().is_some() {
            key(h, Key::Escape);
            h.run_steps(3);
        }
        return false;
    }
    if let Some(a) = angle {
        type_into(h, "Angle", &format!("{a}"));
    }
    press(h, "OK");
    h.run_steps(5);
    update_all(h);
    let ok = ok_or_log(
        h,
        &format!("{tool_label} {a} / {b}"),
        "workaround",
        "Edit Compass",
    );
    if ok && constraint_states(h).len() == before {
        let s = &h.state().session;
        issue(&format!(
            "{tool_label} at {a} and {b} | OK gave no constraint and no message (command {:?}, prompt {:?}) | workaround | Edit Compass",
            s.active_id(),
            s.prompt()
        ));
        return false;
    }
    ok
}

/// The constraint names and states of the product.
fn constraint_states(h: &H) -> Vec<String> {
    let s = &h.state().session;
    let p = super::harness_vice_product_tests::product(h);
    s.constraints(p)
        .iter()
        .map(|k| format!("{} {}", k.name, k.state))
        .collect()
}

/// The arm's turn about z, in degrees, from its placement.
fn arm_turn(h: &H) -> f64 {
    let (r, _) = placement(h, "Arm.1");
    r[1][0].atan2(r[0][0]).to_degrees()
}

/// The lamp: the parts put into a product, the base fixed; the arm's
/// sleeve on the stem's top by a Coincidence of the cylinders and a
/// Contact of the sleeve's bottom with the shoulder, turned by an Angle
/// constraint between the flats (30, then 75 degrees); socket, bracket
/// and shade placed at the arm's end and fixed together with it.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn lamp_07_product() {
    use super::harness_vice_product_tests::existing;
    let files = MemoryFiles::default();
    let parts = ["Base", "Arm", "Socket", "Bracket", "Shade"];
    for name in parts {
        let location = out_location(&format!("{name}.kpart"));
        let text = std::fs::read_to_string(&location)
            .unwrap_or_else(|e| panic!("{location}: run the part trials first ({e})"));
        files.files.borrow_mut().insert(location, text);
    }
    let mut h = lamp_harness(&files);
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    let chosen: Vec<String> = parts
        .iter()
        .map(|p| out_location(&format!("{p}.kpart")))
        .collect();
    let chosen: Vec<&str> = chosen.iter().map(|s| s.as_str()).collect();
    existing(&mut h, &files, "Product1", &chosen);
    eprintln!(
        "instances {:?}",
        super::harness_vice_product_tests::instances(&h)
    );
    iso_fit(&mut h);
    shot(&mut h, "07_lamp_a_inserted");

    let at = scrolled_to_row(&mut h, "Base (Base.1)");
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);

    // The head parts are inserted at the origin, over the stem: moved
    // aside first, so a click on the stem finds the stem.
    for (row, x) in [
        ("Socket (Socket.1)", 300.0),
        ("Bracket (Bracket.1)", 400.0),
        ("Shade (Shade.1)", 600.0),
    ] {
        super::harness_bicycle_tests::compass_place(&mut h, row, 0.0, (x, 0.0, 0.0));
    }
    // The arm lifted 40 above the shoulder (z 234) to be clicked.
    let shoulder = 34.0 + 200.0;
    super::harness_bicycle_tests::compass_place(
        &mut h,
        "Arm (Arm.1)",
        0.0,
        (0.0, 0.0, shoulder + 40.0),
    );
    iso_fit(&mut h);
    // Coincidence: the sleeve's outer cylinder R14 and the stem's R12.
    let sleeve = first_seen(
        &h,
        round(
            world(&h, "Arm.1", DVec3::new(0.0, 0.0, 10.0)),
            DVec3::Z,
            14.0,
        ),
    );
    let stem = first_seen(&h, round(DVec3::new(0.0, 0.0, 150.0), DVec3::Z, 12.0));
    constrain_ok(&mut h, "Coincidence Constraint", sleeve, stem, None);
    // Contact: the sleeve's bottom (r 11) and the shoulder ring (r 10).
    let bottom = world(&h, "Arm.1", DVec3::new(0.0, 11.0, 0.0));
    let ring = DVec3::new(0.0, -10.0, shoulder);
    constrain_ok(&mut h, "Contact Constraint", bottom, ring, None);
    let (_, t) = placement(&h, "Arm.1");
    eprintln!(
        "arm at {t:?} after coincidence and contact; {:?}",
        constraint_states(&h)
    );
    if (t[2] - shoulder).abs() > 0.01 || t[0].abs() > 0.01 || t[1].abs() > 0.01 {
        issue(&format!(
            "Coincidence + Contact of the arm's sleeve on the stem | the arm is at {t:?}, the shoulder at z {shoulder} | workaround | Edit Compass"
        ));
        super::harness_bicycle_tests::compass_place(
            &mut h,
            "Arm (Arm.1)",
            0.0,
            (0.0, 0.0, shoulder),
        );
    }

    iso_fit(&mut h);
    // Angle between the flats: the base's at x = 74 (normal +x), the
    // sleeve's at x = -12 (normal -x).
    let base_flat = DVec3::new(74.0, 0.0, 3.0);
    let arm_flat = world(&h, "Arm.1", DVec3::new(-12.0, 0.0, 10.0));
    let angled = constrain_ok(&mut h, "Angle Constraint", arm_flat, base_flat, Some(150.0));
    eprintln!(
        "arm turned {:.3} deg; {:?}",
        arm_turn(&h),
        constraint_states(&h)
    );

    // The head at the arm's end: the socket hanging below it, the
    // bracket's plate on the socket's rim, the shade under the bracket.
    let end = world(&h, "Arm.1", DVec3::new(ARM_END.0, ARM_END.1, ARM_END.2));
    let place = |h: &mut H, row: &str, dz: f64| {
        super::harness_bicycle_tests::compass_place(h, row, 0.0, (end.x, end.y, end.z + dz));
    };
    place(&mut h, "Socket (Socket.1)", -45.0);
    place(&mut h, "Bracket (Bracket.1)", -10.0);
    place(&mut h, "Shade (Shade.1)", -240.0);
    view_shot(&mut h, "Front View", "07_lamp_b_placed_front");

    // Fix Together: arm, socket, bracket, shade.
    deselect(&mut h);
    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        press_via_group(&mut h, "CONSTRAINTS", "Fix Together");
    }));
    if found.is_err() {
        issue("Fix Together | not on the ribbon nor in the CONSTRAINTS group menu at 2400 px | workaround | the head parts placed one by one with the compass");
        shot(&mut h, "issue_fix_together_menu");
        key(&mut h, Key::Escape);
        h.run_steps(3);
        view_shot(&mut h, "Isometric View", "07_lamp_c_angle_a_iso");
        return;
    }
    h.run_steps(3);
    for row in [
        "Arm (Arm.1)",
        "Socket (Socket.1)",
        "Bracket (Bracket.1)",
        "Shade (Shade.1)",
    ] {
        let at = scrolled_to_row(&mut h, row);
        pause(&mut h);
        click_at(&mut h, at);
        h.run_steps(3);
    }
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Fix Together of the arm and the head",
        "workaround",
        "head left behind",
    );
    update_all(&mut h);
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "07_lamp_c_angle_a_iso");
    view_shot(&mut h, "Top View", "07_lamp_c_angle_a_top");

    // The second angle: the constraint's value edited (double-click).
    if angled {
        let name = h
            .state()
            .session
            .constraints(super::harness_vice_product_tests::product(&h))
            .iter()
            .map(|k| k.name.clone())
            .find(|n| n.starts_with("Angle"));
        if let Some(name) = name {
            deselect(&mut h);
            let row = h
                .query_all_by(|n| n.label().is_some_and(|l| l.contains(&name)))
                .map(|n| n.rect().center())
                .find(|p| h.state().bar.tree.is_some_and(|t| t.contains(*p)));
            match row {
                Some(row) => {
                    pause(&mut h);
                    double_click(&mut h, row);
                    h.run_steps(5);
                    type_into(&mut h, "Angle", "105");
                    press(&mut h, "OK");
                    h.run_steps(5);
                    update_all(&mut h);
                    ok_or_log(&mut h, "Angle constraint edited to 105", "workaround", "-");
                }
                None => issue(&format!(
                    "Angle constraint {name} | its tree row was not found | workaround | none"
                )),
            }
        }
        eprintln!(
            "arm turned {:.3} deg after the edit; {:?}",
            arm_turn(&h),
            constraint_states(&h)
        );
        let (_, t) = placement(&h, "Shade.1");
        eprintln!("shade at {t:?}");
    }
    view_shot(&mut h, "Isometric View", "07_lamp_d_angle_b_iso");
    view_shot(&mut h, "Top View", "07_lamp_d_angle_b_top");
    view_shot(&mut h, "Front View", "07_lamp_d_angle_b_front");
    save(&mut h, &files, "Lamp", "kproduct");
}
