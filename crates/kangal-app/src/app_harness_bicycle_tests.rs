// SPDX-License-Identifier: AGPL-3.0-or-later
//! A road bike modelled in the window the way a person models it. Each part
//! (frame, fork, wheel, crankset, chain, saddle, handlebar) is its own test:
//! ribbon buttons pressed, tree rows clicked, values typed into dialog fields
//! and the value bar. The part is saved through File > Save As and pictures of
//! it are rendered. The last test puts the saved parts into a product with
//! Existing Component and places them with assembly constraints and the
//! compass.
//!
//! The tests are slow and write files, so they are ignored and need the
//! `trials` feature (they render). Run them one by one or all together:
//!
//! ```text
//! KANGAL_TRIAL_OUT=<folder> cargo test -p kangal-app --features trials \
//!     bicycle -- --ignored --test-threads 1
//! ```
//!
//! Pictures and files go to `KANGAL_TRIAL_OUT` (default
//! `target/bicycle-trial`). The session is only read, for checks.
//!
//! The bike's frame of reference: x forward, y to the left, z up; the
//! bottom bracket at the origin. Parts are modelled in their own frames.

use super::harness_parts_tests::{
    choose, field_of_check, field_of_slot, key, names, pause, type_into, type_keys, type_point, H,
};
use super::harness_vice_product_tests::scrolled_to_row;
use super::tests::{click_at, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::Harness;
use std::f64::consts::PI;
use std::path::PathBuf;

// ---------------------------------------------------------------- output

/// Where the pictures and the saved files go.
pub(super) fn out_dir() -> PathBuf {
    let dir = std::env::var_os("KANGAL_TRIAL_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bicycle-trial")
        });
    std::fs::create_dir_all(&dir).expect("the output folder");
    dir
}

/// The output folder as the app writes locations (forward slashes).
pub(super) fn out_location(file: &str) -> String {
    let dir = out_dir().to_string_lossy().replace('\\', "/");
    format!("{dir}/{file}")
}

/// A window that renders (the 3D view through the GPU path), its files in
/// memory (`files`), written to disk by `save_part`.
fn bike_harness(files: &MemoryFiles) -> H {
    let files = files.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 1000.0))
        .with_step_dt(1.0 / 60.0)
        .with_theme(egui::Theme::Dark)
        .renderer(super::test_gpu::renderer())
        .build_eframe(move |cc| App::with_context(cc, Box::new(files.clone())));
    h.run_steps(3);
    h
}

/// Renders the window into `<out>/<name>.png`.
pub(super) fn shot(h: &mut H, name: &str) {
    h.remove_cursor();
    h.run_steps(90);
    let image = h.render().expect("rendering with wgpu failed");
    let path = out_dir().join(format!("{name}.png"));
    image.save(&path).expect("the picture is written");
    eprintln!("picture {}", path.display());
}

/// Turns the view (a view button), fits all in and renders.
pub(super) fn view_shot(h: &mut H, view: &str, name: &str) {
    deselect(h);
    press(h, view);
    pause(h);
    press(h, "Fit All In");
    pause(h);
    shot(h, name);
}

/// Appends a line to `<out>/issues.md` and prints it.
pub(super) fn issue(text: &str) {
    use std::io::Write as _;
    eprintln!("ISSUE: {text}");
    let path = out_dir().join("issues.md");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("issues.md");
    writeln!(f, "- {text}").unwrap();
}

/// The part number typed into File > Properties, then File > Save As to
/// `<out>/<name>.kpart`; the file the app saved is written to disk.
fn save_part(h: &mut H, files: &MemoryFiles, name: &str) {
    deselect(h);
    menu(h, "File", "Properties...");
    h.run_steps(3);
    type_into(h, "Part number", name);
    press(h, "OK");
    h.run_steps(3);
    let location = out_location(&format!("{name}.kpart"));
    *files.save_as.borrow_mut() = Some(location.clone());
    menu(h, "File", "Save As...");
    h.run_steps(10);
    let text = files
        .files
        .borrow()
        .get(&location)
        .cloned()
        .unwrap_or_else(|| panic!("{name} was not saved: {:?}", files.files.borrow().keys()));
    std::fs::write(&location, text).expect("the part is written");
    eprintln!("saved {location}");
}

// ---------------------------------------------------------------- checks

/// What went wrong in the build or the open dialog, if anything.
pub(super) fn trouble(h: &H) -> Option<String> {
    let s = &h.state().session;
    let lang = kangal_core::i18n::Lang::En;
    let mut out = Vec::new();
    if let Some(e) = s.error {
        out.push(format!("error: {}", kangal_core::i18n::tr(lang, e)));
    }
    for (f, e) in &s.cx.build.errors {
        let name = s.cx.doc.feature(*f).map(|f| f.name.clone());
        out.push(format!(
            "{name:?} failed: {}",
            kangal_core::i18n::tr(lang, e)
        ));
    }
    if let Some(id) = s.active_id() {
        let notes: Vec<String> = s
            .dialog()
            .unwrap_or_default()
            .iter()
            .filter(|f| f.key.ends_with("_state") || f.key.ends_with("_note"))
            .map(|f| s.field_text(f.key))
            .filter(|t| !t.is_empty())
            .collect();
        out.push(format!("dialog {id} still open {notes:?}"));
    }
    (!out.is_empty()).then(|| out.join("; "))
}

/// After an OK: the build is clean and no dialog is open. If not, the trouble
/// is logged as an issue with `what`, a picture is taken and the dialog
/// cancelled; false is returned so the test can go round it.
pub(super) fn ok_or_log(h: &mut H, what: &str, severity: &str, workaround: &str) -> bool {
    match trouble(h) {
        None => true,
        Some(t) => {
            let n = ISSUE_PICTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let pic = format!("issue_{}_{n:02}", std::process::id());
            shot(h, &pic);
            issue(&format!(
                "{what} | {t} | {severity} | {workaround} (picture {pic}.png)"
            ));
            if h.state().session.active_id().is_some() {
                key(h, Key::Escape);
                h.run_steps(5);
            } else if !h.state().session.cx.build.errors.is_empty() {
                // The failed feature is taken back, as a person would.
                super::harness_parts_tests::key_mod(h, egui::Modifiers::COMMAND, Key::Z);
                h.run_steps(5);
            }
            false
        }
    }
}

static ISSUE_PICTURE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// The solids the active part shows and whether each is valid.
pub(super) fn solids(h: &H) -> Vec<(String, f64, bool)> {
    let s = &h.state().session;
    s.cx.build
        .shapes
        .iter()
        .filter_map(|k| {
            let p = kangal_core::measure::solid_properties(&k.solid)?;
            let name = s.cx.doc.feature(k.feature).map(|f| f.name.clone())?;
            Some((
                name,
                p.volume,
                kangal_core::kernel::check_solid(&k.solid).is_ok(),
            ))
        })
        .collect()
}

/// The volume of PartBody's solid, which must be valid.
pub(super) fn body_volume(h: &H) -> f64 {
    let s = &h.state().session;
    let body = s.cx.doc.main_body().expect("a PartBody");
    let shape = s.cx.build.shape(body).expect("PartBody has a solid");
    assert_eq!(kangal_core::kernel::check_solid(&shape.solid), Ok(()));
    kangal_core::measure::solid_properties(&shape.solid)
        .expect("measurable")
        .volume
}

fn near(got: f64, want: f64, rel: f64, step: &str) {
    assert!(
        (got - want).abs() <= rel * want.abs().max(1.0),
        "{step}: {got}, by hand {want}"
    );
}

