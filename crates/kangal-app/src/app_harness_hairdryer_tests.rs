// SPDX-License-Identifier: AGPL-3.0-or-later
//! A styled, surfaced consumer product modelled in the window the way a person
//! models it. The housing is drawn with the surface tools (3D splines through
//! points, multi-sections surfaces with guides, a sweep, a fill, a blend,
//! extrude, intersection, split, join and healing), its nozzle styled with the
//! free-form tools (rebuild, control points, match surface), checked with the
//! analyses, closed into a solid and finished in Part Design (shell, draft,
//! variable fillet, slots on a curved face with a pattern, a button recess, a
//! cable gland with groove and thread). Later stages add a grip texture, split
//! the housing into two halves put into a product, and draw it.
//!
//! The tests are slow and write files, so they are ignored and need the
//! `trials` feature (they render). Run them one by one, in order:
//!
//! ```text
//! KANGAL_TRIAL_OUT=<folder> cargo test -p kangal-app --features trials \
//!     hairdryer -- --ignored --test-threads 1
//! ```
//!
//! A step the program cannot do yet is logged in `<out>/issues.md` with a
//! picture and the test goes round it, as a person would.
//!
//! Frame of reference: x along the barrel (rear at x = 0, nozzle forward),
//! z up, the handle hanging down at x = 60; the parting plane of the two
//! halves is the zx plane.

use super::harness_parts_tests::{
    choose, click3d, field_of_check, field_of_slot, key, key_mod, names, pause, type_into,
    type_keys, type_point, H,
};
use super::harness_vice_product_tests::scrolled_to_row;
use super::tests::{choose_workbench, click_at, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use kangal_core::DVec3;
use std::path::PathBuf;

// ---------------------------------------------------------------- output

/// Where the pictures and the saved files go.
fn out_dir() -> PathBuf {
    let dir = std::env::var_os("KANGAL_TRIAL_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/hairdryer-trial")
        });
    std::fs::create_dir_all(&dir).expect("the output folder");
    dir
}

/// The output folder as the app writes locations (forward slashes).
fn out_location(file: &str) -> String {
    let dir = out_dir().to_string_lossy().replace('\\', "/");
    format!("{dir}/{file}")
}