/// The volume of revolving the closed polygon `pts` (x = radius, y =
/// along the axis) a full turn about the y axis: Pappus, 2 pi times the
/// first moment of its area about the axis.
fn revolved_polygon(pts: &[(f64, f64)]) -> f64 {
    let mut moment = 0.0;
    for i in 0..pts.len() {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        let cross = x0 * y1 - x1 * y0;
        moment += cross * (x0 + x1);
    }
    // First moment about the y axis: (1/6) sum cross (x0 + x1).
    2.0 * PI * (moment / 6.0).abs()
}

// ---------------------------------------------------------------- actions

/// A click on the empty background of the 3D view: nothing is selected.
pub(super) fn deselect(h: &mut H) {
    pause(h);
    key(h, Key::Escape);
    h.run_steps(2);
    // A click on empty background clears the selection. Where the
    // background is depends on the model and the view, so spots near the
    // view's edges are tried until one leaves nothing selected (a click on
    // the model selects it instead, and the next spot clears that).
    if h.state().session.cx.selection.is_empty() {
        return;
    }
    let r = h.state().viewport.rect();
    let spots = [
        r.right_bottom() + egui::vec2(-60.0, -140.0),
        r.right_top() + egui::vec2(-60.0, 160.0),
        r.center_top() + egui::vec2(0.0, 20.0),
        r.center_bottom() + egui::vec2(0.0, -100.0),
        r.left_center() + egui::vec2(380.0, 0.0),
        r.right_center() + egui::vec2(-20.0, 0.0),
    ];
    for at in spots {
        click_at(h, at);
        h.run_steps(3);
        if h.state().session.cx.selection.is_empty() {
            return;
        }
    }
}

/// Ctrl+click at `pos` (adds to the selection).
pub(super) fn ctrl_click(h: &mut H, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::COMMAND,
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    h.event(button(true));
    h.run_steps(1);
    h.event(button(false));
    h.run_steps(2);
}

/// Hides the reference points, lines and planes of the part, as a person
/// tidies the picture: the rows Ctrl+clicked in the tree, then Hide/Show.
pub(super) fn hide_references(h: &mut H) {
    deselect(h);
    // Only the shown ones: Hide/Show swaps, and a sketch a feature took
    // in is hidden already.
    let rows: Vec<String> = h
        .state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .filter(|f| !f.hidden)
        .map(|f| f.name.clone())
        .filter(|n| {
            ["Point.", "Line.", "Plane.", "Polyline.", "Sketch."]
                .iter()
                .any(|p| n.starts_with(p))
        })
        .collect();
    if rows.is_empty() {
        return;
    }
    // The first row replaces the selection; Ctrl adds the others.
    for (i, r) in rows.iter().enumerate() {
        let at = scrolled_to_row(h, r);
        pause(h);
        if i == 0 {
            click_at(h, at);
        } else {
            ctrl_click(h, at);
        }
    }
    press(h, "Hide/Show");
    h.run_steps(5);
    deselect(h);
}

/// The name of the feature made last (the highest id; a feature made in
/// a geometrical set is not last in the tree order).
pub(super) fn newest(h: &H) -> String {
    h.state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .max_by_key(|f| f.id.0)
        .map(|f| f.name.clone())
        .expect("a feature")
}

/// Clicks the tree row `name`, scrolled into view first.
pub(super) fn pick_row(h: &mut H, name: &str) {
    let at = scrolled_to_row(h, name);
    pause(h);
    click_at(h, at);
    h.run_steps(3);
}

/// Starts the tool `label` with nothing selected.
pub(super) fn tool(h: &mut H, label: &str) {
    deselect(h);
    press(h, label);
    h.run_steps(3);
}

/// Starts a sketch on the plane (tree row) `plane`.
pub(super) fn sketch_on(h: &mut H, plane: &str) {
    tool(h, "Sketch");
    pick_row(h, plane);
    h.run_steps(60);
    assert_eq!(
        h.state().session.cx.workbench,
        kangal_core::workbench::WorkbenchId::Sketcher,
        "a sketch on {plane}"
    );
}

pub(super) fn finish_sketch(h: &mut H) {
    press(h, "Finish Sketch");
    pause(h);
}

/// A circle centred at the sketch point (x, y), its radius typed.
pub(super) fn circle(h: &mut H, x: f64, y: f64, r: f64) {
    press(h, "Circle");
    type_point(h, x, y);
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, &format!("{r}"));
    key(h, Key::Enter);
    key(h, Key::Escape);
}

/// A closed polygon through `pts` typed into the value bar (back to the
/// first point at the end).
pub(super) fn polygon(h: &mut H, pts: &[(f64, f64)]) {
    press(h, "Profile");
    for &(x, y) in pts.iter().chain(pts.first()) {
        type_point(h, x, y);
    }
    key(h, Key::Escape);
}

/// The sketch's axis from `a` to `b` (CREATE > Axis).
pub(super) fn axis(h: &mut H, a: (f64, f64), b: (f64, f64)) {
    menu(h, "CREATE", "Axis");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
}

/// A slot (Elongated Hole) from centre `a` to centre `b`, radius `r`.
fn slot(h: &mut H, a: (f64, f64), b: (f64, f64), r: f64) {
    press(h, "Elongated Hole");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    // The value bar shows H, V and Radius: Tab twice to the radius.
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, &format!("{r}"));
    key(h, Key::Enter);
    key(h, Key::Escape);
}

/// A reference point by coordinates (Point dialog).
pub(super) fn point3(h: &mut H, x: f64, y: f64, z: f64) -> String {
    tool(h, "Point");
    type_into(h, "X", &format!("{x}"));
    type_into(h, "Y", &format!("{y}"));
    type_into(h, "Z", &format!("{z}"));
    press(h, "OK");
    h.run_steps(3);
    newest(h)
}

/// A reference line between two points (Line dialog, Point-Point).
pub(super) fn line_through(h: &mut H, a: (f64, f64, f64), b: (f64, f64, f64)) -> String {
    let pa = point3(h, a.0, a.1, a.2);
    let pb = point3(h, b.0, b.1, b.2);
    tool(h, "Line");
    pick_row(h, &pa);
    pick_row(h, &pb);
    press(h, "OK");
    h.run_steps(3);
    newest(h)
}

/// A plane offset `offset` from the plane `from`.
pub(super) fn offset_plane(h: &mut H, from: &str, offset: f64) -> String {
    tool(h, "Plane");
    pick_row(h, from);
    type_into(h, "Offset", &format!("{offset}"));
    press(h, "OK");
    h.run_steps(3);
    newest(h)
}

/// A tube along the reference line `center`: Rib of the circle sketch
/// `profile`, the profile moved to the start of the line and kept square
/// to it by a pulling direction (the normal of the plane `pull`); hollow
/// with a wall `wall` when given. Returns whether it was made.
pub(super) fn tube(h: &mut H, profile: &str, center: &str, pull: &str, wall: Option<f64>) -> bool {
    let started = std::time::Instant::now();
    tool(h, "Rib");
    pick_row(h, profile);
    pick_row(h, center);
    choose(h, "Profile control", "Pulling direction");
    let sel = field_of_slot(h, "Selection");
    pause(h);
    click_at(h, sel);
    pick_row(h, pull);
    let mv = field_of_check(h, "Move profile to path");
    pause(h);
    click_at(h, mv);
    if let Some(t) = wall {
        let thick = field_of_check(h, "Thick Profile");
        pause(h);
        click_at(h, thick);
        type_into(h, "Thickness1", &format!("{t}"));
    }
    press(h, "OK");
    h.run_steps(5);
    let made = ok_or_log(
        h,
        &format!("Rib of {profile} along {center} (pulling {pull}, wall {wall:?})"),
        "blocks a bike",
        "none yet",
    );
    eprintln!("rib {profile} along {center}: {:.1?}", started.elapsed());
    made
}

/// Pad of the sketch just finished, `length` typed; `mirrored` ticks
/// Mirrored extent.
pub(super) fn pad(h: &mut H, length: f64, mirrored: bool) -> bool {
    press(h, "Pad");
    type_into(h, "Length", &format!("{length}"));
    if mirrored {
        let m = field_of_check(h, "Mirrored extent");
        pause(h);
        click_at(h, m);
    }
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, &format!("Pad {length}"), "blocks a bike", "none yet")
}

/// Shaft of the sketch just finished, about its axis.
pub(super) fn shaft(h: &mut H, what: &str) -> bool {
    press(h, "Shaft");
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, &format!("Shaft ({what})"), "blocks a bike", "none yet")
}

/// Colours the feature or body `row` from its context menu (Properties,
/// the fill colour swatch, a standard colour such as `#141414`).
pub(super) fn colour(h: &mut H, row: &str, swatch: &str) {
    deselect(h);
    let at = scrolled_to_row(h, row);
    super::harness_parts_tests::right_click(h, at);
    press(h, "Properties Alt+Enter");
    h.run_steps(3);
    press(h, "Fill colour: Pick a colour");
    h.run_steps(3);
    press(h, swatch);
    h.run_steps(3);
    press(h, "OK");
    h.run_steps(3);
}

/// A circular pattern of the features `objects` (the last one is in the
/// box already when it was made last), `count` in a complete crown about
/// the reference line or edge row `axis`.
fn crown(h: &mut H, objects: &[&str], count: u32, axis_row: &str) -> bool {
    deselect(h);
    press(h, "Circular Pattern");
    h.run_steps(3);
    choose(h, "Parameters", "Complete crown");
    type_into(h, "Instance(s)", &format!("{count}"));
    let r = field_of_slot(h, "Reference element");
    pause(h);
    click_at(h, r);
    pick_row(h, axis_row);
    if !objects.is_empty() {
        let o = field_of_slot(h, "Object to pattern");
        pause(h);
        click_at(h, o);
        for name in objects {
            pick_row(h, name);
        }
    }
    press(h, "OK");
    h.run_steps(10);
    ok_or_log(
        h,
        &format!("Circular Pattern of {objects:?}, {count} about {axis_row}"),
        "blocks a bike",
        "none yet",
    )
}

// ------------------------------------------------------------------ frame

/// The frame: chain stays and seat stays as ribs along reference lines,
/// a dropout plate padded with its axle hole, the left side mirrored; the
/// seat tube, top tube and down tube as hollow ribs; the head tube and
/// the bottom bracket shell by Shaft, bored by Pocket.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_01_frame() {
    let files = MemoryFiles::default();
    let mut h = bike_harness(&files);

    // Tube sections, circles on the yz plane round the origin.
    for r in [9.0, 7.0, 14.3, 17.5] {
        sketch_on(&mut h, "yz plane");
        circle(&mut h, 0.0, 0.0, r);
        finish_sketch(&mut h);
    }
    // Sketch.1 chain stay 18, .2 seat stay 14, .3 seat and top tube
    // 28.6, .4 down tube 35.

    // Left chain stay and seat stay.
    let cs = line_through(&mut h, (-12.0, 25.0, 0.0), (-400.0, 62.0, 68.0));
    tube(&mut h, "Sketch.1", &cs, "zx plane", None);
    let ss = line_through(&mut h, (-140.0, 15.0, 470.0), (-398.0, 62.0, 85.0));
    tube(&mut h, "Sketch.2", &ss, "zx plane", None);
    shot(&mut h, "frame_a_left_stays");

    // Left dropout: a plate on a plane 65 out from zx, with the axle hole
    // (in the zx plane's sketch, x is the world z and y the world x).
    let plane = offset_plane(&mut h, "zx plane", 65.0);
    sketch_on(&mut h, &plane);
    polygon(
        &mut h,
        &[
            (60.0, -430.0),
            (52.0, -392.0),
            (92.0, -382.0),
            (102.0, -405.0),
            (82.0, -430.0),
        ],
    );
    circle(&mut h, 70.0, -405.0, 5.0);
    finish_sketch(&mut h);
    pad(&mut h, 6.0, false);

    // The right side: Mirror of the body in the zx plane.
    tool(&mut h, "Mirror");
    pick_row(&mut h, "zx plane");
    press(&mut h, "OK");
    h.run_steps(10);
    ok_or_log(
        &mut h,
        "Mirror of the stays and dropout in the zx plane",
        "blocks a bike",
        "none yet",
    );
    shot(&mut h, "frame_b_stays_mirrored");

    // Main triangle: seat tube, top tube, down tube, hollow (wall 1.2).
    let st = line_through(&mut h, (0.0, 0.0, 0.0), (-153.0, 0.0, 518.0));
    tube(&mut h, "Sketch.3", &st, "zx plane", Some(1.2));
    let tt = line_through(&mut h, (-142.0, 0.0, 479.4), (406.0, 0.0, 575.0));
    tube(&mut h, "Sketch.3", &tt, "zx plane", Some(1.2));
    let dt = line_through(&mut h, (0.0, 0.0, 0.0), (435.7, 0.0, 483.5));
    tube(&mut h, "Sketch.4", &dt, "zx plane", Some(1.4));
    shot(&mut h, "frame_c_main_triangle");

    // Bottom bracket shell: a Shaft about the y axis of a rectangle
    // radius 0..21, y -34..34 (xy plane: sketch x = world x).
    sketch_on(&mut h, "xy plane");
    polygon(
        &mut h,
        &[(0.0, -34.0), (21.0, -34.0), (21.0, 34.0), (0.0, 34.0)],
    );
    axis(&mut h, (0.0, -50.0), (0.0, 50.0));
    finish_sketch(&mut h);
    shaft(&mut h, "bottom bracket shell");

    // Head tube: a Shaft about the steering axis in the zx plane (sketch x
    // is world z, sketch y is world x): from Hb (445, 455) up 150 along
    // (-0.309, 0.951), radius 22.
    let (bx, bz) = (445.0, 455.0);
    let (dx, dz) = (-(72f64.to_radians().cos()), 72f64.to_radians().sin());
    let (nx, nz) = (dz, -dx); // normal to the axis, forward
    let p = |t: f64, r: f64| (bz + dz * t + nz * r, bx + dx * t + nx * r);
    sketch_on(&mut h, "zx plane");
    polygon(
        &mut h,
        &[p(0.0, 0.0), p(0.0, 22.0), p(150.0, 22.0), p(150.0, 0.0)],
    );
    axis(&mut h, p(-20.0, 0.0), p(170.0, 0.0));
    finish_sketch(&mut h);
    shaft(&mut h, "head tube");
    shot(&mut h, "frame_d_shells");

    // Bores: the bottom bracket Ø34 through (a circle on the zx plane,
    // Pocket mirrored 40), the head tube Ø34 along its axis (a circle on
    // a plane normal to the axis at its bottom, Pocket up 160).
    sketch_on(&mut h, "zx plane");
    circle(&mut h, 0.0, 0.0, 17.0);
    finish_sketch(&mut h);
    press(&mut h, "Pocket");
    type_into(&mut h, "Length", "40");
    let m = field_of_check(&h, "Mirrored extent");
    pause(&mut h);
    click_at(&mut h, m);
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Pocket Ø34 mirrored 40 through the bottom bracket",
        "cosmetic",
        "bracket left solid",
    );

    let v = body_volume(&h);
    eprintln!("frame volume {v}");
    eprintln!("solids {:?}", solids(&h));
    colour(&mut h, "PartBody", "#DC2828");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "01_frame_iso");
    view_shot(&mut h, "Left View", "01_frame_side");
    save_part(&mut h, &files, "Frame");
}