/// A window that renders (the 3D view through the GPU path), its files in
/// memory (`files`), written to disk by `save_part`.
fn dryer_harness(files: &MemoryFiles) -> H {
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
fn shot(h: &mut H, name: &str) {
    h.remove_cursor();
    h.run_steps(90);
    match h.render() {
        Ok(image) => {
            let path = out_dir().join(format!("{name}.png"));
            image.save(&path).expect("the picture is written");
            eprintln!("picture {}", path.display());
        }
        Err(e) => eprintln!("picture {name} not rendered: {e}"),
    }
}

/// Turns the view (a view button), fits all in and renders.
fn view_shot(h: &mut H, view: &str, name: &str) {
    deselect(h);
    press(h, view);
    pause(h);
    press(h, "Fit All In");
    pause(h);
    shot(h, name);
}

/// Appends a line to `<out>/issues.md` and prints it.
fn issue(text: &str) {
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

/// The part `name` saved by an earlier stage, read into `files` and opened
/// with File > Open.
fn open_part(h: &mut H, files: &MemoryFiles, name: &str) {
    let location = out_location(&format!("{name}.kpart"));
    let text = std::fs::read_to_string(&location)
        .unwrap_or_else(|e| panic!("{location}: run the earlier stage first ({e})"));
    files
        .files
        .borrow_mut()
        .insert(location.clone(), text.clone());
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some(location);
    menu(h, "File", "Open...");
    h.run_steps(30);
}

// ---------------------------------------------------------------- checks

/// The labels of the open dialog's rows (for the issue log).
fn dialog_rows(h: &H) -> String {
    let s = &h.state().session;
    let lang = kangal_core::i18n::Lang::En;
    s.dialog()
        .unwrap_or_default()
        .iter()
        .map(|f| kangal_core::i18n::tr(lang, f.key).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What went wrong in the build or the open dialog, if anything.
fn trouble(h: &H) -> Option<String> {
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

static ISSUE_PICTURE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// A picture for an issue, named in order.
fn issue_shot(h: &mut H) -> String {
    let n = ISSUE_PICTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pic = format!("issue_{}_{n:02}", std::process::id());
    shot(h, &pic);
    pic
}

/// Takes back what a failed step left: the dialog cancelled, a failed
/// feature undone.
fn take_back(h: &mut H) {
    if h.state().session.active_id().is_some() {
        key(h, Key::Escape);
        h.run_steps(5);
    }
    if h.state().session.active_id().is_some() {
        key(h, Key::Escape);
        h.run_steps(5);
    }
    if !h.state().session.cx.build.errors.is_empty() {
        key_mod(h, Modifiers::COMMAND, Key::Z);
        h.run_steps(5);
    }
}

/// After an OK: the build is clean and no dialog is open. If not, the trouble
/// is logged as an issue with `what`, a picture is taken and the dialog
/// cancelled; false is returned so the test can go round it.
fn ok_or_log(h: &mut H, what: &str, severity: &str, workaround: &str) -> bool {
    match trouble(h) {
        None => true,
        Some(t) => {
            let pic = issue_shot(h);
            issue(&format!(
                "{what} | {t} | {severity} | {workaround} (picture {pic}.png)"
            ));
            take_back(h);
            false
        }
    }
}

/// Runs the person's actions `f`; a missing button, row or box (a panic
/// of the harness helpers) or a failed result is logged as an issue and
/// taken back. Returns whether the step was made cleanly.
fn attempt(
    h: &mut H,
    what: &str,
    severity: &str,
    workaround: &str,
    f: impl FnOnce(&mut H),
) -> bool {
    let started = std::time::Instant::now();
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(h)));
    let secs = started.elapsed().as_secs_f64();
    if secs > 20.0 {
        issue(&format!(
            "{what} | slow step | took {secs:.1} s | cosmetic | waited"
        ));
    }
    eprintln!("step {what}: {secs:.1} s");
    match run {
        Ok(()) => ok_or_log(h, what, severity, workaround),
        Err(e) => {
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            // The harness's query panics carry the whole widget tree: the
            // first lines say what was looked for.
            let msg = msg
                .lines()
                .take(4)
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" ");
            let rows = dialog_rows(h);
            let pic = issue_shot(h);
            if let Some(t) = msg.strip_prefix("RESULT ") {
                issue(&format!(
                    "{what} | {t} | {severity} | {workaround} (picture {pic}.png)"
                ));
            } else {
                issue(&format!(
                    "{what} | could not be done in the window: {msg}; dialog rows [{rows}]; {} | {severity} | {workaround} (picture {pic}.png)",
                    trouble(h).unwrap_or_default()
                ));
            }
            take_back(h);
            false
        }
    }
}

/// The feature named `name`, if any.
fn feature(h: &H, name: &str) -> Option<kangal_core::doc::FeatureId> {
    h.state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .map(|f| f.id)
}

/// The area of the surface feature `name`.
fn area(h: &H, name: &str) -> Option<f64> {
    let s = &h.state().session;
    let shape = s.cx.build.shape(feature(h, name)?)?;
    Some(kangal_core::measure::sheet_properties(&shape.solid)?.area)
}

/// The volume of PartBody's solid and whether it is valid.
fn body_volume(h: &H) -> Option<(f64, bool)> {
    let s = &h.state().session;
    let body = s.cx.doc.main_body()?;
    let shape = s.cx.build.shape(body)?;
    let v = kangal_core::measure::solid_properties(&shape.solid)?.volume;
    Some((v, kangal_core::kernel::check_solid(&shape.solid).is_ok()))
}

// ---------------------------------------------------------------- actions

/// A click on the empty background of the 3D view: nothing is selected.
fn deselect(h: &mut H) {
    pause(h);
    key(h, Key::Escape);
    h.run_steps(2);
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
fn ctrl_click(h: &mut H, pos: egui::Pos2) {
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

/// Hides the rows whose names start with one of `prefixes` and are shown:
/// Ctrl+clicked in the tree, then Hide/Show.
fn hide_rows(h: &mut H, prefixes: &[&str]) {
    deselect(h);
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
        .filter(|n| prefixes.iter().any(|p| n.starts_with(p)))
        .collect();
    if rows.is_empty() {
        return;
    }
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

/// Hides the reference points, lines, planes and sketches.
fn hide_references(h: &mut H) {
    hide_rows(h, &["Point.", "Line.", "Plane.", "Sketch.", "Spline."]);
}

/// The name of the feature made last (the highest id).
fn newest(h: &H) -> String {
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

/// The feature an OK just made: the newest, when the build is clean and
/// the dialog closed. Otherwise the step stops here (a panic `attempt`
/// logs with what went wrong).
fn made(h: &H) -> String {
    if let Some(t) = trouble(h) {
        panic!("RESULT {t}");
    }
    newest(h)
}

/// Clicks the tree row `name`, scrolled into view first.
fn pick_row(h: &mut H, name: &str) {
    let at = scrolled_to_row(h, name);
    pause(h);
    click_at(h, at);
    h.run_steps(3);
}

/// Clicks the selection box of the dialog row `label`.
fn slot_box(h: &mut H, label: &str) {
    let at = field_of_slot(h, label);
    pause(h);
    click_at(h, at);
    h.run_steps(2);
}

/// Ticks the dialog's check box `label`.
fn tick(h: &mut H, label: &str) {
    let at = field_of_check(h, label);
    pause(h);
    click_at(h, at);
    h.run_steps(2);
}

/// Steps the ribbon's tabs with Ctrl+PageDown until the tab `tab` (an
/// i18n key such as `tab_freeform`) shows.
fn tab_to(h: &mut H, tab: &str) {
    for _ in 0..8 {
        if h.state().session.ribbon_tab() == Some(tab) {
            return;
        }
        key_mod(h, Modifiers::COMMAND, Key::PageDown);
        h.run_steps(2);
    }
    panic!("no ribbon tab {tab}: {:?}", h.state().session.ribbon_tabs());
}

/// Starts the tool `label` with nothing selected.
fn tool(h: &mut H, label: &str) {
    deselect(h);
    press(h, label);
    h.run_steps(3);
}

/// OK of the open dialog, and a moment for the update.
fn ok(h: &mut H) {
    press(h, "OK");
    h.run_steps(8);
}

/// Starts a sketch on the plane (tree row) `plane`.
fn sketch_on(h: &mut H, plane: &str) {
    tool(h, "Sketch");
    pick_row(h, plane);
    h.run_steps(60);
    if h.state().session.cx.workbench != kangal_core::workbench::WorkbenchId::Sketcher {
        // The row moved under the click (the tree scrolled): once more.
        pick_row(h, plane);
        h.run_steps(60);
    }
    assert_eq!(
        h.state().session.cx.workbench,
        kangal_core::workbench::WorkbenchId::Sketcher,
        "a sketch on {plane}"
    );
}

fn finish_sketch(h: &mut H) {
    press(h, "Finish Sketch");
    pause(h);
}

/// A circle centred at the sketch point (x, y), its radius typed.
fn circle(h: &mut H, x: f64, y: f64, r: f64) {
    press(h, "Circle");
    type_point(h, x, y);
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, &format!("{r}"));
    key(h, Key::Enter);
    key(h, Key::Escape);
}

/// A slot (Elongated Hole) from centre `a` to centre `b`, radius `r`.
fn slot(h: &mut H, a: (f64, f64), b: (f64, f64), r: f64) {
    press(h, "Elongated Hole");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, &format!("{r}"));
    key(h, Key::Enter);
    key(h, Key::Escape);
}

/// A closed polygon through `pts` typed into the value bar.
fn polygon(h: &mut H, pts: &[(f64, f64)]) {
    press(h, "Profile");
    for &(x, y) in pts.iter().chain(pts.first()) {
        type_point(h, x, y);
    }
    key(h, Key::Escape);
}

/// The sketch's axis from `a` to `b` (CREATE > Axis).
fn axis(h: &mut H, a: (f64, f64), b: (f64, f64)) {
    menu(h, "CREATE", "Axis");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
}

/// A reference point by coordinates (Point dialog).
fn point3(h: &mut H, p: (f64, f64, f64)) -> String {
    tool(h, "Point");
    type_into(h, "X", &format!("{}", p.0));
    type_into(h, "Y", &format!("{}", p.1));
    type_into(h, "Z", &format!("{}", p.2));
    ok(h);
    newest(h)
}

/// A plane offset `offset` from the plane `from`.
fn offset_plane(h: &mut H, from: &str, offset: f64) -> String {
    let before = newest(h);
    for round in 0..2 {
        tool(h, "Plane");
        pick_row(h, from);
        type_into(h, "Offset", &format!("{offset}"));
        ok(h);
        let made = newest(h);
        if made != before && made.starts_with("Plane") {
            return made;
        }
        // Seen once after a long pattern update: no plane, the dialog
        // still open. Cancelled and done again.
        eprintln!("offset plane round {round}: {:?}", trouble(h));
        if h.state().session.active_id().is_some() {
            press(h, "Cancel");
            h.run_steps(3);
        }
    }
    newest(h)
}

/// A 3D spline through the points `pts` (made first by coordinates).
fn spline_through(h: &mut H, pts: &[(f64, f64, f64)]) -> Option<String> {
    let rows: Vec<String> = pts.iter().map(|p| point3(h, *p)).collect();
    let mut name = None;
    attempt(
        h,
        &format!("Spline | through {} points by coordinates", rows.len()),
        "blocks the barrel guides",
        "multi-sections without guides",
        |h| {
            tool(h, "Spline");
            for r in &rows {
                pick_row(h, r);
            }
            ok(h);
            name = Some(made(h));
        },
    )
    .then_some(())?;
    name
}

/// Colours the feature or body `row` from its context menu.
fn colour(h: &mut H, row: &str, swatch: &str) {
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

// ------------------------------------------------------------- the skin

/// The barrel's stations: (x of the section plane, radius).
const BARREL: [(f64, f64); 3] = [(0.0, 38.0), (80.0, 42.0), (170.0, 34.0)];
/// The guide crowns through the stations (top; the bottom is its mirror).
const CROWN: [(f64, f64); 5] = [
    (0.0, 38.0),
    (40.0, 41.5),
    (80.0, 42.0),
    (125.0, 39.5),
    (170.0, 34.0),
];
/// The nozzle: a round start 8 mm in front of the barrel (Match Surface
/// closes the gap), a flat mouth (a slot 68 x 20) at x = 215.
const MOUTH_X: f64 = 215.0;
/// The handle: its top section (a slot 40 x 28 about x = 60) at z = -62,
/// its guide down and slightly forward.
const HANDLE_TOP: f64 = -62.0;
const HANDLE_GUIDE: [(f64, f64, f64); 3] =
    [(60.0, 0.0, -62.0), (63.0, 0.0, -120.0), (70.0, 0.0, -185.0)];

/// The skin of the housing, in surfaces: barrel, nozzle (styled with the
/// free-form tools), rear cap, handle and the blend between handle and
/// barrel; analysed, joined, and closed into a solid. Saved as
/// HousingSkin.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn hairdryer_01_skin() {
    let files = MemoryFiles::default();
    let _ = std::fs::write(
        out_dir().join("issues.md"),
        concat!(
            "# Hair dryer trial issues\n\n",
            "command | input | error or wrong result | severity | workaround\n\n",
            "Blend | circle rim to a slot rim (point continuity) | the cubic fit never converged (0.0037 mm): the slot's tangent joints were not cut | blocks (fixed in the kernel: a patch between every two joints) | -\n",
            "Join / Healing | loft and Fill sharing a round rim | gap of about 1e-6 mm refused, the message read 0.000001 mm; Healing skips closed edges and sent the user back to Healing | blocks | separate Close Surface per piece (the gap and Healing message are fixed; healing closed edges is not)\n",
            "Close Surface + Add | pieces that share a round rim exactly | booleans of 4-5 minutes, then failed | blocks | barrel and handle only (kernel boolean, not changed here)\n",
            "Pad | slot r14 whose side lies on the swept handle face | where these faces meet could not be decided reliably | workaround | a smaller joint slot (kernel boolean, not changed here)\n",
            "Rebuild / Control Points | the 4-face slot-ended nozzle loft | Select one curve or one face | not a bug (the tool works on one face) | freeform on the one-face rear cap\n\n",
        ),
    );
    let mut h = dryer_harness(&files);
    choose_workbench(&mut h, "wb_generative_shape_design");

    // Barrel sections: circles on the yz plane and on planes offset from it.
    let mut sections = Vec::new();
    for (x, r) in BARREL {
        let plane = if x == 0.0 {
            "yz plane".to_string()
        } else {
            offset_plane(&mut h, "yz plane", x)
        };
        sketch_on(&mut h, &plane);
        circle(&mut h, 0.0, 0.0, r);
        finish_sketch(&mut h);
        sections.push(newest(&h));
    }
    eprintln!("barrel sections {sections:?}");

    // Guides: 3D splines through points on the crown and the belly.
    let top: Vec<(f64, f64, f64)> = CROWN.iter().map(|&(x, z)| (x, 0.0, z)).collect();
    let belly: Vec<(f64, f64, f64)> = CROWN.iter().map(|&(x, z)| (x, 0.0, -z)).collect();
    let g1 = spline_through(&mut h, &top);
    let g2 = spline_through(&mut h, &belly);
    shot(&mut h, "01a_barrel_wireframe");

    // The barrel: Multi-sections Surface through the three circles along
    // the two guides.
    let mut barrel = None;
    attempt(
        &mut h,
        "Multi-sections Surface | 3 circle sections + 2 spline guides (barrel)",
        "blocks the barrel",
        "sections only",
        |h| {
            tool(h, "Multi-sections Surface");
            for s in &sections {
                pick_row(h, s);
            }
            if let (Some(a), Some(b)) = (&g1, &g2) {
                slot_box(h, "Guides");
                pick_row(h, a);
                pick_row(h, b);
            }
            ok(h);
            barrel = Some(made(h));
        },
    );
    if barrel.is_none() {
        attempt(
            &mut h,
            "Multi-sections Surface | 3 circle sections, no guides (barrel)",
            "blocks the barrel",
            "none",
            |h| {
                tool(h, "Multi-sections Surface");
                for s in &sections {
                    pick_row(h, s);
                }
                ok(h);
                barrel = Some(made(h));
            },
        );
    }
    let barrel = barrel.expect("a barrel");
    eprintln!("barrel {barrel}: area {:?}", area(&h, &barrel));

    // Rear cap: Fill of the rear circle, domed through a passing point.
    let dome = point3(&mut h, (-12.0, 0.0, 0.0));
    let mut cap = None;
    attempt(
        &mut h,
        "Fill | rear circle boundary + passing point (rear cap dome)",
        "workaround",
        "flat Fill",
        |h| {
            tool(h, "Fill");
            pick_row(h, &sections[0]);
            slot_box(h, "Passing points and curves");
            pick_row(h, &dome);
            ok(h);
            cap = Some(made(h));
        },
    );
    if cap.is_none() {
        attempt(
            &mut h,
            "Fill | rear circle boundary (flat cap)",
            "blocks the cap",
            "Close Surface caps it",
            |h| {
                tool(h, "Fill");
                pick_row(h, &sections[0]);
                ok(h);
                cap = Some(made(h));
            },
        );
    }
    shot(&mut h, "01b_barrel_and_cap");

    // Nozzle: from the barrel's front section (shared, so the two meet exactly)
    // to a flat mouth. The sketches are picked in the tree.
    let mouth = offset_plane(&mut h, "yz plane", MOUTH_X);
    sketch_on(&mut h, &mouth);
    slot(&mut h, (-24.0, 0.0), (24.0, 0.0), 10.0);
    finish_sketch(&mut h);
    let s_mouth = newest(&h);
    let mut nozzle = None;
    attempt(
        &mut h,
        "Multi-sections Surface | barrel front circle R34 to a slot 68 x 20 (nozzle)",
        "blocks the nozzle",
        "Close Surface caps the barrel front",
        |h| {
            tool(h, "Multi-sections Surface");
            pick_row(h, &sections[sections.len() - 1]);
            pick_row(h, &s_mouth);
            ok(h);
            nozzle = Some(made(h));
        },
    );

    // Free-form styling of the rear cap (one face; the nozzle has one face
    // per slot segment, which Rebuild refuses): Rebuild to a
    // light net, push its centre out with Control Points, Match Surface
    // onto the barrel's rear edge.
    let styled = nozzle.clone();
    let mut styled_cap = cap.clone();
    if let Some(n) = cap.clone() {
        let mut rebuilt = None;
        attempt(
            &mut h,
            "Rebuild | rear cap Fill, 6 x 6 points degree 3",
            "workaround",
            "cap left as filled",
            |h| {
                choose_workbench(h, "wb_part_design");
                tab_to(h, "tab_freeform");
                tool(h, "Rebuild");
                pick_row(h, &n);
                type_into(h, "Control points U", "6");
                type_into(h, "Control points V", "6");
                ok(h);
                rebuilt = Some(made(h));
            },
        );
        if let Some(r) = rebuilt.clone() {
            styled_cap = Some(r.clone());
            view_shot(&mut h, "Isometric View", "01c_cap_rebuilt");
            attempt(
                &mut h,
                "Control Points | rebuilt cap, point U3 V3 moved 6 along the normal, Bell law, reach 2",
                "cosmetic",
                "cap unstyled",
                |h| {
                    tool(h, "Control Points");
                    pick_row(h, &r);
                    h.run_steps(5);
                    type_into(h, "Point U", "3");
                    type_into(h, "Point V", "3");
                    choose(h, "Law", "Bell");
                    type_into(h, "Reach (points)", "2");
                    type_into(h, "Distance", "6");
                    shot(h, "01d_control_points_net");
                    ok(h);
                    styled_cap = Some(made(h));
                },
            );
            // Match Surface: the cap's rim onto the barrel's rear edge,
            // tangent. Picked in the view, seen from the side.
            attempt(
                &mut h,
                "Match Surface | styled cap rim onto the barrel's rear edge (x 0), G1",
                "workaround",
                "cap meets the barrel by position only",
                |h| {
                    // The rear section's sketch circle and the cap's
                    // earlier states lie on the same rim: hidden, so the
                    // click finds the styled cap's edge.
                    hide_references(h);
                    hide_rows(h, &["Fill.", "Rebuild."]);
                    tool(h, "Match Surface");
                    press(h, "Right View");
                    pause(h);
                    click3d(h, DVec3::new(0.0, 0.0, BARREL[0].1));
                    slot_box(h, "Target");
                    click3d(h, DVec3::new(0.0, 0.0, -BARREL[0].1));
                    choose(h, "Continuity", "G1 Tangent");
                    shot(h, "01e_match_surface");
                    ok(h);
                    styled_cap = Some(made(h));
                },
            );
        }
        choose_workbench(&mut h, "wb_generative_shape_design");
    }
    eprintln!("styled cap {styled_cap:?}");

    // Connect: Connect Curve between the barrel crown and the handle
    // guide; tried by its name.
    attempt(
        &mut h,
        "Connect Curve | surface design wireframe",
        "workaround",
        "a spline through points instead",
        |h| {
            tool(h, "Connect Curve");
        },
    );

    // Handle: a slot section on a plane under the barrel, swept along a
    // 3D spline.
    let ht = offset_plane(&mut h, "xy plane", HANDLE_TOP);
    sketch_on(&mut h, &ht);
    slot(&mut h, (54.0, 0.0), (66.0, 0.0), 14.0);
    finish_sketch(&mut h);
    let s_handle = newest(&h);
    let hguide = spline_through(&mut h, &HANDLE_GUIDE);
    let mut handle = None;
    if let Some(g) = hguide.clone() {
        attempt(
            &mut h,
            "Sweep | explicit, slot 40 x 28 along a 3D spline (handle)",
            "blocks the handle",
            "none",
            |h| {
                tool(h, "Sweep");
                pick_row(h, &s_handle);
                slot_box(h, "Guide curve 1");
                pick_row(h, &g);
                ok(h);
                handle = Some(made(h));
            },
        );
    }
    shot(&mut h, "01f_handle_swept");

    // The joint: the handle's slot on the xy plane extruded down through the
    // barrel's belly; its Intersection with the barrel is the opening, and
    // Split takes the patch out of the barrel.
    sketch_on(&mut h, "xy plane");
    slot(&mut h, (55.0, 0.0), (65.0, 0.0), 12.0);
    finish_sketch(&mut h);
    let s_joint = newest(&h);
    let mut cutter = None;
    attempt(
        &mut h,
        "Extrude | slot on xy, Limit 1 = 5, Limit 2 = 60 (joint cutter)",
        "blocks the joint",
        "none",
        |h| {
            tool(h, "Extrude");
            pick_row(h, &s_joint);
            type_into(h, "Limit 1", "5");
            type_into(h, "Limit 2", "60");
            ok(h);
            cutter = Some(made(h));
        },
    );
    let mut opening = None;
    let mut cut_barrel = None;
    if let Some(c) = cutter.clone() {
        attempt(
            &mut h,
            "Intersection | barrel x joint cutter (opening curve)",
            "blocks the blend",
            "none",
            |h| {
                tool(h, "Intersection");
                pick_row(h, &barrel);
                pick_row(h, &c);
                ok(h);
                opening = Some(made(h));
            },
        );
        attempt(
            &mut h,
            "Split | barrel by the joint cutter (opening in the belly)",
            "blocks the blend",
            "none",
            |h| {
                tool(h, "Split");
                pick_row(h, &barrel);
                slot_box(h, "Cutting elements");
                pick_row(h, &c);
                ok(h);
                cut_barrel = Some(made(h));
            },
        );
        // The kept side must be the barrel, not the patch.
        if let (Some(cb), Some(full)) = (cut_barrel.clone(), area(&h, &barrel)) {
            let a = area(&h, &cb).unwrap_or(0.0);
            eprintln!("split {cb}: {a} of {full}");
            if a < 0.5 * full {
                issue(&format!(
                    "Split | barrel by a closed tube | the default side kept is the patch inside the tube ({a:.0} of {full:.0} mm2); the usual rule keeps the side the arrow shows | not a bug | Other side"
                ));
                key_mod(&mut h, Modifiers::COMMAND, Key::Z);
                h.run_steps(5);
                cut_barrel = None;
                attempt(
                    &mut h,
                    "Split | barrel by the joint cutter, Other side",
                    "blocks the blend",
                    "none",
                    |h| {
                        tool(h, "Split");
                        pick_row(h, &barrel);
                        slot_box(h, "Cutting elements");
                        pick_row(h, &c);
                        press(h, "Other side");
                        ok(h);
                        cut_barrel = Some(made(h));
                    },
                );
            }
        }
    }
    let mut blend = None;
    if let (Some(o), Some(cb), Some(hd)) = (opening.clone(), cut_barrel.clone(), handle.clone()) {
        attempt(
            &mut h,
            "Blend | the split barrel's opening edge (support split barrel) to the handle's top edge (support sweep), tangency both",
            "blocks the joint",
            "Point continuity",
            |h| {
                // The curves as the edges of the supports (the opening of
                // the split barrel, the top of the handle), clicked in the
                // view with the cutter and the sketches hidden.
                hide_rows(h, &["Extrude.", "Intersect.", "Sketch."]);
                let opening_edge = on_edge_of(h, &cb, DVec3::new(60.0, 14.0, -40.0));
                let top_edge = on_edge_of(h, &hd, DVec3::new(60.0, 14.0, HANDLE_TOP));
                tool(h, "Blend");
                click_seen(h, opening_edge);
                slot_box(h, "First support");
                pick_row(h, &cb);
                slot_box(h, "Second curve");
                click_seen(h, top_edge);
                slot_box(h, "Second support");
                pick_row(h, &hd);
                eprintln!("blend rows {}", dialog_rows(h));
                ok(h);
                blend = Some(made(h));
            },
        );
        if blend.is_none() {
            attempt(
                &mut h,
                "Blend | opening (support the whole barrel, which the intersection was made on) to the handle top (support sweep), tangency both",
                "blocks the joint",
                "Point continuity",
                |h| {
                    tool(h, "Blend");
                    pick_row(h, &o);
                    slot_box(h, "First support");
                    pick_row(h, &barrel);
                    slot_box(h, "Second curve");
                    pick_row(h, &s_handle);
                    slot_box(h, "Second support");
                    pick_row(h, &hd);
                    ok(h);
                    blend = Some(made(h));
                },
            );
        }
        if blend.is_none() {
            attempt(
                &mut h,
                "Blend | opening to the handle top, no supports (point continuity)",
                "blocks the joint",
                "none",
                |h| {
                    tool(h, "Blend");
                    pick_row(h, &o);
                    slot_box(h, "Second curve");
                    pick_row(h, &s_handle);
                    ok(h);
                    blend = Some(made(h));
                },
            );
        }
    }
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "01g_surfaces_iso");

    // Analyses of the open skin.
    if let (Some(cb), Some(b)) = (cut_barrel.clone(), blend.clone()) {
        attempt(
            &mut h,
            "Connect Checker | split barrel + blend, max gap 0.5",
            "cosmetic",
            "none",
            |h| {
                tool(h, "Connect Checker");
                pick_row(h, &cb);
                pick_row(h, &b);
                type_into(h, "Maximum gap", "0.5");
                h.run_steps(10);
                shot(h, "01h_connect_checker");
                eprintln!("connect checker rows {}", dialog_rows(h));
                press(h, "Cancel");
                h.run_steps(3);
            },
        );
    }
    attempt(
        &mut h,
        "Curvature Analysis | barrel, Gaussian",
        "cosmetic",
        "none",
        |h| {
            tool(h, "Curvature Analysis");
            pick_row(h, &barrel);
            h.run_steps(10);
            shot(h, "01i_curvature_barrel");
            press(h, "Cancel");
            h.run_steps(3);
        },
    );
    if let Some(g) = hguide.clone() {
        attempt(
            &mut h,
            "Curvature Analysis | handle guide spline (porcupine comb)",
            "cosmetic",
            "none",
            |h| {
                tool(h, "Curvature Analysis");
                pick_row(h, &g);
                h.run_steps(10);
                press(h, "Front View");
                pause(h);
                press(h, "Fit All In");
                shot(h, "01j_porcupine_handle_guide");
                press(h, "Cancel");
                h.run_steps(3);
            },
        );
    }

    // Join of all the pieces; Healing when Join finds gaps.
    let mut pieces: Vec<String> = Vec::new();
    pieces.extend(cut_barrel.clone().or(Some(barrel.clone())));
    pieces.extend(styled_cap.clone());
    pieces.extend(styled.clone());
    pieces.extend(blend.clone());
    pieces.extend(handle.clone());
    let mut skin = None;
    let joined = attempt(
        &mut h,
        &format!("Join | {pieces:?}"),
        "workaround",
        "Healing",
        |h| {
            tool(h, "Join");
            for p in &pieces {
                pick_row(h, p);
            }
            ok(h);
            skin = Some(made(h));
        },
    );
    let mut joined = joined;
    if !joined && styled_cap != cap {
        // The styled cap's rim is the Rebuild's fit of the barrel's edge:
        // the plain Fill instead.
        let plain: Vec<String> = pieces
            .iter()
            .map(|p| {
                if Some(p) == styled_cap.as_ref() {
                    cap.clone().unwrap_or_else(|| p.clone())
                } else {
                    p.clone()
                }
            })
            .collect();
        joined = attempt(
            &mut h,
            &format!("Join | {plain:?} (the plain rear cap)"),
            "workaround",
            "Healing",
            |h| {
                tool(h, "Join");
                for p in &plain {
                    pick_row(h, p);
                }
                ok(h);
                skin = Some(made(h));
            },
        );
    }
    if !joined {
        attempt(
            &mut h,
            &format!("Healing | {pieces:?}, merging distance 0.1"),
            "blocks the solid",
            "Close Surface of the barrel alone",
            |h| {
                tool(h, "Healing");
                for p in &pieces {
                    pick_row(h, p);
                }
                type_into(h, "Merging distance", "0.1");
                ok(h);
                skin = Some(made(h));
            },
        );
    }
    eprintln!("skin {skin:?}");

    // Offset of the skin 2 inside: the inner wall a moulder checks.
    if let Some(s) = skin.clone() {
        attempt(
            &mut h,
            "Offset | skin 2 mm, reversed (inner wall)",
            "cosmetic",
            "Shell makes the wall",
            |h| {
                tool(h, "Offset");
                pick_row(h, &s);
                type_into(h, "Offset", "2");
                tick(h, "Reverse direction");
                ok(h);
            },
        );
        // Draft analysis about the parting direction (y, the zx plane's
        // normal), 1 degree.
        attempt(
            &mut h,
            "Draft Analysis | skin, pulling direction zx plane, 1 deg",
            "cosmetic",
            "none",
            |h| {
                tool(h, "Draft Analysis");
                pick_row(h, &s);
                slot_box(h, "Pulling direction");
                pick_row(h, "zx plane");
                type_into(h, "Draft angle", "1");
                h.run_steps(10);
                press(h, "Isometric View");
                pause(h);
                press(h, "Fit All In");
                shot(h, "01k_draft_analysis");
                press(h, "Cancel");
                h.run_steps(3);
            },
        );
    }

    // Into a solid: Close Surface (Part Design, SOLID tab).
    choose_workbench(&mut h, "wb_part_design");
    let closed = match skin.clone() {
        Some(s) => attempt(
            &mut h,
            &format!("Close Surface | {s} (openings: nozzle mouth, handle bottom)"),
            "blocks the solid",
            "Close Surface of the barrel",
            |h| {
                tab_to(h, "tab_solid");
                tool(h, "Close Surface");
                pick_row(h, &s);
                ok(h);
            },
        ),
        None => false,
    };
    if !closed {
        // The skin is not one closed shell: the solid is built of its
        // pieces instead. The barrel with its rear cap first.
        // Barrel, plain rear cap and nozzle joined (they share their rims
        // exactly: the cap and the nozzle were made on the barrel's edges);
        // else barrel and cap; else the barrel alone.
        let mut shell = None;
        let mut sets: Vec<Vec<String>> = Vec::new();
        if let (Some(c), Some(n)) = (cap.clone(), styled.clone()) {
            sets.push(vec![barrel.clone(), c, n]);
        }
        if let Some(c) = cap.clone() {
            sets.push(vec![barrel.clone(), c]);
        }
        choose_workbench(&mut h, "wb_generative_shape_design");
        for set in sets {
            if shell.is_some() {
                break;
            }
            attempt(
                &mut h,
                &format!("Join | {set:?} (barrel, rear cap, nozzle)"),
                "workaround",
                "fewer pieces",
                |h| {
                    tool(h, "Join");
                    for p in &set {
                        pick_row(h, p);
                    }
                    ok(h);
                    shell = Some(made(h));
                },
            );
        }
        choose_workbench(&mut h, "wb_part_design");
        let shell = shell.unwrap_or_else(|| barrel.clone());
        attempt(
            &mut h,
            &format!("Close Surface | {shell} (barrel)"),
            "blocks the solid",
            "none",
            |h| {
                tab_to(h, "tab_solid");
                tool(h, "Close Surface");
                pick_row(h, &shell);
                ok(h);
                made(h);
            },
        );
        // The styled cap and the nozzle are left out: closed on their own, each
        // shares a rim with the closed barrel, and the union is refused ("where
        // these faces meet could not be decided reliably", "a wall of no
        // thickness").
        if let Some(hd) = handle.clone() {
            attempt(
                &mut h,
                &format!("Close Surface | {hd} (handle)"),
                "workaround",
                "no handle",
                |h| {
                    tool(h, "Close Surface");
                    pick_row(h, &hd);
                    ok(h);
                    made(h);
                },
            );
        }
        // The joint the blend should have made: the joint slot padded
        // down through the barrel's belly into the handle's top.
        attempt(
            &mut h,
            &format!("Pad | {s_joint} 75 reversed (joint instead of the blend)"),
            "workaround",
            "none",
            |h| {
                pick_row(h, &s_joint);
                press(h, "Pad");
                type_into(h, "Length", "75");
                press(h, "Reverse direction");
                ok(h);
                made(h);
            },
        );
    }
    eprintln!("solid {:?}", body_volume(&h));
    eprintln!("features {:?}", names(&h));
    hide_rows(
        &mut h,
        &[
            "Point.",
            "Line.",
            "Plane.",
            "Sketch.",
            "Spline.",
            "Offset.",
            "Extrude.",
            "Intersect.",
        ],
    );
    view_shot(&mut h, "Isometric View", "01_skin_iso");
    view_shot(&mut h, "Right View", "01_skin_side");
    view_shot(&mut h, "Front View", "01_skin_front");
    menu(&mut h, "View", "Zebra");
    view_shot(&mut h, "Isometric View", "01l_zebra");
    menu(&mut h, "View", "Zebra");
    save_part(&mut h, &files, "HousingSkin");
}

// ------------------------------------------------------------- the solid

/// Turns the view until the model point `p` is seen (not behind the part)
/// and clicks it, then back to the isometric view.
fn click_seen(h: &mut H, p: DVec3) {
    for view in [
        "Isometric View",
        "Front View",
        "Back View",
        "Top View",
        "Bottom View",
        "Left View",
        "Right View",
    ] {
        press(h, view);
        pause(h);
        press(h, "Fit All In");
        pause(h);
        let seen = !h.state().viewport.is_hidden(&h.state().session, p);
        let on = h
            .state()
            .viewport
            .rect()
            .contains(super::harness_parts_tests::screen(h, p));
        if seen && on {
            click3d(h, p);
            return;
        }
    }
    panic!("{p} is not seen from any standard view");
}

/// The point of the part's edges nearest `near` (where a person sees the
/// edge they mean to click).
fn on_edge(h: &H, near: DVec3) -> DVec3 {
    let s = &h.state().session;
    let body = s.cx.doc.main_body().expect("a body");
    let shape = s.cx.build.shape(body).expect("a solid");
    let mut best = (f64::INFINITY, near);
    for e in &shape.solid.edges {
        for k in 1..64 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 64.0);
            let d = p.distance(near);
            if d < best.0 {
                best = (d, p);
            }
        }
    }
    best.1
}

/// The point of the edges of the feature `name` nearest `near`.
fn on_edge_of(h: &H, name: &str, near: DVec3) -> DVec3 {
    let s = &h.state().session;
    let shape =
        s.cx.build
            .shape(feature(h, name).expect("the feature"))
            .expect("its shape");
    let mut best = (f64::INFINITY, near);
    for e in &shape.solid.edges {
        for k in 1..64 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 64.0);
            let d = p.distance(near);
            if d < best.0 {
                best = (d, p);
            }
        }
    }
    best.1
}