// ------------------------------------------------------------------ wheel

/// The rim section (x = radius, y = along the axle): a channel open
/// outwards, its bed at 311 (622 bead seat), flanges to 318.
const RIM: &[(f64, f64)] = &[
    (290.0, -6.0),
    (300.0, -10.0),
    (318.0, -10.0),
    (318.0, -8.0),
    (311.0, -8.0),
    (311.0, 8.0),
    (318.0, 8.0),
    (318.0, 10.0),
    (300.0, 10.0),
    (290.0, 6.0),
];

/// The hub's half section: axle Ø10 over 140, shell Ø30, flanges Ø60.
const HUB: &[(f64, f64)] = &[
    (0.0, -70.0),
    (5.0, -70.0),
    (5.0, -35.0),
    (15.0, -35.0),
    (15.0, -31.0),
    (30.0, -31.0),
    (30.0, -27.0),
    (15.0, -27.0),
    (15.0, 27.0),
    (30.0, 27.0),
    (30.0, 31.0),
    (15.0, 31.0),
    (15.0, 35.0),
    (5.0, 35.0),
    (5.0, 70.0),
    (0.0, 70.0),
];

/// The wheel: rim and hub by one Shaft of two sections about the y axis,
/// the tyre by a Shaft of a circle, two spokes as ribs along reference
/// lines and a circular pattern of them (36 spokes), coloured.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_02_wheel() {
    let files = MemoryFiles::default();
    let mut h = bike_harness(&files);

    sketch_on(&mut h, "xy plane");
    polygon(&mut h, RIM);
    polygon(&mut h, HUB);
    axis(&mut h, (0.0, -100.0), (0.0, 100.0));
    finish_sketch(&mut h);
    if shaft(&mut h, "rim and hub") {
        let want = revolved_polygon(RIM) + revolved_polygon(HUB);
        near(body_volume(&h), want, 1e-6, "rim and hub");
    }

    // Tyre 25-622: a circle Ø25 on the rim bed.
    sketch_on(&mut h, "xy plane");
    circle(&mut h, 324.5, 0.0, 14.0);
    axis(&mut h, (0.0, -100.0), (0.0, 100.0));
    finish_sketch(&mut h);
    shaft(&mut h, "tyre");
    shot(&mut h, "wheel_a_rim_hub_tyre");

    // Spokes Ø2: a circle on the xy plane, ribs along lines from the
    // flanges to the rim bed, crossing (one from each flange).
    sketch_on(&mut h, "xy plane");
    circle(&mut h, 0.0, 0.0, 1.0);
    finish_sketch(&mut h);
    let spoke = newest(&h);
    let s1 = line_through(&mut h, (0.0, 29.0, 26.0), (60.0, 2.0, 285.5));
    tube(&mut h, &spoke, &s1, "yz plane", None);
    let r1 = newest(&h);
    let s2 = line_through(&mut h, (0.0, -29.0, 26.0), (-60.0, -2.0, 285.5));
    tube(&mut h, &spoke, &s2, "yz plane", None);
    let r2 = newest(&h);
    let axle = line_through(&mut h, (0.0, -80.0, 0.0), (0.0, 80.0, 0.0));
    crown(&mut h, &[&r1, &r2], 18, &axle);
    eprintln!("solids {:?}", solids(&h));

    colour(&mut h, "PartBody", "#808080");
    let tyre = names(&h)
        .into_iter()
        .filter(|n| n.starts_with("Shaft."))
        .nth(1)
        .expect("the tyre shaft");
    colour(&mut h, &tyre, "#141414");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "02_wheel_iso");
    view_shot(&mut h, "Left View", "02_wheel_side");
    save_part(&mut h, &files, "Wheel");
}

// ------------------------------------------------------------------- fork

/// Where the front axle is in the fork's frame (steering axis along z,
/// the crown race at the origin, x forward): 45 offset, 419.4 down.
const FORK_AXLE: (f64, f64) = (45.0, -419.4);

/// The fork, in its own frame: a raked blade as a rib, a dropout plate
/// with the axle hole, both mirrored; a crown by Pad (Reverse direction)
/// and the steerer by Pad.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_03_fork() {
    let files = MemoryFiles::default();
    let mut h = bike_harness(&files);
    sketch_on(&mut h, "xy plane");
    circle(&mut h, 0.0, 0.0, 12.0);
    finish_sketch(&mut h);
    let (ax, az) = FORK_AXLE;
    let blade = line_through(&mut h, (5.0, 60.0, -20.0), (ax, 60.0, az + 8.0));
    tube(&mut h, "Sketch.1", &blade, "zx plane", None);

    // Dropout plate y 62..68 round the axle (zx sketch: x is z, y is x).
    let plane = offset_plane(&mut h, "zx plane", 62.0);
    sketch_on(&mut h, &plane);
    polygon(
        &mut h,
        &[
            (az - 16.0, ax - 16.0),
            (az - 16.0, ax + 16.0),
            (az + 20.0, ax + 14.0),
            (az + 40.0, ax - 4.0),
            (az + 20.0, ax - 16.0),
        ],
    );
    circle(&mut h, az, ax, 5.0);
    finish_sketch(&mut h);
    pad(&mut h, 6.0, false);
    tool(&mut h, "Mirror");
    pick_row(&mut h, "zx plane");
    press(&mut h, "OK");
    h.run_steps(10);
    ok_or_log(
        &mut h,
        "Fork: Mirror of blade and dropout",
        "blocks a bike",
        "none yet",
    );

    // Crown: a rectangle on the xy plane, padded 35 down.
    sketch_on(&mut h, "xy plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, -18.0, -74.0);
    type_point(&mut h, 30.0, 74.0);
    key(&mut h, Key::Escape);
    finish_sketch(&mut h);
    press(&mut h, "Pad");
    type_into(&mut h, "Length", "35");
    press(&mut h, "Reverse direction");
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Fork crown: Pad 35 reversed",
        "blocks a bike",
        "none yet",
    );
    // Steerer Ø28.6 up 230.
    sketch_on(&mut h, "xy plane");
    circle(&mut h, 0.0, 0.0, 14.3);
    finish_sketch(&mut h);
    pad(&mut h, 230.0, false);
    eprintln!("fork solids {:?}", solids(&h));
    colour(&mut h, "PartBody", "#DC2828");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "03_fork_iso");
    view_shot(&mut h, "Left View", "03_fork_side");
    save_part(&mut h, &files, "Fork");
}

// --------------------------------------------------------------- crankset

/// The pitch radius of a sprocket of `teeth` for the 12.7 chain.
fn pitch_radius(teeth: u32) -> f64 {
    12.7 / (2.0 * (PI / teeth as f64).sin())
}