/// The point of the part's faces (their surfaces) nearest `near`.
fn on_face(h: &H, near: DVec3) -> DVec3 {
    let s = &h.state().session;
    let body = s.cx.doc.main_body().expect("a body");
    let shape = s.cx.build.shape(body).expect("a solid");
    let mut best = (f64::INFINITY, near);
    for f in &shape.solid.faces {
        let p = f.surface.eval(f.surface.project(near));
        let d = p.distance(near);
        if d < best.0 {
            best = (d, p);
        }
    }
    best.1
}

/// A plane offset from `from`, made in this document (its name returned).
fn plane_at(h: &mut H, from: &str, offset: f64) -> String {
    offset_plane(h, from, offset)
}

/// Pocket of the sketch just finished, `length` typed; `reverse` presses
/// Reverse direction.
fn pocket(h: &mut H, length: f64, reverse: bool) {
    press(h, "Pocket");
    type_into(h, "Length", &format!("{length}"));
    if reverse {
        press(h, "Reverse direction");
    }
    ok(h);
}

/// A circular pattern of the feature made last, `count` in a complete
/// crown about the reference line `axis_row`.
fn crown(h: &mut H, count: u32, axis_row: &str) {
    press(h, "Circular Pattern");
    h.run_steps(3);
    choose(h, "Parameters", "Complete crown");
    type_into(h, "Instance(s)", &format!("{count}"));
    slot_box(h, "Reference element");
    pick_row(h, axis_row);
    ok(h);
}