/// The crankset, spindle along y, the bottom bracket centre at the
/// origin: spindle, a 50 tooth chainring (ring Pad, one tooth gap
/// pocketed and patterned 50 times), five spider arms (one slot padded
/// and patterned), the crank arms and the pedals.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_04_crankset() {
    let files = MemoryFiles::default();
    let mut h = bike_harness(&files);
    // Spindle Ø24 over y -72..72.
    sketch_on(&mut h, "zx plane");
    circle(&mut h, 0.0, 0.0, 12.0);
    finish_sketch(&mut h);
    pad(&mut h, 72.0, true);
    let axle = line_through(&mut h, (0.0, -90.0, 0.0), (0.0, 90.0, 0.0));

    // Chainring 4 thick at y 41..45: a ring R103.5 (the pitch circle plus 2.4) / R86.
    let ring = offset_plane(&mut h, "zx plane", 41.0);
    sketch_on(&mut h, &ring);
    circle(&mut h, 0.0, 0.0, 103.5);
    circle(&mut h, 0.0, 0.0, 86.0);
    finish_sketch(&mut h);
    pad(&mut h, 4.0, false);
    shot(&mut h, "crank_a_ring");
    // One tooth gap: a circle R4 on the pitch circle, pocketed through.
    let rp = pitch_radius(50);
    sketch_on(&mut h, &ring);
    circle(&mut h, rp, 0.0, 4.0);
    finish_sketch(&mut h);
    press(&mut h, "Pocket");
    type_into(&mut h, "Length", "10");
    let m = field_of_check(&h, "Mirrored extent");
    pause(&mut h);
    click_at(&mut h, m);
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Chainring tooth gap Pocket",
        "blocks a bike",
        "none yet",
    );
    let gap = names(&h)
        .into_iter()
        .rfind(|n| n.starts_with("Pocket."))
        .unwrap();
    let t0 = std::time::Instant::now();
    crown(&mut h, &[], 50, &axle);
    eprintln!("50 teeth in {:?}", t0.elapsed());
    let _ = gap;
    shot(&mut h, "crank_b_teeth");

    // Spider: a boss R28 y 41..62 and one arm (a slot to R95), patterned 5.
    sketch_on(&mut h, &ring);
    circle(&mut h, 0.0, 0.0, 28.0);
    finish_sketch(&mut h);
    pad(&mut h, 21.0, false);
    sketch_on(&mut h, &ring);
    slot(&mut h, (0.0, 0.0), (0.0, 94.0), 9.0);
    finish_sketch(&mut h);
    pad(&mut h, 4.0, false);
    crown(&mut h, &[], 5, &axle);

    // Crank arms 170, 12 thick: the right one down at y 50..62, the left
    // one up at y -62..-50 (zx sketch: x is z, y is x).
    let right = offset_plane(&mut h, "zx plane", 56.0);
    sketch_on(&mut h, &right);
    polygon(
        &mut h,
        &[(14.0, -20.0), (14.0, 20.0), (-178.0, 12.0), (-178.0, -12.0)],
    );
    finish_sketch(&mut h);
    pad(&mut h, 6.0, true);
    let left = offset_plane(&mut h, "zx plane", -56.0);
    sketch_on(&mut h, &left);
    polygon(
        &mut h,
        &[(-14.0, -20.0), (-14.0, 20.0), (178.0, 12.0), (178.0, -12.0)],
    );
    finish_sketch(&mut h);
    pad(&mut h, 6.0, true);

    // Pedals: an axle Ø12 and a body 70 x 16 x 95 on each crank end.
    for (side, z) in [(1.0, -170.0), (-1.0, 170.0)] {
        let p = offset_plane(&mut h, "zx plane", side * 62.0);
        sketch_on(&mut h, &p);
        circle(&mut h, z, 0.0, 6.0);
        finish_sketch(&mut h);
        pad(&mut h, 14.0, true);
        let q = offset_plane(&mut h, "zx plane", side * 117.5);
        sketch_on(&mut h, &q);
        press(&mut h, "Rectangle");
        type_point(&mut h, z - 8.0, -35.0);
        type_point(&mut h, z + 8.0, 35.0);
        key(&mut h, Key::Escape);
        finish_sketch(&mut h);
        pad(&mut h, 47.5, true);
    }
    eprintln!("crankset solids {:?}", solids(&h));
    colour(&mut h, "PartBody", "#808080");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "04_crankset_iso");
    view_shot(&mut h, "Left View", "04_crankset_side");
    save_part(&mut h, &files, "Crankset");
}

// ----------------------------------------------------------------- saddle

/// The saddle with its seat post, the clamp at the origin: the post as a
/// rib down the seat tube's slope, a clamp, two rails, and the shell as a
/// Multi-sections Solid through four slot sections.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_05_saddle() {
    let files = MemoryFiles::default();
    let mut h = bike_harness(&files);
    // Post Ø26 from the clamp down 300 along the seat tube (73.5 deg).
    sketch_on(&mut h, "xy plane");
    circle(&mut h, 0.0, 0.0, 13.0);
    finish_sketch(&mut h);
    let (sx, sz) = (16.5f64.to_radians().sin(), 16.5f64.to_radians().cos());
    let post = line_through(
        &mut h,
        (0.0, 0.0, 10.0),
        (300.0 * sx, 0.0, 10.0 - 300.0 * sz),
    );
    tube(&mut h, "Sketch.1", &post, "zx plane", None);
    // Clamp: a cylinder R12 across y at z 12 (zx sketch: x is z).
    sketch_on(&mut h, "zx plane");
    circle(&mut h, 12.0, 0.0, 12.0);
    finish_sketch(&mut h);
    pad(&mut h, 25.0, true);
    // Rails Ø7 along x at y ±20, z 26 (yz sketch: x is y, y is z).
    sketch_on(&mut h, "yz plane");
    circle(&mut h, 20.0, 26.0, 3.5);
    circle(&mut h, -20.0, 26.0, 3.5);
    finish_sketch(&mut h);
    pad(&mut h, 70.0, true);
    shot(&mut h, "saddle_a_post_and_rails");

    // Shell sections: slots on planes across x (yz sketch).
    let mut sections = Vec::new();
    for (x, half, r, z) in [
        (-120.0, 55.0, 20.0, 45.0),
        (-50.0, 42.0, 18.0, 44.0),
        (60.0, 16.0, 14.0, 42.0),
        (140.0, 5.0, 12.0, 44.0),
    ] {
        let p = offset_plane(&mut h, "yz plane", x);
        sketch_on(&mut h, &p);
        slot(&mut h, (-half, z), (half, z), r);
        finish_sketch(&mut h);
        sections.push(newest(&h));
    }
    // Ratio coupling first (the default); if refused, the slots coupled
    // at their tangency and curvature breaks (line to arc), the usual
    // way for such sections.
    let mut made = false;
    for coupling in ["Ratio", "Tangency then curvature"] {
        tool(&mut h, "Multi-sections Solid");
        for s in &sections {
            pick_row(&mut h, s);
        }
        choose(&mut h, "Section coupling", coupling);
        press(&mut h, "OK");
        h.run_steps(10);
        made = ok_or_log(
            &mut h,
            &format!("Multi-sections Solid through four slot sections, coupling {coupling}"),
            "workaround used",
            "the next coupling",
        );
        if made {
            break;
        }
    }
    if made {
        let shell = newest(&h);
        colour(&mut h, &shell, "#141414");
    }
    eprintln!("saddle solids {:?}", solids(&h));
    colour(&mut h, "PartBody", "#808080");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "05_saddle_iso");
    view_shot(&mut h, "Left View", "05_saddle_side");
    save_part(&mut h, &files, "Saddle");
}

// -------------------------------------------------------------- handlebar

/// The steering axis in the bike's frame (head angle 72 deg).
fn steering() -> (f64, f64) {
    (-(72f64.to_radians().cos()), 72f64.to_radians().sin())
}