/// The housing finished as a solid part: Shell 2 with the nozzle mouth
/// open, Draft on the handle, Variable Radius Fillet on the joint, air
/// inlet slots on the barrel's crown patterned round it, a perforated rear
/// grille, a button recess on the handle, and the cable gland (boss,
/// bore, groove, thread). Saved as Housing.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn hairdryer_02_housing() {
    let files = MemoryFiles::default();
    let mut h = dryer_harness(&files);
    open_part(&mut h, &files, "HousingSkin");
    choose_workbench(&mut h, "wb_part_design");
    let v0 = body_volume(&h);
    eprintln!("opened skin solid {v0:?}");
    assert!(v0.is_some(), "HousingSkin has a solid");

    // The barrel's axis, for patterns and the gland.
    let a = point3(&mut h, (-20.0, 0.0, 0.0));
    let b = point3(&mut h, (240.0, 0.0, 0.0));
    tool(&mut h, "Line");
    pick_row(&mut h, &a);
    pick_row(&mut h, &b);
    ok(&mut h);
    let barrel_axis = newest(&h);

    // Draft on the handle's sides, 2 degrees, neutral the handle's top
    // plane, before the shell (as a moulder drafts the outside).
    let neutral = plane_at(&mut h, "xy plane", HANDLE_TOP);
    attempt(
        &mut h,
        "Draft Angle | 2 deg on the handle's two swept side faces, neutral plane z = -62",
        "workaround",
        "handle left without draft",
        |h| {
            tool(h, "Draft Angle");
            type_into(h, "Angle", "2");
            let a = on_face(h, DVec3::new(62.0, 14.0, -100.0));
            let b = on_face(h, DVec3::new(62.0, -14.0, -100.0));
            slot_box(h, "Face(s) to draft");
            press(h, "Right View");
            pause(h);
            click3d(h, a);
            press(h, "Left View");
            pause(h);
            click3d(h, b);
            press(h, "Isometric View");
            eprintln!(
                "draft faces at {a} {b}: selection {:?}",
                h.state().session.cx.selection
            );
            slot_box(h, "Neutral element");
            pick_row(h, &neutral);
            ok(h);
        },
    );

    // Variable Radius Fillet on the joint of barrel and blend: R4 at the
    // ends, R8 at a point on the front of the joint.
    attempt(
        &mut h,
        "Variable Radius Fillet | barrel / blend joint edge, R4, R8 at the front point",
        "workaround",
        "joint left as blended",
        |h| {
            tool(h, "Variable Radius Fillet");
            let e = on_edge(h, DVec3::new(60.0, 14.0, -40.0));
            eprintln!("fillet edge at {e}");
            click_seen(h, e);
            type_into(h, "Radius", "4");
            slot_box(h, "Points");
            click_seen(h, e);
            ok(h);
        },
    );
    shot(&mut h, "02a_draft_fillet");

    // Shell 2 inside, the nozzle mouth open.
    attempt(
        &mut h,
        "Shell | 2 mm inside, nozzle mouth face removed",
        "blocks the wall",
        "solid housing",
        |h| {
            tool(h, "Shell");
            let m = on_face(h, DVec3::new(MOUTH_X, 0.0, 0.0));
            click_seen(h, m);
            type_into(h, "Default inside thickness", "2");
            ok(h);
        },
    );
    eprintln!("after shell {:?}", body_volume(&h));
    view_shot(&mut h, "Right View", "02b_shell_mouth");

    // Air inlet slots on the crown: a slot on a plane above the barrel,
    // pocketed down through the top wall, then twelve round the axis.
    let above = plane_at(&mut h, "xy plane", 60.0);
    let slotted = attempt(
        &mut h,
        "Pocket | slot 24 x 6 from a plane 60 above, 24 deep through the barrel's crown",
        "workaround",
        "no inlet slots",
        |h| {
            sketch_on(h, &above);
            slot(h, (10.0, 0.0), (28.0, 0.0), 3.0);
            finish_sketch(h);
            pocket(h, 24.0, false);
        },
    );
    if slotted {
        attempt(
            &mut h,
            "Circular Pattern | inlet slot, 12 complete crown about the barrel axis (on the curved barrel)",
            "workaround",
            "one slot",
            |h| crown(h, 12, &barrel_axis),
        );
    }
    view_shot(&mut h, "Isometric View", "02c_inlet_slots");

    // Rear grille: a hole Ø6 at radius 16 on a plane behind the cap,
    // pocketed forward through the dome, a crown of 8, and a centre hole.
    let behind = plane_at(&mut h, "yz plane", -30.0);
    let holed = attempt(
        &mut h,
        "Pocket | Ø6 at r 16 from a plane 30 behind, 33 deep through the rear dome",
        "workaround",
        "no grille",
        |h| {
            sketch_on(h, &behind);
            circle(h, 0.0, 16.0, 3.0);
            finish_sketch(h);
            pocket(h, 33.0, false);
        },
    );
    if holed {
        attempt(
            &mut h,
            "Circular Pattern | grille hole, 8 complete crown about the barrel axis",
            "workaround",
            "one hole",
            |h| crown(h, 8, &barrel_axis),
        );
    }

    // Button recess on the handle's front: a slot on a plane at x = 100,
    // pocketed back 19 (about 1 mm into the 2 mm wall).
    let front = plane_at(&mut h, "yz plane", 100.0);
    attempt(
        &mut h,
        "Pocket | button recess slot 12 x 37 on the handle front, 19 from x = 100",
        "workaround",
        "no recess",
        |h| {
            sketch_on(h, &front);
            slot(h, (0.0, -82.0), (0.0, -107.0), 6.0);
            finish_sketch(h);
            pocket(h, 19.0, false);
        },
    );
    view_shot(&mut h, "Front View", "02d_button_recess");

    // Cable gland: a boss Ø16 (Shaft about a vertical axis at x = 70) out
    // of the handle's bottom, a bore Ø8, a groove ring, and a thread.
    attempt(
        &mut h,
        "Shaft | gland boss Ø16, z -180 to -200, axis vertical at x 70",
        "workaround",
        "no gland",
        |h| {
            // On the zx plane the sketch's first coordinate is x, the
            // second z.
            sketch_on(h, "zx plane");
            polygon(
                h,
                &[
                    (70.0, -180.0),
                    (70.0, -200.0),
                    (78.0, -200.0),
                    (78.0, -180.0),
                ],
            );
            axis(h, (70.0, -170.0), (70.0, -210.0));
            finish_sketch(h);
            press(h, "Shaft");
            ok(h);
        },
    );
    attempt(
        &mut h,
        "Groove | ring 2 x 1 round the gland boss at z -190",
        "workaround",
        "no groove",
        |h| {
            sketch_on(h, "zx plane");
            polygon(
                h,
                &[
                    (77.0, -189.0),
                    (77.0, -191.0),
                    (79.0, -191.0),
                    (79.0, -189.0),
                ],
            );
            axis(h, (70.0, -170.0), (70.0, -210.0));
            finish_sketch(h);
            press(h, "Groove");
            ok(h);
        },
    );
    let bottom = plane_at(&mut h, "xy plane", -200.0);
    attempt(
        &mut h,
        "Pocket | gland bore Ø8 up 30 from z -200",
        "workaround",
        "solid gland",
        |h| {
            sketch_on(h, &bottom);
            circle(h, 70.0, 0.0, 4.0);
            finish_sketch(h);
            pocket(h, 30.0, true);
        },
    );
    attempt(
        &mut h,
        "Thread/Tap | gland boss below the groove, limit the boss bottom, M16 6 deep",
        "cosmetic",
        "no thread",
        |h| {
            tool(h, "Thread/Tap");
            let side = on_face(h, DVec3::new(78.0, 0.0, -196.0));
            let end = on_face(h, DVec3::new(76.0, 0.0, -200.0));
            click_seen(h, side);
            slot_box(h, "Limit Face");
            click_seen(h, end);
            type_into(h, "Thread Depth", "6");
            ok(h);
        },
    );
    eprintln!("housing {:?}", body_volume(&h));
    eprintln!("features {:?}", names(&h));
    if let Some((_, valid)) = body_volume(&h) {
        if !valid {
            issue("Housing | the final solid fails check_solid | wrong result | blocks | -");
        }
    }

    // Draft analysis of the finished part about the parting direction.
    attempt(
        &mut h,
        "Draft Analysis | PartBody, pulling zx plane, 1 deg",
        "cosmetic",
        "none",
        |h| {
            choose_workbench(h, "wb_generative_shape_design");
            tool(h, "Draft Analysis");
            pick_row(h, "PartBody");
            slot_box(h, "Pulling direction");
            pick_row(h, "zx plane");
            type_into(h, "Draft angle", "1");
            h.run_steps(10);
            press(h, "Isometric View");
            pause(h);
            press(h, "Fit All In");
            shot(h, "02e_draft_analysis_part");
            press(h, "Cancel");
            h.run_steps(3);
            choose_workbench(h, "wb_part_design");
        },
    );
    colour(&mut h, "PartBody", "#F5F5F5");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "02_housing_iso");
    view_shot(&mut h, "Right View", "02_housing_side");
    view_shot(&mut h, "Bottom View", "02_housing_bottom");
    save_part(&mut h, &files, "Housing");
}

// ------------------------------------------------------------- texture

/// The grip texture: a diamond lattice 0.8 mm proud of the handle, inside
/// a box round the handle, united with the housing.
const KNURL: &str = r#"{"format":"kangal-implicit","version":1,"root":7,"nodes":[{"op":"leaf@1","name":"in0"},{"op":"offset@1","a":0,"distance":0.8},{"op":"box@1","half":[28.0,24.0,52.0]},{"op":"translate@1","a":2,"by":[64.0,0.0,-128.0]},{"op":"intersection@1","a":1,"b":3},{"op":"diamond@1","cell":5.0,"thickness":1.5},{"op":"intersection@1","a":4,"b":5},{"op":"union@1","a":0,"b":6}],"params":{}}"#;

/// The rear grille: a Schwarz P sheet cut out of the rear dome.
const GRILLE: &str = r#"{"format":"kangal-implicit","version":1,"root":5,"nodes":[{"op":"leaf@1","name":"in0"},{"op":"box@1","half":[8.0,26.0,26.0]},{"op":"translate@1","a":1,"by":[-4.0,0.0,0.0]},{"op":"schwarz_p@1","cell":6.0,"thickness":2.5},{"op":"intersection@1","a":2,"b":3},{"op":"difference@1","a":0,"b":4}],"params":{}}"#;