/// Stem and handlebar, the stem's steerer clamp centre at the origin, in
/// the bike's axes: the clamp, the stem and the bar clamp as ribs along
/// lines, the bar as a rib along a polyline with bends, grips.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_06_handlebar() {
    let files = MemoryFiles::default();
    let mut h = bike_harness(&files);
    for r in [18.0, 16.0, 11.1, 16.5] {
        sketch_on(&mut h, "xy plane");
        circle(&mut h, 0.0, 0.0, r);
        finish_sketch(&mut h);
    }
    let (dx, dz) = steering();
    // Steerer clamp, 40 long along the steering axis, hollow (wall 3.7:
    // the steerer Ø28.6 fits).
    let c = line_through(
        &mut h,
        (-20.0 * dx, 0.0, -20.0 * dz),
        (20.0 * dx, 0.0, 20.0 * dz),
    );
    tube(&mut h, "Sketch.1", &c, "zx plane", Some(3.7));
    // Stem body to the bar centre (100, 0, 10), bar clamp across y.
    // It starts in the clamp's wall (r 14.3 to 18), not on the steering
    // axis: from the axis, through the bore, the union took 806 s.
    let s = line_through(&mut h, (16.0, 0.0, 1.6), (100.0, 0.0, 10.0));
    tube(&mut h, "Sketch.2", &s, "zx plane", None);
    let b = line_through(&mut h, (100.0, -32.0, 10.0), (100.0, 32.0, 10.0));
    tube(&mut h, "Sketch.1", &b, "xy plane", None);
    // The bar: a polyline with R60 bends, swept with a Ø22.2 circle.
    let pts = [
        (40.0, -300.0, 40.0),
        (100.0, -200.0, 10.0),
        (100.0, 200.0, 10.0),
        (40.0, 300.0, 40.0),
    ];
    let mut rows = Vec::new();
    for p in pts {
        rows.push(point3(&mut h, p.0, p.1, p.2));
    }
    // The Polyline is a Surface Design tool: the workbench is
    // switched for it and back.
    super::tests::choose_workbench(&mut h, "wb_generative_shape_design");
    tool(&mut h, "Polyline");
    for r in &rows {
        pick_row(&mut h, r);
    }
    type_into(&mut h, "Radius", "60");
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(
        &mut h,
        "Polyline through four points, R60",
        "blocks a bike",
        "none yet",
    );
    super::tests::choose_workbench(&mut h, "wb_part_design");
    let bar = newest(&h);
    tube(&mut h, "Sketch.3", &bar, "xy plane", None);
    // Grips Ø33 over the bar's ends.
    let lerp = |a: (f64, f64, f64), b: (f64, f64, f64), t: f64| {
        (
            a.0 + (b.0 - a.0) * t,
            a.1 + (b.1 - a.1) * t,
            a.2 + (b.2 - a.2) * t,
        )
    };
    // Each grip starts 3 past the bar's end (an end plug): for a grip that
    // starts exactly at the bar's end face the union can fail with "Where these
    // faces meet could not be decided reliably".
    let g1 = line_through(
        &mut h,
        lerp(pts[0], pts[1], -0.025),
        lerp(pts[0], pts[1], 0.55),
    );
    tube(&mut h, "Sketch.4", &g1, "xy plane", None);
    let grip = newest(&h);
    let g2 = line_through(
        &mut h,
        lerp(pts[3], pts[2], -0.025),
        lerp(pts[3], pts[2], 0.55),
    );
    tube(&mut h, "Sketch.4", &g2, "xy plane", None);
    let grip2 = newest(&h);
    eprintln!("cockpit solids {:?}", solids(&h));
    colour(&mut h, "PartBody", "#808080");
    colour(&mut h, &grip, "#141414");
    colour(&mut h, &grip2, "#141414");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "06_handlebar_iso");
    view_shot(&mut h, "Top View", "06_handlebar_top");
    save_part(&mut h, &files, "Handlebar");
}

// ------------------------------------------------------------------ chain

/// Rear axle and the cog's pitch radius in the bike's frame.
const REAR: (f64, f64) = (-405.0, 70.0);

/// The points where the chain leaves the ring (R1 at the origin) and
/// meets the cog (R2 at `REAR`) on the top run and on the bottom run, in
/// (x, z).
fn chain_tangents() -> [((f64, f64), (f64, f64)); 2] {
    let (r1, r2) = (pitch_radius(50), pitch_radius(15));
    let (dx, dz) = REAR;
    let l = (dx * dx + dz * dz).sqrt();
    let phi = dz.atan2(dx);
    let alpha = ((r1 - r2) / l).acos();
    let mut out = [((0.0, 0.0), (0.0, 0.0)); 2];
    for (k, a) in [phi - alpha, phi + alpha].into_iter().enumerate() {
        let n = (a.cos(), a.sin());
        out[k] = ((r1 * n.0, r1 * n.1), (REAR.0 + r2 * n.0, REAR.1 + r2 * n.1));
    }
    // Top run first.
    if out[0].0 .1 < out[1].0 .1 {
        out.swap(0, 1);
    }
    out
}

/// Angle of (x, z) seen from `c`, from +z toward +x (a turn about +y).
fn turn_angle(p: (f64, f64), c: (f64, f64)) -> f64 {
    (p.0 - c.0).atan2(p.1 - c.1)
}

/// One link of the chain at the roller centre `p` (x, z), its plates
/// toward `q`: a roller Ø7.8 over y 38.2..47.8 and two plates (slots R4.5,
/// 1.2 thick at y 37.9..39.1 and 46.9..48.1). Returns the three features.
fn link(h: &mut H, planes: &[String; 3], p: (f64, f64), q: (f64, f64)) -> Vec<String> {
    let mut made = Vec::new();
    sketch_on(h, &planes[0]);
    circle(h, p.1, p.0, 3.9);
    finish_sketch(h);
    pad(h, 4.8, true);
    made.push(newest(h));
    for plane in &planes[1..] {
        sketch_on(h, plane);
        slot(h, (p.1, p.0), (q.1, q.0), 4.5);
        finish_sketch(h);
        pad(h, 0.6, true);
        made.push(newest(h));
    }
    made
}

/// A rectangular pattern of `objects`, `count` along the reference line
/// `dir`, spacing `step`.
fn run(h: &mut H, objects: &[String], count: usize, step: f64, dir: &str) -> bool {
    deselect(h);
    press(h, "Rectangular Pattern");
    h.run_steps(3);
    let r = field_of_slot(h, "Reference element");
    pause(h);
    click_at(h, r);
    pick_row(h, dir);
    type_into(h, "Instance(s)", &format!("{count}"));
    type_into(h, "Spacing", &format!("{step}"));
    let o = field_of_slot(h, "Object to pattern");
    pause(h);
    click_at(h, o);
    for name in objects {
        pick_row(h, name);
    }
    press(h, "OK");
    h.run_steps(10);
    ok_or_log(
        h,
        &format!("Rectangular Pattern of {objects:?}, {count} x {step} along {dir}"),
        "blocks a bike",
        "none yet",
    )
}

/// A wrap of `objects` about the line `axis_row`: `count` instances,
/// angular spacing `step` degrees.
fn wrap(h: &mut H, objects: &[String], count: usize, step: f64, axis_row: &str) -> bool {
    deselect(h);
    press(h, "Circular Pattern");
    h.run_steps(3);
    choose(h, "Parameters", "Instance(s) & angular spacing");
    type_into(h, "Instance(s)", &format!("{count}"));
    type_into(h, "Angular spacing", &format!("{step}"));
    let r = field_of_slot(h, "Reference element");
    pause(h);
    click_at(h, r);
    pick_row(h, axis_row);
    let o = field_of_slot(h, "Object to pattern");
    pause(h);
    click_at(h, o);
    for name in objects {
        pick_row(h, name);
    }
    press(h, "OK");
    h.run_steps(10);
    ok_or_log(
        h,
        &format!("Circular Pattern of {objects:?}, {count} x {step} deg about {axis_row}"),
        "blocks a bike",
        "none yet",
    )
}

/// The chain and the rear cog, in the bike's frame (the chain line at y
/// 43): one link at the start of each run and wrap, patterned along the
/// runs (Rectangular Pattern along a reference line) and round the ring
/// and the cog (Circular Pattern); the 15 tooth cog in a second body.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_07_chain() {
    let files = MemoryFiles::default();
    let mut h = bike_harness(&files);
    let pitch = 12.7;
    let planes = [
        offset_plane(&mut h, "zx plane", 43.0),
        offset_plane(&mut h, "zx plane", 48.5),
        offset_plane(&mut h, "zx plane", 37.5),
    ];
    let [(t1, t2), (b1, b2)] = chain_tangents();
    let unit = |a: (f64, f64), b: (f64, f64)| {
        let (x, z) = (b.0 - a.0, b.1 - a.1);
        let l = (x * x + z * z).sqrt();
        ((x / l, z / l), l)
    };
    let at = |p: (f64, f64), u: (f64, f64), s: f64| (p.0 + u.0 * s, p.1 + u.1 * s);

    // Top run: a link at t1, plates toward the cog, patterned along it.
    let (u, top_len) = unit(t1, t2);
    let a = link(&mut h, &planes, t1, at(t1, u, pitch));
    shot(&mut h, "chain_a_first_link");
    let top = line_through(&mut h, (t1.0, 43.0, t1.1), (t2.0, 43.0, t2.1));
    let n_top = ((top_len - 6.0) / pitch).floor() as usize + 1;
    let t0 = std::time::Instant::now();
    run(&mut h, &a, n_top, pitch, &top);
    eprintln!("top run of {n_top} in {:?}", t0.elapsed());
    shot(&mut h, "chain_b_top_run");

    // Front wrap: the same link turned about the spindle (+y) from t1
    // forward and down to b1.
    let r1 = pitch_radius(50);
    let step = 2.0 * (pitch / 2.0 / r1).asin().to_degrees();
    let sweep = turn_angle(b1, (0.0, 0.0)) - turn_angle(t1, (0.0, 0.0));
    let sweep = if sweep < 0.0 {
        sweep + 360.0f64.to_radians()
    } else {
        sweep
    };
    let n_front = (sweep.to_degrees() / step - 0.5).floor() as usize + 1;
    let spindle = line_through(&mut h, (0.0, -80.0, 0.0), (0.0, 80.0, 0.0));
    wrap(&mut h, &a, n_front, step, &spindle);
    shot(&mut h, "chain_c_front_wrap");

    // Rear wrap: a link at t2 on the cog, plates forward along the top
    // run, turned about the axle (-y: top toward the back) down to b2.
    let c = link(&mut h, &planes, t2, at(t2, u, -pitch));
    let r2 = pitch_radius(15);
    let step2 = 2.0 * (pitch / 2.0 / r2).asin().to_degrees();
    let sweep2 = turn_angle(t2, REAR) - turn_angle(b2, REAR);
    let sweep2 = if sweep2 < 0.0 {
        sweep2 + 360.0f64.to_radians()
    } else {
        sweep2
    };
    let n_rear = (sweep2.to_degrees() / step2 - 0.5).floor() as usize + 1;
    let rear_axle = line_through(&mut h, (REAR.0, 80.0, REAR.1), (REAR.0, -80.0, REAR.1));
    wrap(&mut h, &c, n_rear, step2, &rear_axle);

    // Bottom run: from the cog to the ring, a link one pitch on from b2.
    let (w, bottom_len) = unit(b2, b1);
    let start = at(b2, w, pitch);
    let b = link(&mut h, &planes, start, b2);
    let bottom = line_through(&mut h, (b2.0, 43.0, b2.1), (b1.0, 43.0, b1.1));
    let n_bottom = ((bottom_len - 6.0) / pitch).floor() as usize;
    run(&mut h, &b, n_bottom, pitch, &bottom);
    eprintln!("chain solids {:?}", solids(&h).len());
    colour(&mut h, "PartBody", "#808080");
    shot(&mut h, "chain_d_closed");

    // The cog in a body of its own: a disc R33.5 with a bore R12, 3 thick,
    // one tooth gap R4 on the pitch circle pocketed and patterned 15.
    tool(&mut h, "Body");
    h.run_steps(3);
    if h.state().session.active_id().is_some() {
        press(&mut h, "OK");
        h.run_steps(3);
    }
    sketch_on(&mut h, &planes[0]);
    circle(&mut h, REAR.1, REAR.0, 33.5);
    circle(&mut h, REAR.1, REAR.0, 12.0);
    finish_sketch(&mut h);
    pad(&mut h, 1.5, true);
    sketch_on(&mut h, &planes[0]);
    circle(&mut h, REAR.1 + r2, REAR.0, 4.0);
    finish_sketch(&mut h);
    press(&mut h, "Pocket");
    type_into(&mut h, "Length", "5");
    let m = field_of_check(&h, "Mirrored extent");
    pause(&mut h);
    click_at(&mut h, m);
    press(&mut h, "OK");
    h.run_steps(5);
    ok_or_log(&mut h, "Cog tooth gap Pocket", "blocks a bike", "none yet");
    crown(&mut h, &[], 15, &rear_axle);
    eprintln!("chain and cog solids {:?}", solids(&h).len());
    view_shot(&mut h, "Left View", "07_chain_side");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "07_chain_iso");
    save_part(&mut h, &files, "Chain");
}

// ---------------------------------------------------------------- product

const PARTS: &[&str] = &[
    "Frame",
    "Fork",
    "Wheel",
    "Wheel",
    "Crankset",
    "Chain",
    "Saddle",
    "Handlebar",
];

/// The placement of the instance `instance`: rotation rows, translation.
pub(super) fn placement(h: &H, instance: &str) -> ([[f64; 3]; 3], [f64; 3]) {
    use super::harness_vice_product_tests::{component, product};
    let p = product(h);
    let c = component(h, instance);
    let k = h
        .state()
        .session
        .components(p)
        .into_iter()
        .find(|k| k.id == c)
        .unwrap();
    (k.placement.rotation, k.placement.translation)
}

/// Edit Compass on the instance row `row`; turns about V (the
/// component's y) by `turn` degrees when not zero, then moves it to `at`.
pub(super) fn compass_place(h: &mut H, row: &str, turn: f64, at: (f64, f64, f64)) {
    deselect(h);
    press(h, "Edit Compass");
    h.run_steps(3);
    let r = scrolled_to_row(h, row);
    pause(h);
    click_at(h, r);
    h.run_steps(3);
    if turn != 0.0 {
        choose(h, "Along / about", "V (compass)");
        type_into(h, "Rotation increment", &format!("{}", turn.abs()));
        press(h, if turn > 0.0 { "Rotate +" } else { "Rotate -" });
        h.run_steps(3);
    }
    type_into(h, "Position X", &format!("{}", at.0));
    type_into(h, "Position Y", &format!("{}", at.1));
    type_into(h, "Position Z", &format!("{}", at.2));
    press(h, "Move to position");
    h.run_steps(3);
    press(h, "OK");
    h.run_steps(3);
    // The compass back to its corner, so it takes no later clicks.
    menu(h, "View", "Reset Compass");
    h.run_steps(3);
    let lang = kangal_core::i18n::Lang::En;
    if let Some(e) = h.state().session.error {
        issue(&format!(
            "Edit Compass on {row} | {} | workaround used | -",
            kangal_core::i18n::tr(lang, e)
        ));
    }
}