/// Generative Texture on the housing: a diamond knurl on the handle and a
/// perforated rear grille, both as Implicit Graph expressions typed into
/// the dialog. Saved as HousingTextured.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn hairdryer_03_texture() {
    let files = MemoryFiles::default();
    let mut h = dryer_harness(&files);
    open_part(&mut h, &files, "Housing");
    choose_workbench(&mut h, "wb_part_design");
    hide_references(&mut h);
    // The texture tools have no knurl or rib pattern of their own (part design
    // has none; Generative Texture covers it): looked
    // for first by name.
    attempt(
        &mut h,
        "Knurl / rib texture tool | searched on the GENERATIVE TEXTURE tab",
        "workaround",
        "Implicit Graph expression of a diamond lattice in a skin",
        |h| {
            tab_to(h, "tab_gen_texture");
            tool(h, "Knurl");
        },
    );
    let mut knurled = None;
    attempt(
        &mut h,
        "Implicit Graph | PartBody union (offset 0.8 x box round the handle x diamond cell 5 wall 1.5) = grip knurl",
        "blocks the texture",
        "none",
        |h| {
            tab_to(h, "tab_gen_texture");
            tool(h, "Implicit Graph");
            pick_row(h, "PartBody");
            type_into(h, "Expression", KNURL);
            h.run_steps(30);
            shot(h, "03a_knurl_preview");
            ok(h);
            h.run_steps(30);
            knurled = Some(made(h));
        },
    );
    if let Some(k) = knurled.clone() {
        attempt(
            &mut h,
            "Implicit Graph | knurled result minus (box at the rear dome x Schwarz P cell 6 wall 2.5) = perforated grille",
            "workaround",
            "grille of patterned holes (stage 02)",
            |h| {
                tool(h, "Implicit Graph");
                pick_row(h, &k);
                type_into(h, "Expression", GRILLE);
                h.run_steps(30);
                ok(h);
                h.run_steps(30);
            },
        );
    }
    eprintln!("features {:?}", names(&h));
    view_shot(&mut h, "Isometric View", "03_texture_iso");
    view_shot(&mut h, "Right View", "03_texture_side");
    view_shot(&mut h, "Back View", "03_texture_rear_grille");
    save_part(&mut h, &files, "HousingTextured");
}

// ------------------------------------------------------------- halves

/// The housing split into two halves along the parting plane (zx), each
/// saved as a part, and both put into a product.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn hairdryer_04_halves_product() {
    use super::harness_vice_product_tests::{existing, instances};
    let files = MemoryFiles::default();
    let mut h = dryer_harness(&files);
    open_part(&mut h, &files, "Housing");
    choose_workbench(&mut h, "wb_part_design");
    hide_references(&mut h);
    let whole = body_volume(&h);
    let split = attempt(
        &mut h,
        "Split (Part Design) | housing by the zx plane, the +y half",
        "blocks the halves",
        "none",
        |h| {
            tab_to(h, "tab_solid");
            tool(h, "Split");
            pick_row(h, "zx plane");
            ok(h);
        },
    );
    assert!(split, "the housing splits");
    let half_a = body_volume(&h);
    view_shot(&mut h, "Isometric View", "04a_half_left");
    save_part(&mut h, &files, "HousingHalfLeft");
    // The other half: the split redefined, its other side kept.
    attempt(
        &mut h,
        "Split | redefined from the tree, Keep the other side",
        "blocks the halves",
        "none",
        |h| {
            let at = scrolled_to_row(h, "Split.1");
            super::harness_parts_tests::double_click(h, at);
            h.run_steps(5);
            press(h, "Keep the other side");
            ok(h);
        },
    );
    let half_b = body_volume(&h);
    eprintln!("whole {whole:?}, halves {half_a:?} {half_b:?}");
    if let (Some((w, _)), Some((a, _)), Some((b, _))) = (whole, half_a, half_b) {
        if (a + b - w).abs() > 1e-3 * w {
            issue(&format!(
                "Split | the two halves' volumes {a:.1} + {b:.1} differ from the whole {w:.1} | wrong result | not a bug if the knurl is absent | -"
            ));
        }
    }
    view_shot(&mut h, "Isometric View", "04b_half_right");
    save_part(&mut h, &files, "HousingHalfRight");

    // The product.
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    let chosen = [
        out_location("HousingHalfLeft.kpart"),
        out_location("HousingHalfRight.kpart"),
    ];
    let chosen: Vec<&str> = chosen.iter().map(|s| s.as_str()).collect();
    existing(&mut h, &files, "Product1", &chosen);
    eprintln!("instances {:?}", instances(&h));
    attempt(
        &mut h,
        "Fix Component | left half",
        "cosmetic",
        "none",
        |h| {
            let at = scrolled_to_row(h, "HousingHalfLeft (HousingHalfLeft.1)");
            pause(h);
            click_at(h, at);
            press(h, "Fix Component");
            h.run_steps(5);
        },
    );
    view_shot(&mut h, "Isometric View", "04_product_iso");
    // The right half moved 40 along y with the compass: an exploded look.
    attempt(
        &mut h,
        "Edit Compass | right half to y = -40 (exploded)",
        "cosmetic",
        "none",
        |h| {
            deselect(h);
            press(h, "Edit Compass");
            h.run_steps(3);
            let r = scrolled_to_row(h, "HousingHalfRight (HousingHalfRight.1)");
            pause(h);
            click_at(h, r);
            h.run_steps(3);
            type_into(h, "Position X", "0");
            type_into(h, "Position Y", "-40");
            type_into(h, "Position Z", "0");
            press(h, "Move to position");
            h.run_steps(3);
            ok(h);
            menu(h, "View", "Reset Compass");
            h.run_steps(3);
        },
    );
    view_shot(&mut h, "Isometric View", "04_product_exploded");
    let location = out_location("HairDryer.kproduct");
    *files.save_as.borrow_mut() = Some(location.clone());
    menu(&mut h, "File", "Save As...");
    h.run_steps(10);
    let saved = files.files.borrow().clone();
    match saved.get(&location) {
        Some(text) => std::fs::write(&location, text).expect("the product is written"),
        None => issue(&format!(
            "Save As | product | not saved: {:?} | blocks | -",
            saved.keys()
        )),
    }
}