/// The bike: the saved parts put into a new product with Existing
/// Component, the frame fixed, the parts placed with the compass (typed
/// positions and turns) and the front wheel's axle made coincident with
/// the fork's dropout hole by a Coincidence Constraint.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn bicycle_08_product() {
    use super::harness_vice_product_tests::{existing, instances, update_all};
    let files = MemoryFiles::default();
    for name in [
        "Frame",
        "Fork",
        "Wheel",
        "Crankset",
        "Chain",
        "Saddle",
        "Handlebar",
    ] {
        let location = out_location(&format!("{name}.kpart"));
        let text = std::fs::read_to_string(&location)
            .unwrap_or_else(|e| panic!("{location}: run the part trials first ({e})"));
        files.files.borrow_mut().insert(location, text);
    }
    let mut h = bike_harness(&files);
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    let chosen: Vec<String> = PARTS
        .iter()
        .map(|p| out_location(&format!("{p}.kpart")))
        .collect();
    let chosen: Vec<&str> = chosen.iter().map(|s| s.as_str()).collect();
    existing(&mut h, &files, "Product1", &chosen);
    eprintln!("instances {:?}", instances(&h));
    shot(&mut h, "product_a_inserted");

    // The frame fixed.
    let at = scrolled_to_row(&mut h, "Frame (Frame.1)");
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);

    // Fork: turned to the head angle (its z along the steering axis),
    // its crown race at the head tube's bottom.
    compass_place(&mut h, "Fork (Fork.1)", -18.0, (445.0, 0.0, 455.0));
    let (rot, _) = placement(&h, "Fork.1");
    if rot[0][2] > 0.0 {
        issue("Edit Compass Rotate - about V turned the fork the other way | rotation sign | cosmetic | Rotate + twice");
        compass_place(&mut h, "Fork (Fork.1)", 36.0, (445.0, 0.0, 455.0));
    }
    let (rot, _) = placement(&h, "Fork.1");
    eprintln!("fork rotation {rot:?}");

    // The front axle: the fork's axle point turned with it.
    let (s, c) = ((-18f64).to_radians().sin(), (-18f64).to_radians().cos());
    let (ax, az) = FORK_AXLE;
    let front = (445.0 + ax * c + az * s, 0.0, 455.0 - ax * s + az * c);
    eprintln!("front axle {front:?}");
    compass_place(&mut h, "Wheel (Wheel.1)", 0.0, (REAR.0, 0.0, REAR.1));
    compass_place(
        &mut h,
        "Wheel (Wheel.2)",
        0.0,
        (front.0 + 15.0, 0.0, front.2 + 10.0),
    );
    compass_place(&mut h, "Crankset (Crankset.1)", 0.0, (0.0, 0.0, 0.0));
    compass_place(&mut h, "Chain (Chain.1)", 0.0, (0.0, 0.0, 0.0));
    // The saddle's clamp 180 up the seat tube from its top.
    let (us, uc) = (16.5f64.to_radians().sin(), 16.5f64.to_radians().cos());
    compass_place(
        &mut h,
        "Saddle (Saddle.1)",
        0.0,
        (-153.0 - 180.0 * us, 0.0, 518.0 + 180.0 * uc),
    );
    // The stem's clamp 200 up the steering axis from the head tube's bottom.
    let (dx, dz) = steering();
    compass_place(
        &mut h,
        "Handlebar (Handlebar.1)",
        0.0,
        (445.0 + 200.0 * dx, 0.0, 455.0 + 200.0 * dz),
    );
    view_shot(&mut h, "Left View", "product_b_placed_side");

    // The front wheel's axle into the fork's left dropout hole: a
    // Coincidence Constraint of the two cylinders, clicked in the view.
    // The axle is seen between the hub (|y| < 35) and the dropout; the
    // hole wall below the axle.
    let (ws, wc) = (0.0f64.sin(), 1.0);
    let _ = (ws, wc);
    let fwd = (front.0 + 15.0, front.2 + 10.0);
    let axle_pt = kangal_core::DVec3::new(fwd.0, -50.0, fwd.1 + 5.0);
    let hole_pt = kangal_core::DVec3::new(front.0, -65.0, front.2 - 5.0);
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        super::harness_vice_product_tests::constrain_in(
            &mut h,
            "Coincidence Constraint",
            axle_pt,
            hole_pt,
            true,
        );
    }));
    match made {
        Ok(()) => {
            press(&mut h, "OK");
            h.run_steps(5);
            update_all(&mut h);
            let (_, t) = placement(&h, "Wheel.2");
            eprintln!("front wheel after the constraint {t:?}");
            let off = ((t[0] - front.0).powi(2) + (t[2] - front.2).powi(2)).sqrt();
            if off > 0.01 {
                issue(&format!(
                    "Coincidence Constraint axle / dropout hole | the wheel is at {t:?}, the axle at {front:?} ({off:.3} off) | workaround used | Edit Compass to the axle"
                ));
                compass_place(&mut h, "Wheel (Wheel.2)", 0.0, front);
            }
        }
        Err(_) => {
            issue("Coincidence Constraint axle / dropout hole | the faces could not be clicked in the view (hidden or off screen) | workaround used | Edit Compass to the axle");
            if h.state().session.active_id().is_some() {
                key(&mut h, Key::Escape);
            }
            compass_place(&mut h, "Wheel (Wheel.2)", 0.0, front);
        }
    }

    view_shot(&mut h, "Left View", "08_bike_side");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "08_bike_iso");
    view_shot(&mut h, "Top View", "08_bike_top");
    view_shot(&mut h, "Back View", "08_bike_other_side");
    // Close-ups: the crank and chainring, the rear hub, the saddle.
    deselect(&mut h);
    press(&mut h, "Left View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    use kangal_core::DVec3;
    super::harness_vice_product_tests::zoom_on(
        &mut h,
        &[
            DVec3::new(-120.0, 0.0, -180.0),
            DVec3::new(120.0, 0.0, 180.0),
        ],
    );
    shot(&mut h, "09_closeup_chainring");
    press(&mut h, "Fit All In");
    pause(&mut h);
    super::harness_vice_product_tests::zoom_on(
        &mut h,
        &[DVec3::new(-480.0, 0.0, 0.0), DVec3::new(-330.0, 0.0, 140.0)],
    );
    shot(&mut h, "09_closeup_rear_hub");
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    super::harness_vice_product_tests::zoom_on(
        &mut h,
        &[
            DVec3::new(-360.0, -80.0, 650.0),
            DVec3::new(-60.0, 80.0, 780.0),
        ],
    );
    shot(&mut h, "09_closeup_saddle");

    // Save the product next to its parts.
    let location = out_location("Bicycle.kproduct");
    *files.save_as.borrow_mut() = Some(location.clone());
    menu(&mut h, "File", "Save As...");
    h.run_steps(10);
    let saved = files.files.borrow().clone();
    let text = saved
        .get(&location)
        .cloned()
        .unwrap_or_else(|| panic!("the product was not saved: {:?}", saved.keys()));
    std::fs::write(&location, text).expect("the product is written");
    eprintln!("saved {location}");
}