// ------------------------------------------------------------- drawing

/// The share of the canvas the paper takes after a fit.
const FIT_MARGIN: f64 = 0.92;

/// Where the sheet point `p` (mm) is on screen.
fn sheet_px(h: &H, p: kangal_core::DVec2) -> egui::Pos2 {
    let size = h
        .state()
        .session
        .drawing_sheet()
        .expect("a drawing is active")
        .size;
    let rect = h.state().sheet_canvas.rect();
    let zoom = (rect.width() as f64 / size.x).min(rect.height() as f64 / size.y) * FIT_MARGIN;
    let c = rect.center();
    egui::Pos2::new(
        c.x + ((p.x - size.x / 2.0) * zoom) as f32,
        c.y - ((p.y - size.y / 2.0) * zoom) as f32,
    )
}

fn click_sheet(h: &mut H, p: kangal_core::DVec2) {
    pause(h);
    let pos = sheet_px(h, p);
    click_at(h, pos);
}

/// The view named `name` of the active drawing.
fn dview<'a>(h: &'a H, name: &str) -> &'a kangal_core::drawing::View {
    let d = h.state().session.cx.doc.drawing().expect("a drawing");
    d.views().find(|v| v.name == name).unwrap_or_else(|| {
        let names: Vec<&str> = d.views().map(|v| v.name.as_str()).collect();
        panic!("no view {name} in {names:?}")
    })
}

fn on_view(h: &H, name: &str, p: DVec3) -> kangal_core::DVec2 {
    let v = dview(h, name);
    v.to_sheet(v.frame.view_frame().to_plane(p))
}

fn click_view(h: &mut H, name: &str) {
    let rect = h
        .state()
        .session
        .drawing_views()
        .into_iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("view {name} is not on the sheet"));
    click_sheet(h, (rect.min + rect.max) / 2.0);
}

/// The ribbon button `label`: the topmost of the widgets so labelled.
fn ribbon(h: &mut H, label: &str) {
    use egui_kittest::kittest::Queryable as _;
    let pos = h
        .get_all_by_label(label)
        .map(|n| n.rect())
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap_or_else(|| panic!("no button {label}"))
        .center();
    pause(h);
    click_at(h, pos);
    h.run_steps(5);
}

/// The longest model line of view `name`, in the view's plane.
fn longest_line(h: &H, name: &str) -> Option<(kangal_core::DVec2, kangal_core::DVec2)> {
    use kangal_core::drawing::CachedPrim;
    use kangal_core::DVec2;
    dview(h, name)
        .cache
        .edges
        .iter()
        .filter(|e| e.source.is_some())
        .filter_map(|e| match e.prim {
            CachedPrim::Line { a, b } => Some((DVec2::from_array(a), DVec2::from_array(b))),
            _ => None,
        })
        .max_by(|p, q| p.0.distance(p.1).total_cmp(&q.0.distance(q.1)))
}

/// A dimension on the longest line of view `name`.
fn dimension_longest(h: &mut H, name: &str) {
    let (a, b) = longest_line(h, name).expect("a line in the view");
    ribbon(h, "Dimensions");
    let mid = dview(h, name).to_sheet((a + b) / 2.0);
    click_sheet(h, mid);
    ok(h);
}

/// The drawing of the housing: Front view (from the side), Top and Left
/// projections, a section along the barrel's axis, an isometric view and
/// dimensions. Pictured and saved.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn hairdryer_05_drawing() {
    let files = MemoryFiles::default();
    let mut h = dryer_harness(&files);
    open_part(&mut h, &files, "Housing");
    hide_references(&mut h);
    menu(&mut h, "File", "New Drawing");
    h.run_steps(5);
    choose(&mut h, "Format", "A3 ISO");
    choose(&mut h, "Orientation", "Landscape");
    ok(&mut h);
    attempt(
        &mut h,
        "Front View | housing, default plane ZX",
        "blocks the drawing",
        "none",
        |h| {
            ribbon(h, "Front View");
            ok(h);
        },
    );
    shot(&mut h, "05a_drawing_front");
    attempt(
        &mut h,
        "Projection View | Top of the front",
        "workaround",
        "none",
        |h| {
            ribbon(h, "Projection View");
            click_view(h, "Front view");
            choose(h, "Seen from", "Top");
            ok(h);
        },
    );
    attempt(
        &mut h,
        "Projection View | Left of the front (rear grille)",
        "workaround",
        "none",
        |h| {
            ribbon(h, "Projection View");
            click_view(h, "Front view");
            ok(h);
        },
    );
    attempt(
        &mut h,
        "Section View | A-A along the barrel axis in the front view",
        "workaround",
        "none",
        |h| {
            ribbon(h, "Section View");
            click_view(h, "Front view");
            let a = on_view(h, "Front view", DVec3::new(-20.0, 0.0, 0.0));
            let b = on_view(h, "Front view", DVec3::new(235.0, 0.0, 0.0));
            click_sheet(h, a);
            click_sheet(h, b);
            h.run_steps(5);
        },
    );
    attempt(
        &mut h,
        "Isometric View | of the front",
        "workaround",
        "none",
        |h| {
            ribbon(h, "Isometric View");
            click_view(h, "Front view");
            ok(h);
        },
    );
    for v in ["Front view", "Top view"] {
        attempt(
            &mut h,
            &format!("Dimensions | longest line of the {v}"),
            "cosmetic",
            "none",
            |h| dimension_longest(h, v),
        );
    }
    let views: Vec<String> = h
        .state()
        .session
        .cx
        .doc
        .drawing()
        .map(|d| {
            d.views()
                .map(|v| {
                    format!(
                        "{} ({} edges, {} dims)",
                        v.name,
                        v.cache.edges.len(),
                        v.dimensions.len()
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    eprintln!("views {views:?}");
    shot(&mut h, "05_drawing");
    let location = out_location("Housing.kdraw");
    *files.save_as.borrow_mut() = Some(location.clone());
    menu(&mut h, "File", "Save As...");
    h.run_steps(10);
    if let Some(text) = files.files.borrow().get(&location) {
        std::fs::write(&location, text).expect("the drawing is written");
    }
    menu(&mut h, "File", "Export PDF...");
    h.run_steps(5);
    let exported = files.exported.borrow().clone();
    if let Some((name, bytes)) = exported {
        let _ = std::fs::write(out_dir().join("Housing_drawing.pdf"), bytes);
        eprintln!("exported {name}");
    }
}
