// SPDX-License-Identifier: AGPL-3.0-or-later
//! A single-stage spur gear reducer modelled in the window the way a person
//! models it, with its manufacturing drawings. Each part is its own test
//! (ribbon buttons, tree rows, typed values, clicks in the 3D view); the
//! product test puts the saved parts together, checks them for clashes,
//! sections and explodes them, and draws the assembly with its bill of material
//! and balloons; the last test draws the housing.
//!
//! The tests are slow and write files, so they are ignored and need the
//! `trials` feature (they render). Run them in order:
//!
//! ```text
//! KANGAL_TRIAL_OUT=<folder> cargo test -p kangal-app --features trials \
//!     gearbox -- --ignored --test-threads 1
//! ```
//!
//! The gearbox frame: the shafts run along y, the housing splits at z = 0,
//! the input (pinion) shaft on the y axis, the output shaft at x = a, the
//! centre distance a = m (z1 + z2) / 2 = 70 for module 2.5 and 18 / 38
//! teeth. The housing halves are modelled in that frame; shafts, gears,
//! bearings and bolts in their own frames on the y (or z) axis.

use super::harness_bicycle_tests::{
    body_volume, deselect, finish_sketch, hide_references, line_through, newest, offset_plane,
    pick_row, polygon, sketch_on, solids, tool,
};
use super::harness_parts_tests::{
    choose, dimension, field_of_check, field_of_slot, key, key_mod, pause, type_into, type_keys,
    type_point, H,
};
use super::harness_vice_product_tests::{pick3d, scrolled_to_row};
use super::tests::{click_at, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::kernel::geom::Plane;
use kangal_core::DVec3;
use std::f64::consts::PI;
use std::path::PathBuf;

// ---------------------------------------------------------------- design

/// Module and tooth counts; the centre distance follows.
const MODULE: f64 = 2.5;
const Z1: u32 = 18;
const Z2: u32 = 38;
const A: f64 = MODULE * (Z1 + Z2) as f64 / 2.0;
/// Draft of the cast walls, degrees.
const DRAFT: f64 = 1.5;
/// Bolt holes: x of the two rows, y of the two lines.
const BOLT_X: (f64, f64) = (-49.0, 144.0);
const BOLT_Y: f64 = 44.0;

// ---------------------------------------------------------------- output

pub(super) fn out_dir() -> PathBuf {
    let dir = std::env::var_os("KANGAL_TRIAL_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/gearbox-trial")
        });
    std::fs::create_dir_all(&dir).expect("the output folder");
    dir
}

pub(super) fn out_location(file: &str) -> String {
    let dir = out_dir().to_string_lossy().replace('\\', "/");
    format!("{dir}/{file}")
}

pub(super) fn gear_harness(files: &MemoryFiles) -> H {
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

pub(super) fn shot(h: &mut H, name: &str) {
    h.remove_cursor();
    h.run_steps(90);
    let image = h.render().expect("rendering with wgpu failed");
    let path = out_dir().join(format!("{name}.png"));
    image.save(&path).expect("the picture is written");
    eprintln!("picture {}", path.display());
}

pub(super) fn view_shot(h: &mut H, view: &str, name: &str) {
    deselect(h);
    press(h, view);
    pause(h);
    press(h, "Fit All In");
    pause(h);
    shot(h, name);
}

/// Appends a line to `<out>/issues.md`.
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

/// File > Properties part number, then File > Save As to
/// `<out>/<name>.kpart`, written to disk.
pub(super) fn save_part(h: &mut H, files: &MemoryFiles, name: &str) {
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

static ISSUE_PICTURE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// After an OK: a clean build and no dialog open; otherwise the trouble
/// is logged with a picture, the dialog cancelled or the failed feature
/// taken back, and false returned.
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
                key_mod(h, egui::Modifiers::COMMAND, Key::Z);
                h.run_steps(5);
            }
            false
        }
    }
}

/// Runs `step`; a panic inside it (a missing button, a point a person cannot
/// click) is logged as an issue and the dialog is closed, so the test goes on.
pub(super) fn attempt(h: &mut H, what: &str, step: impl FnOnce(&mut H)) -> bool {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| step(h)));
    match r {
        Ok(()) => true,
        Err(e) => {
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            let msg: String = msg
                .split("On node")
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let n = ISSUE_PICTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let pic = format!("issue_{}_{n:02}", std::process::id());
            shot(h, &pic);
            issue(&format!(
                "{what} | could not be done by hand: {msg} | workaround | left out (picture {pic}.png)"
            ));
            if h.state().session.active_id().is_some() {
                key(h, Key::Escape);
                h.run_steps(5);
            }
            false
        }
    }
}

pub(super) fn param(h: &H, name: &str) -> Option<f64> {
    h.state()
        .session
        .cx
        .doc
        .state
        .parameters
        .user
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.value)
}

pub(super) fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let t = std::time::Instant::now();
    let r = f();
    let s = t.elapsed().as_secs_f64();
    eprintln!("time {what}: {s:.1} s");
    if s > 60.0 {
        issue(&format!(
            "{what} | took {s:.0} s in the window (harness, debug build) | slow | -"
        ));
    }
    r
}

// ---------------------------------------------------------------- actions

/// The field (spin button or text box) of the `nth` dialog row labelled
/// `label` (top to bottom, from 0): rows of the two directions of a
/// rectangular pattern share their labels.
pub(super) fn field_nth(h: &H, label: &str, nth: usize, role_slot: bool) -> egui::Pos2 {
    let dialog = h.state().dialog_rect.expand(2.0);
    let mut labels: Vec<egui::Rect> = h
        .get_all_by_label(label)
        .map(|n| n.rect())
        .filter(|r| dialog.contains(r.center()))
        .collect();
    labels.sort_by(|a, b| a.top().total_cmp(&b.top()));
    let l = *labels
        .get(nth)
        .unwrap_or_else(|| panic!("no row {label} number {nth} in the dialog"));
    h.get_all_by(|n| {
        let role = n.role();
        if role_slot {
            role == egui::accesskit::Role::Button
        } else {
            matches!(
                role,
                egui::accesskit::Role::SpinButton | egui::accesskit::Role::TextInput
            )
        }
    })
    .map(|n| n.rect())
    .filter(|r| dialog.contains(r.center()))
    .filter(|r| r.center().x > l.center().x)
    .filter(|r| (r.center().y - l.center().y).abs() < r.height().max(10.0))
    .min_by(|a, b| a.center().x.total_cmp(&b.center().x))
    .unwrap_or_else(|| panic!("no field on row {label} number {nth}"))
    .center()
}

pub(super) fn type_into_nth(h: &mut H, label: &str, nth: usize, text: &str) {
    let pos = field_nth(h, label, nth, false);
    pause(h);
    click_at(h, pos);
    key_mod(h, egui::Modifiers::COMMAND, Key::A);
    type_keys(h, text);
    key(h, Key::Tab);
}

pub(super) fn check(h: &mut H, label: &str) {
    let at = field_of_check(h, label);
    pause(h);
    click_at(h, at);
}

pub(super) fn slot(h: &mut H, label: &str) {
    let at = field_of_slot(h, label);
    pause(h);
    click_at(h, at);
}

/// A rectangle from corner `a` to corner `b`, typed.
pub(super) fn rectangle(h: &mut H, a: (f64, f64), b: (f64, f64)) {
    press(h, "Rectangle");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
}

/// A circle centred at (x, y), radius typed.
pub(super) fn circle(h: &mut H, x: f64, y: f64, r: f64) {
    press(h, "Circle");
    type_point(h, x, y);
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, &format!("{r}"));
    key(h, Key::Enter);
    key(h, Key::Escape);
}

/// A line from `a` to `b`, typed.
pub(super) fn line(h: &mut H, a: (f64, f64), b: (f64, f64)) {
    press(h, "Line");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
}

/// The sketch's axis from `a` to `b`.
pub(super) fn axis(h: &mut H, a: (f64, f64), b: (f64, f64)) {
    menu(h, "CREATE", "Axis");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
}

/// A half disc for a bearing boss in a sketch on a plane parallel to zx
/// (sketch H is world z, V world x): centre (0, `c`), radius `r`, below
/// the split (z < 0) when `s` is negative. A Three Point Arc (three typed
/// points) closed by a Line across its diameter.
pub(super) fn half_disc(h: &mut H, c: f64, r: f64, s: f64) {
    press(h, "Three Point Arc");
    type_point(h, 0.0, c - r);
    type_point(h, s.signum() * r, c);
    type_point(h, 0.0, c + r);
    key(h, Key::Escape);
    line(h, (0.0, c - r), (0.0, c + r));
}

/// Pad of the sketch just finished.
pub(super) fn pad(h: &mut H, length: f64, reverse: bool, mirrored: bool, what: &str) -> bool {
    press(h, "Pad");
    type_into(h, "Length", &format!("{length}"));
    if mirrored {
        check(h, "Mirrored extent");
    }
    if reverse {
        press(h, "Reverse direction");
    }
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, &format!("Pad {length} ({what})"), "blocks", "none yet")
}

/// Pocket of the sketch just finished.
pub(super) fn pocket(h: &mut H, length: f64, reverse: bool, mirrored: bool, what: &str) -> bool {
    press(h, "Pocket");
    type_into(h, "Length", &format!("{length}"));
    if mirrored {
        check(h, "Mirrored extent");
    }
    if reverse {
        press(h, "Reverse direction");
    }
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(
        h,
        &format!("Pocket {length} ({what})"),
        "blocks",
        "none yet",
    )
}

/// Shaft (or Groove) of the sketch just finished, about its axis.
pub(super) fn revolve(h: &mut H, which: &str, what: &str) -> bool {
    press(h, which);
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, &format!("{which} ({what})"), "blocks", "none yet")
}

/// Edge Fillet of radius `r` on the edges at `edges`.
pub(super) fn fillet(h: &mut H, r: f64, edges: &[DVec3], what: &str) -> bool {
    let ok = attempt(
        h,
        &format!("Edge Fillet R{r} ({what}): picking edges"),
        |h| {
            tool(h, "Edge Fillet");
            type_into(h, "Radius", &format!("{r}"));
            pick_each(h, edges, &format!("Edge Fillet R{r} ({what})"));
            press(h, "OK");
            h.run_steps(5);
        },
    );
    ok && ok_or_log(
        h,
        &format!("Edge Fillet R{r} ({what})"),
        "workaround",
        "left out",
    )
}

/// Chamfer `l` x 45 deg on the edges at `edges`.
pub(super) fn chamfer(h: &mut H, l: f64, edges: &[DVec3], what: &str) -> bool {
    let ok = attempt(h, &format!("Chamfer {l} ({what}): picking edges"), |h| {
        tool(h, "Chamfer");
        type_into(h, "Length 1", &format!("{l}"));
        pick_each(h, edges, &format!("Chamfer {l} ({what})"));
        press(h, "OK");
        h.run_steps(5);
    });
    ok && ok_or_log(
        h,
        &format!("Chamfer {l} ({what})"),
        "workaround",
        "left out",
    )
}

/// Clicks each of `points`; one a person cannot reach is logged and
/// skipped.
pub(super) fn pick_each(h: &mut H, points: &[DVec3], what: &str) {
    for p in points {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pick3d(h, *p)));
        if r.is_err() {
            issue(&format!(
                "{what} | edge at {p} cannot be clicked in any standard view (silhouette edge) | workaround | edge left out"
            ));
        }
    }
}

/// What a Hole is.
#[derive(Clone, Copy)]
pub(super) struct HoleSpec {
    pub(super) kind: &'static str,
    pub(super) diameter: f64,
    pub(super) depth: f64,
    /// Head diameter and depth (counterbored).
    pub(super) head: Option<(f64, f64)>,
    /// Metric coarse size and thread depth (threaded).
    pub(super) thread: Option<(&'static str, f64)>,
}

/// A Hole on the face at `face`, centred on the circular edge at `edge`
/// when given.
pub(super) fn hole(
    h: &mut H,
    face: DVec3,
    edge: Option<DVec3>,
    spec: HoleSpec,
    what: &str,
) -> bool {
    let ok = attempt(h, &format!("Hole ({what})"), |h| {
        if h.query_all_by_label("Hole").next().is_none() {
            super::tests::choose_workbench(h, "wb_part_design");
        }
        if edge.is_none() {
            // Zoomed on before the command (a view change ends it), so the
            // click lands on the face, not on a vertex near it on screen.
            super::harness_vice_product_tests::zoom_on(h, &[face]);
        }
        tool(h, "Hole");
        pick3d(h, face);
        if let Some(e) = edge {
            pick3d(h, e);
        }
        choose(h, "Type", spec.kind);
        let threaded = h.query_all_by_label("Thread standard").next().is_some();
        if spec.thread.is_some() != threaded {
            check(h, "Threaded");
            h.run_steps(3);
        }
        if let Some((size, depth)) = spec.thread {
            choose(h, "Thread standard", "Metric Thick Pitch");
            choose(h, "Thread size", size);
            type_into(h, "Thread depth", &format!("{depth}"));
        } else {
            type_into(h, "Diameter", &format!("{}", spec.diameter));
        }
        if let Some((d, depth)) = spec.head {
            type_into(h, "Head diameter", &format!("{d}"));
            type_into(h, "Head depth", &format!("{depth}"));
        }
        type_into(h, "Depth", &format!("{}", spec.depth));
        press(h, "OK");
        h.run_steps(5);
    });
    ok && ok_or_log(h, &format!("Hole ({what})"), "blocks", "none yet")
}

/// Thread/Tap on the cylinder at `lateral`, limited by the face at
/// `limit`.
pub(super) fn thread(h: &mut H, lateral: DVec3, limit: DVec3, depth: f64, what: &str) -> bool {
    let ok = attempt(h, &format!("Thread/Tap ({what})"), |h| {
        tool(h, "Thread/Tap");
        pick3d(h, lateral);
        slot(h, "Limit Face");
        pick3d(h, limit);
        type_into(h, "Thread Depth", &format!("{depth}"));
        press(h, "OK");
        h.run_steps(5);
        if h.state().session.error == Some("err_thread_tap_direction") {
            press(h, "Reverse direction");
            press(h, "OK");
            h.run_steps(5);
        }
    });
    ok && ok_or_log(h, &format!("Thread/Tap ({what})"), "workaround", "left out")
}

/// Mirror in the zx plane of the features `objects` (all of the body when
/// empty).
pub(super) fn mirror_zx(h: &mut H, objects: &[&str], what: &str) -> bool {
    let ok = attempt(h, &format!("Mirror ({what})"), |h| {
        tool(h, "Mirror");
        pick_row(h, "zx plane");
        if !objects.is_empty() {
            slot(h, "Object to mirror");
            for o in objects {
                pick_row(h, o);
            }
        }
        press(h, "OK");
        h.run_steps(10);
    });
    ok && ok_or_log(h, &format!("Mirror ({what})"), "blocks", "none yet")
}

/// A new body, made the In Work Object.
pub(super) fn new_body(h: &mut H) -> String {
    tool(h, "Body");
    h.run_steps(3);
    if h.state().session.active_id().is_some() {
        press(h, "OK");
        h.run_steps(3);
    }
    newest(h)
}

/// A boolean (`Add`, `Assemble`, `Remove`) of `body` into PartBody.
pub(super) fn boolean(h: &mut H, which: &str, body: &str) -> bool {
    let ok = attempt(h, &format!("{which} {body}"), |h| {
        tool(h, which);
        pick_row(h, body);
        press(h, "OK");
        h.run_steps(10);
    });
    let ok = ok
        && ok_or_log(
            h,
            &format!("{which} {body} into PartBody"),
            "blocks",
            "none yet",
        );
    in_work_part_body(h);
    ok
}

/// PartBody made the In Work Object again (tree context menu) when it is
/// not.
pub(super) fn in_work_part_body(h: &mut H) {
    let s = &h.state().session;
    if s.cx.doc.in_work_body() == s.cx.doc.main_body() {
        return;
    }
    attempt(h, "Define In Work Object on PartBody", |h| {
        deselect(h);
        let at = scrolled_to_row(h, "PartBody");
        pause(h);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(2);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(2);
        }
        press(h, "Define In Work Object");
        h.run_steps(3);
    });
}

/// The reference planes and axes of the origin hidden, as a person tidies
/// the view before clicking faces on the planes.
pub(super) fn hide_origin_planes(h: &mut H) {
    deselect(h);
    for (i, p) in ["xy plane", "yz plane", "zx plane"].iter().enumerate() {
        let at = scrolled_to_row(h, p);
        pause(h);
        if i == 0 {
            click_at(h, at);
        } else {
            let pos = at;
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
    }
    press(h, "Hide/Show");
    h.run_steps(5);
    deselect(h);
}

/// Tools > Formula: m, z1, z2 and the centre distance a = m (z1 + z2) / 2.
pub(super) fn knowledge(h: &mut H) {
    attempt(h, "Formula: user parameters m, z1, z2, a", |h| {
        deselect(h);
        menu(h, "Tools", "Formula...");
        h.run_steps(3);
        for (kind, name, value) in [
            ("Length", "m", "2.5"),
            ("Integer", "z1", "18"),
            ("Integer", "z2", "38"),
            ("Length", "a", ""),
        ] {
            choose(h, "New parameter of type", kind);
            press(h, "New Parameter");
            h.run_steps(3);
            type_into(h, "Name", name);
            if value.is_empty() {
                type_into(h, "Formula", "m*(z1+z2)/2");
            } else {
                type_into(h, "Value", value);
            }
        }
        press(h, "OK");
        h.run_steps(3);
    });
    match param(h, "a") {
        Some(a) if (a - A).abs() < 1e-9 => {}
        other => issue(&format!(
            "Formula a = m*(z1+z2)/2 | a is {other:?}, {A} expected | blocks | typed 70"
        )),
    }
}

/// An offset plane whose offset is the formula `formula` (typed =a).
pub(super) fn plane_by_formula(h: &mut H, from: &str, formula: &str, fallback: f64) -> String {
    let made = attempt(h, &format!("Plane offset {formula} from {from}"), |h| {
        tool(h, "Plane");
        pick_row(h, from);
        type_into(h, "Offset", formula);
        press(h, "OK");
        h.run_steps(3);
    });
    let name = newest(h);
    if made && name.starts_with("Plane.") {
        name
    } else {
        offset_plane(h, from, fallback)
    }
}

// ---------------------------------------------------------------- housing

/// One half of the cast housing. `s` is -1 for the lower half (below the
/// split plane z = 0) and +1 for the cover. Returns nothing; problems are
/// logged.
pub(super) fn housing(h: &mut H, s: f64) {
    let lower = s < 0.0;
    let t = DRAFT.to_radians().tan();
    knowledge(h);
    hide_origin_planes(h);

    // The box 185 x 70 x 66 from a rectangle with its length dimensioned.
    sketch_on(h, "xy plane");
    rectangle(h, (-45.0, -35.0), (140.0, 35.0));
    attempt(h, "Sketch dimension on the box length", |h| {
        dimension(h, Plane::XY, (50.0, -35.0), (50.0, -50.0), "185")
    });
    finish_sketch(h);
    pad(h, 66.0, lower, false, "housing box");
    shot(h, &format!("{}_a_box", tag(s)));

    // Draft 1.5 deg on the walls from the split face (neutral face).
    let drafted = attempt(h, "Draft Angle 1.5 from the split face", |h| {
        tool(h, "Draft Angle");
        type_into(h, "Angle", &format!("{DRAFT}"));
        check(h, "Selection by neutral face");
        slot(h, "Neutral element");
        pick3d(h, DVec3::new(100.0, 10.0, 0.0));
        press(h, "OK");
        h.run_steps(5);
    }) && ok_or_log(
        h,
        "Draft Angle 1.5 from the split face",
        "workaround",
        "no draft",
    );
    let d = if drafted { 33.0 * t } else { 0.0 };

    // R10 on the four corner edges, half way down.
    let corners: Vec<DVec3> = [(-45.0, -35.0), (140.0, -35.0), (140.0, 35.0), (-45.0, 35.0)]
        .iter()
        .map(|&(x, y): &(f64, f64)| {
            let x = if x < 0.0 { x + d } else { x - d };
            let y = if y < 0.0 { y + d } else { y - d };
            DVec3::new(x, y, s * 33.0)
        })
        .collect();
    fillet(h, 10.0, &corners, "housing corners");

    // Shell 8, the split face removed.
    let shelled = attempt(h, "Shell 8 open at the split face", |h| {
        tool(h, "Shell");
        pick3d(h, DVec3::new(100.0, 10.0, 0.0));
        type_into(h, "Default inside thickness", "8");
        press(h, "OK");
        h.run_steps(10);
    }) && ok_or_log(h, "Shell 8 open at the split face", "blocks", "none");
    eprintln!("shelled {shelled}");
    shot(h, &format!("{}_b_shelled", tag(s)));

    // The flange 12 thick round the split face.
    sketch_on(h, "xy plane");
    rectangle(h, (-62.0, -56.0), (157.0, 56.0));
    rectangle(h, (-41.0, -31.0), (136.0, 31.0));
    finish_sketch(h);
    pad(h, 12.0, lower, false, "flange");

    // Bearing bosses in bodies of their own: half discs on a plane 30
    // from zx, padded 15 out, mirrored; the output one moved by the
    // centre distance a (a formula) and assembled.
    let p30 = offset_plane(h, "zx plane", 30.0);
    let b2 = new_body(h);
    sketch_on(h, &p30);
    half_disc(h, 0.0, 32.0, s);
    finish_sketch(h);
    pad(h, 15.0, false, false, "input boss");
    mirror_zx(h, &[], "input boss body");
    boolean(h, "Add", &b2);
    let b3 = new_body(h);
    sketch_on(h, &p30);
    half_disc(h, 0.0, 34.0, s);
    finish_sketch(h);
    pad(h, 15.0, false, false, "output boss");
    mirror_zx(h, &[], "output boss body");
    let moved = attempt(h, "Translation of the output boss body by =a", |h| {
        tool(h, "Translation");
        slot(h, "Direction");
        pick_row(h, "yz plane");
        type_into(h, "Distance", "=a");
        press(h, "OK");
        h.run_steps(5);
    }) && ok_or_log(h, "Translation by =a", "blocks", "none");
    eprintln!("translated {moved}");
    boolean(h, "Assemble", &b3);
    shot(h, &format!("{}_c_bosses", tag(s)));

    // Bearing seats: counterbored holes centred on the boss rims, mirrored.
    let rim = |c: f64, r: f64| DVec3::new(c + r * 0.5, 45.0, s * r * 0.866);
    let h1 = hole(
        h,
        DVec3::new(-10.0, 45.0, s * 15.0),
        Some(rim(0.0, 32.0)),
        HoleSpec {
            kind: "Counterbored",
            diameter: 30.0,
            depth: 20.0,
            head: Some((47.0, 15.0)),
            thread: None,
        },
        "input bearing seat 6204",
    )
    .then(|| newest_of(h, "Hole."));
    let h2 = hole(
        h,
        DVec3::new(A - 10.0, 45.0, s * 15.0),
        Some(rim(A, 34.0)),
        HoleSpec {
            kind: "Counterbored",
            diameter: 35.0,
            depth: 20.0,
            head: Some((52.0, 15.0)),
            thread: None,
        },
        "output bearing seat 6205",
    )
    .then(|| newest_of(h, "Hole."));
    let seats: Vec<String> = [h1, h2].into_iter().flatten().collect();
    if !seats.is_empty() {
        let objects: Vec<&str> = seats.iter().map(|s| s.as_str()).collect();
        mirror_zx(h, &objects, "bearing seats");
    }
    shot(h, &format!("{}_d_bores", tag(s)));

    // Bolt holes: lower tapped M10, cover counterbored 11 / 22 (spot
    // face); one hole and a 2 x 2 rectangular pattern.
    let top = if lower { 0.0 } else { 12.0 };
    let spec = if lower {
        HoleSpec {
            kind: "Simple",
            diameter: 8.5,
            depth: 20.0,
            head: None,
            thread: Some(("M10", 12.0)),
        }
    } else {
        HoleSpec {
            kind: "Counterbored",
            diameter: 11.0,
            depth: 20.0,
            head: Some((22.0, 1.0)),
            thread: None,
        }
    };
    if hole(
        h,
        DVec3::new(BOLT_X.0, -BOLT_Y, top),
        None,
        spec,
        "flange bolt hole",
    ) {
        let hole_name = newest_of(h, "Hole.");
        let ok = attempt(h, "Rectangular Pattern 2 x 2 of the bolt hole", |h| {
            tool(h, "Rectangular Pattern");
            h.run_steps(3);
            type_into_nth(h, "Instance(s)", 0, "2");
            type_into_nth(h, "Spacing", 0, &format!("{}", BOLT_X.1 - BOLT_X.0));
            let r = field_nth(h, "Reference element", 0, true);
            pause(h);
            click_at(h, r);
            pick_row(h, "yz plane");
            type_into_nth(h, "Instance(s)", 1, "2");
            type_into_nth(h, "Spacing", 1, &format!("{}", 2.0 * BOLT_Y));
            let r = field_nth(h, "Reference element", 1, true);
            pause(h);
            click_at(h, r);
            pick_row(h, "zx plane");
            slot(h, "Object to pattern");
            pick_row(h, &hole_name);
            press(h, "OK");
            h.run_steps(10);
        }) && ok_or_log(
            h,
            "Rectangular Pattern 2 x 2 of the bolt hole",
            "blocks",
            "none",
        );
        eprintln!("bolt pattern {ok}");
    }

    // Dowel holes Ø8: one Hole and a User Pattern to a sketched point.
    if hole(
        h,
        DVec3::new(BOLT_X.0, 0.0, top),
        None,
        HoleSpec {
            kind: "Simple",
            diameter: 8.0,
            depth: 20.0,
            head: None,
            thread: None,
        },
        "dowel hole",
    ) {
        let dowel = newest_of(h, "Hole.");
        sketch_on(h, "xy plane");
        press(h, "Point by Clicking");
        type_point(h, BOLT_X.1, 0.0);
        key(h, Key::Escape);
        finish_sketch(h);
        let positions = newest_of(h, "Sketch.");
        let ok = attempt(h, "User Pattern of the dowel hole", |h| {
            tool(h, "User Pattern");
            h.run_steps(3);
            slot(h, "Positions");
            pick_row(h, &positions);
            slot(h, "Object to pattern");
            pick_row(h, &dowel);
            press(h, "OK");
            h.run_steps(10);
        }) && ok_or_log(
            h,
            "User Pattern of the dowel hole",
            "workaround",
            "one dowel",
        );
        eprintln!("dowel pattern {ok}");
    }

    // Ribs under the bosses (From Side), both sides in one sketch: on the
    // yz plane for the input boss, on a plane at x = a (=a) for the output.
    let pa = plane_by_formula(h, "yz plane", "=a", A);
    for (plane, r) in [("yz plane", 32.0), (pa.as_str(), 34.0)] {
        if !attempt(h, &format!("Sketch on {plane} for a stiffener"), |h| {
            sketch_on(h, plane)
        }) {
            continue;
        }
        for side in [1.0, -1.0] {
            // From just under the boss to just off the drafted wall: the
            // stiffener fills from the profile to the material.
            line(h, (side * 44.0, s * (r + 0.5)), (side * 34.5, s * 60.0));
        }
        finish_sketch(h);
        let ok = attempt(
            h,
            &format!("Stiffener From Side under the boss R{r}"),
            |h| {
                press(h, "Stiffener");
                h.run_steps(3);
                choose(h, "Mode", "From Side");
                type_into(h, "Thickness1", "6");
                press(h, "OK");
                h.run_steps(5);
            },
        ) && ok_or_log(
            h,
            &format!("Stiffener From Side under the boss R{r}"),
            "workaround",
            "no rib",
        );
        eprintln!("stiffener {ok}");
    }

    // Lower half: an oil drain M12 in the end wall; cover: a breather M16
    // on the top.
    if lower {
        let x = 140.0 - 50.0 * t;
        hole(
            h,
            DVec3::new(x, 0.0, -50.0),
            None,
            HoleSpec {
                kind: "Simple",
                diameter: 10.2,
                depth: 12.0,
                head: None,
                thread: Some(("M12", 10.0)),
            },
            "oil drain M12",
        );
    } else {
        hole(
            h,
            DVec3::new(A, 0.0, 66.0),
            None,
            HoleSpec {
                kind: "Simple",
                diameter: 14.0,
                depth: 12.0,
                head: None,
                thread: Some(("M16", 10.0)),
            },
            "breather M16",
        );
    }

    // Chamfer 1 on the bearing seat entries; R3 on the flange corners.
    chamfer(
        h,
        1.0,
        &[
            DVec3::new(23.5 * 0.5, 45.0, s * 23.5 * 0.866),
            DVec3::new(A + 26.0 * 0.5, 45.0, s * 26.0 * 0.866),
        ],
        "bearing seat entries",
    );
    let zf = s * 6.0;
    fillet(
        h,
        3.0,
        &[
            DVec3::new(-62.0, -56.0, zf),
            DVec3::new(157.0, -56.0, zf),
            DVec3::new(157.0, 56.0, zf),
            DVec3::new(-62.0, 56.0, zf),
        ],
        "flange corners",
    );
    eprintln!("housing solids {:?}", solids(h));
}

/// Colours `row` from its Properties (non-fatal).
pub(super) fn paint(h: &mut H, row: &str, swatch: &str) {
    attempt(h, &format!("Colour {row} {swatch}"), |h| {
        colour_hex(h, row, swatch)
    });
}

/// Properties of `row`: the fill colour typed in the picker's hex field.
fn colour_hex(h: &mut H, row: &str, hex: &str) {
    deselect(h);
    let at = scrolled_to_row(h, row);
    super::harness_parts_tests::right_click(h, at);
    press(h, "Properties Alt+Enter");
    h.run_steps(3);
    press(h, "Fill colour: Pick a colour");
    h.run_steps(3);
    let field = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| {
            n.accesskit_node()
                .value()
                .is_some_and(|v| v.starts_with('#') && v.len() == 7)
        })
        .expect("the hex field of the colour picker")
        .rect()
        .center();
    pause(h);
    click_at(h, field);
    key_mod(h, egui::Modifiers::COMMAND, Key::A);
    type_keys(h, hex);
    key(h, Key::Tab);
    press(h, "OK");
    h.run_steps(3);
}

pub(super) fn tag(s: f64) -> &'static str {
    if s < 0.0 {
        "housing_lower"
    } else {
        "housing_upper"
    }
}

/// The newest feature whose name starts with `prefix`.
pub(super) fn newest_of(h: &H, prefix: &str) -> String {
    h.state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .filter(|f| f.name.starts_with(prefix))
        .max_by_key(|f| f.id.0)
        .map(|f| f.name.clone())
        .unwrap_or_else(|| panic!("no {prefix} feature"))
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_01_housing_lower() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    timed("housing lower", || housing(&mut h, -1.0));
    eprintln!("volume {}", body_volume(&h));
    paint(&mut h, "PartBody", "#808080");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "01_housing_lower_iso");
    view_shot(&mut h, "Top View", "01_housing_lower_top");
    view_shot(&mut h, "Back View", "01_housing_lower_side");
    save_part(&mut h, &files, "HousingLower");
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_02_housing_upper() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    timed("housing upper", || housing(&mut h, 1.0));
    eprintln!("volume {}", body_volume(&h));
    paint(&mut h, "PartBody", "#808080");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "02_housing_upper_iso");
    view_shot(&mut h, "Bottom View", "02_housing_upper_bottom");
    save_part(&mut h, &files, "HousingUpper");
}

// ----------------------------------------------------------------- shafts

/// A shaft along y from its half profile (radius, y) on the xy plane,
/// with a circlip groove at `groove` (y from, y to, depth), keyways (y
/// from, y to, seat radius) 8 wide, 4 deep, end chamfers and a thread on
/// the last step (radius, y from, y to).
pub(super) fn stepped_shaft(
    h: &mut H,
    profile: &[(f64, f64)],
    groove: (f64, f64, f64, f64),
    keyways: &[(f64, f64, f64)],
    thread_on: (f64, f64, f64),
    name: &str,
) {
    sketch_on(h, "xy plane");
    polygon(h, profile);
    axis(h, (0.0, -120.0), (0.0, 80.0));
    finish_sketch(h);
    revolve(h, "Shaft", name);
    shot(h, &format!("{name}_a_turned"));

    // Circlip groove.
    let (y0, y1, r, depth) = groove;
    sketch_on(h, "xy plane");
    rectangle(h, (r - depth, y0), (r + 1.0, y1));
    axis(h, (0.0, -120.0), (0.0, 80.0));
    finish_sketch(h);
    revolve(h, "Groove", &format!("{name} circlip groove"));

    // Keyways: a plane tangent to the seat, a rectangle, Pocket 4.
    for &(ya, yb, r) in keyways {
        let p = offset_plane(h, "yz plane", r);
        sketch_on(h, &p);
        rectangle(h, (ya, -4.0), (yb, 4.0));
        finish_sketch(h);
        pocket(h, 4.0, false, false, &format!("{name} keyway on R{r}"));
    }

    // End chamfers 1 and a thread on the end step.
    let first = profile[1];
    let last = profile[profile.len() - 2];
    chamfer(
        h,
        1.0,
        &[
            DVec3::new(0.0, first.1, first.0),
            DVec3::new(0.0, last.1, last.0),
        ],
        &format!("{name} ends"),
    );
    let (tr, ty0, ty1) = thread_on;
    thread(
        h,
        DVec3::new(-tr * 0.707, (ty0 + ty1) / 2.0, tr * 0.707),
        DVec3::new(0.0, ty1, tr * 0.5),
        ty1 - ty0 - 1.0,
        &format!("{name} end thread M{}", 2.0 * tr),
    );
    eprintln!("{name} solids {:?}", solids(h));
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_03_input_shaft() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    let profile = [
        (0.0, -95.0),
        (9.0, -95.0),
        (9.0, -46.0),
        (10.0, -46.0),
        (10.0, -30.0),
        (13.0, -30.0),
        (13.0, -10.0),
        (12.0, -10.0),
        (12.0, 30.0),
        (10.0, 30.0),
        (10.0, 44.0),
        (8.0, 44.0),
        (8.0, 54.0),
        (0.0, 54.0),
    ];
    stepped_shaft(
        &mut h,
        &profile,
        (10.5, 11.6, 12.0, 0.9),
        &[(-8.0, 8.0, 12.0), (-88.0, -56.0, 9.0)],
        (8.0, 44.0, 54.0),
        "input_shaft",
    );
    paint(&mut h, "PartBody", "#F5F5F5");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "03_input_shaft_iso");
    view_shot(&mut h, "Front View", "03_input_shaft_side");
    save_part(&mut h, &files, "InputShaft");
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_04_output_shaft() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    let profile = [
        (0.0, -100.0),
        (11.0, -100.0),
        (11.0, -46.0),
        (12.5, -46.0),
        (12.5, -30.0),
        (15.0, -30.0),
        (15.0, -10.0),
        (14.0, -10.0),
        (14.0, 30.0),
        (12.5, 30.0),
        (12.5, 46.0),
        (10.0, 46.0),
        (10.0, 58.0),
        (0.0, 58.0),
    ];
    stepped_shaft(
        &mut h,
        &profile,
        (10.5, 11.6, 14.0, 0.9),
        &[(-8.0, 8.0, 14.0), (-95.0, -60.0, 11.0)],
        (10.0, 46.0, 58.0),
        "output_shaft",
    );
    paint(&mut h, "PartBody", "#F5F5F5");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "04_output_shaft_iso");
    view_shot(&mut h, "Front View", "04_output_shaft_side");
    save_part(&mut h, &files, "OutputShaft");
}

// ------------------------------------------------------------------ gears

pub(super) fn inv(a: f64) -> f64 {
    a.tan() - a
}

/// The gap between two teeth of a spur gear (module `m`, `z` teeth, 20
/// deg pressure angle) as a polygon in the sketch plane, centred on the
/// direction `at` (radians from the sketch H axis): involute flanks by
/// six points each from the base (or root) circle to the tip, a straight
/// root, and a margin past the tip so the Pocket cuts clean.
pub(super) fn tooth_gap(m: f64, z: u32, at: f64) -> Vec<(f64, f64)> {
    let zf = z as f64;
    let r = m * zf / 2.0;
    let alpha = 20f64.to_radians();
    let rb = r * alpha.cos();
    let ra = r + m;
    let rf = r - 1.25 * m;
    let psi = PI / (2.0 * zf);
    let half_gap = |rr: f64| {
        let rr = rr.max(rb);
        let ar = (rb / rr).acos();
        PI / zf - (psi + inv(alpha) - inv(ar))
    };
    let mut flank: Vec<(f64, f64)> = Vec::new();
    if rf < rb {
        flank.push((rf, half_gap(rb)));
    }
    let r0 = rf.max(rb);
    for k in 0..=5 {
        let rr = r0 + (ra - r0) * k as f64 / 5.0;
        flank.push((rr, half_gap(rr)));
    }
    flank.push((ra + 1.5, half_gap(ra)));
    let pol = |rr: f64, a: f64| {
        let (x, y) = (rr * a.cos(), rr * a.sin());
        ((x * 1000.0).round() / 1000.0, (y * 1000.0).round() / 1000.0)
    };
    let mut pts: Vec<(f64, f64)> = flank.iter().map(|&(rr, g)| pol(rr, at - g)).collect();
    pts.extend(flank.iter().rev().map(|&(rr, g)| pol(rr, at + g)));
    pts
}

/// A spur gear along y (sketches on the zx plane: H is world z, V world
/// x): the blank padded 20 about the zx plane, one tooth gap pocketed and
/// patterned `z` times about the y axis, a keyway in the bore.
pub(super) fn spur_gear(h: &mut H, z: u32, bore: f64, at: f64, name: &str) -> String {
    let m = MODULE;
    let ra = m * z as f64 / 2.0 + m;
    sketch_on(h, "zx plane");
    circle(h, 0.0, 0.0, ra);
    circle(h, 0.0, 0.0, bore);
    finish_sketch(h);
    pad(h, 10.0, false, true, &format!("{name} blank"));
    // The tooth gap.
    sketch_on(h, "zx plane");
    polygon(h, &tooth_gap(m, z, at));
    finish_sketch(h);
    pocket(h, 12.0, false, true, &format!("{name} tooth gap"));
    shot(h, &format!("{name}_a_one_gap"));
    let gap = newest_of(h, "Pocket.");
    let axle = line_through(h, (0.0, -30.0, 0.0), (0.0, 30.0, 0.0));
    let ok = timed(&format!("{name}: circular pattern of {z} gaps"), || {
        attempt(h, &format!("Circular Pattern of {z} tooth gaps"), |h| {
            deselect(h);
            press(h, "Circular Pattern");
            h.run_steps(3);
            choose(h, "Parameters", "Complete crown");
            type_into(h, "Instance(s)", &format!("{z}"));
            slot(h, "Reference element");
            pick_row(h, &axle);
            slot(h, "Object to pattern");
            pick_row(h, &gap);
            press(h, "OK");
            h.run_steps(10);
        })
    }) && ok_or_log(
        h,
        &format!("Circular Pattern of {z} tooth gaps"),
        "blocks",
        "none",
    );
    eprintln!("{name} teeth {ok}");
    // Keyway 8 wide, 3.3 into the hub.
    sketch_on(h, "zx plane");
    rectangle(h, (-4.0, bore - 1.0), (4.0, bore + 3.3));
    finish_sketch(h);
    pocket(h, 12.0, false, true, &format!("{name} keyway"));
    axle
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_05_pinion() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    spur_gear(&mut h, Z1, 12.0, 0.0, "pinion");
    chamfer(
        &mut h,
        1.0,
        &[DVec3::new(-12.0 * 0.707, 10.0, -12.0 * 0.707)],
        "pinion bore",
    );
    eprintln!("pinion solids {:?}", solids(&h));
    paint(&mut h, "PartBody", "#FF8C00");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "05_pinion_iso");
    view_shot(&mut h, "Back View", "05_pinion_face");
    save_part(&mut h, &files, "Pinion");
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_06_gear() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    // Half a pitch turned, so its tooth space faces the pinion's tooth.
    let axle = spur_gear(&mut h, Z2, 14.0, PI / Z2 as f64, "gear");
    // The web: a ring 6 deep from each face, mirrored.
    let face = offset_plane(&mut h, "zx plane", 10.0);
    sketch_on(&mut h, &face);
    circle(&mut h, 0.0, 0.0, 38.0);
    circle(&mut h, 0.0, 0.0, 22.0);
    finish_sketch(&mut h);
    if pocket(&mut h, 6.0, false, false, "gear web recess") {
        let recess = newest_of(&h, "Pocket.");
        mirror_zx(&mut h, &[&recess], "gear web recess");
    }
    // Six lightening holes in the web: one Hole and a circular pattern.
    if hole(
        &mut h,
        DVec3::new(0.0, 4.0, 30.0),
        None,
        HoleSpec {
            kind: "Simple",
            diameter: 10.0,
            depth: 10.0,
            head: None,
            thread: None,
        },
        "gear web hole",
    ) {
        let web = newest_of(&h, "Hole.");
        attempt(&mut h, "Circular Pattern of the web hole", |h| {
            deselect(h);
            press(h, "Circular Pattern");
            h.run_steps(3);
            choose(h, "Parameters", "Complete crown");
            type_into(h, "Instance(s)", "6");
            slot(h, "Reference element");
            pick_row(h, &axle);
            slot(h, "Object to pattern");
            pick_row(h, &web);
            press(h, "OK");
            h.run_steps(10);
        });
        ok_or_log(
            &mut h,
            "Circular Pattern of the web hole",
            "workaround",
            "one hole",
        );
    }
    fillet(
        &mut h,
        2.0,
        &[
            DVec3::new(0.0, 4.0, 38.0 - 0.01),
            DVec3::new(0.0, 4.0, 22.0 + 0.01),
        ],
        "web recess floor",
    );
    eprintln!("gear solids {:?}", solids(&h));
    paint(&mut h, "PartBody", "#FF8C00");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "06_gear_iso");
    view_shot(&mut h, "Back View", "06_gear_face");
    save_part(&mut h, &files, "Gear");
}

// --------------------------------------------------------------- bearings

/// A deep groove ball bearing along y: the two rings by one Shaft of two
/// rectangles, the balls as a ring by a Shaft of a circle, chamfered.
pub(super) fn bearing(h: &mut H, d: f64, big_d: f64, b: f64, name: &str) {
    let (ri, ro) = (d / 2.0, big_d / 2.0);
    let w = (ro - ri) * 0.3;
    sketch_on(h, "xy plane");
    rectangle(h, (ri, -b / 2.0), (ri + w, b / 2.0));
    rectangle(h, (ro - w, -b / 2.0), (ro, b / 2.0));
    axis(h, (0.0, -30.0), (0.0, 30.0));
    finish_sketch(h);
    revolve(h, "Shaft", &format!("{name} rings"));
    sketch_on(h, "xy plane");
    let rm = (ri + ro) / 2.0;
    circle(h, rm, 0.0, (ro - ri) / 2.0 - w + 0.4);
    axis(h, (0.0, -30.0), (0.0, 30.0));
    finish_sketch(h);
    revolve(h, "Shaft", &format!("{name} balls"));
    chamfer(
        h,
        0.6,
        &[DVec3::new(0.0, b / 2.0, ro), DVec3::new(0.0, b / 2.0, ri)],
        &format!("{name} ring edges"),
    );
    eprintln!("{name} solids {:?}", solids(h));
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_07_bearings() {
    for (d, big_d, b, name) in [
        (20.0, 47.0, 14.0, "Bearing6204"),
        (25.0, 52.0, 15.0, "Bearing6205"),
    ] {
        let files = MemoryFiles::default();
        let mut h = gear_harness(&files);
        bearing(&mut h, d, big_d, b, name);
        paint(&mut h, "PartBody", "#28C8DC");
        hide_references(&mut h);
        view_shot(&mut h, "Isometric View", &format!("07_{name}_iso"));
        save_part(&mut h, &files, name);
    }
}

// ------------------------------------------------------------------- bolt

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_08_bolt() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    // Hex head 16 across flats (corners at 9.24), 6.4 high, up from xy.
    sketch_on(&mut h, "xy plane");
    press(&mut h, "Polygon");
    // Centre, then a corner (six sides by default).
    type_point(&mut h, 0.0, 0.0);
    type_point(&mut h, 9.24, 0.0);
    key(&mut h, Key::Escape);
    finish_sketch(&mut h);
    pad(&mut h, 6.4, false, false, "hex head");
    // Shank M10 x 35 down.
    sketch_on(&mut h, "xy plane");
    circle(&mut h, 0.0, 0.0, 5.0);
    finish_sketch(&mut h);
    pad(&mut h, 35.0, true, false, "shank");
    chamfer(
        &mut h,
        1.0,
        &[DVec3::new(5.0 * 0.707, 5.0 * 0.707, -35.0)],
        "bolt end",
    );
    chamfer(&mut h, 0.8, &[DVec3::new(0.0, 8.0, 6.4)], "bolt head top");
    thread(
        &mut h,
        DVec3::new(5.0 * 0.707, -5.0 * 0.707, -20.0),
        DVec3::new(1.0, 1.0, -35.0),
        26.0,
        "bolt M10",
    );
    eprintln!("bolt solids {:?}", solids(&h));
    paint(&mut h, "PartBody", "#141414");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "08_bolt_iso");
    save_part(&mut h, &files, "BoltM10x35");
}

// ---------------------------------------------------------- sheet metal

/// Starts a tool of the SHEET METAL tab, opening the tab first.
pub(super) fn sm_tool(h: &mut H, label: &str) {
    deselect(h);
    if h.query_all_by_label(label).next().is_none() {
        super::tests::choose_workbench(h, "tab_sheet_metal");
        h.run_steps(3);
    }
    press(h, label);
    h.run_steps(3);
}

/// A motor bracket in sheet metal: parameters T 3 R 3, a base wall, two
/// walls on edge (a U channel), a hole and a slot cut into the base;
/// folded and unfolded pictures.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_09_bracket() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    attempt(&mut h, "Sheet Metal Parameters T 3, R 3", |h| {
        sm_tool(h, "Sheet Metal Parameters");
        type_into(h, "Thickness", "3");
        type_into(h, "Default Bend Radius", "3");
        press(h, "OK");
        h.run_steps(3);
    });
    ok_or_log(&mut h, "Sheet Metal Parameters", "blocks", "none");
    sketch_on(&mut h, "xy plane");
    rectangle(&mut h, (0.0, 0.0), (120.0, 80.0));
    finish_sketch(&mut h);
    let sketch = newest_of(&h, "Sketch.");
    attempt(&mut h, "Wall from the rectangle", |h| {
        sm_tool(h, "Wall");
        pick_row(h, &sketch);
        press(h, "OK");
        h.run_steps(5);
    });
    ok_or_log(&mut h, "Wall", "blocks", "none");
    shot(&mut h, "bracket_a_wall");
    attempt(&mut h, "Wall On Edge on the two long edges", |h| {
        sm_tool(h, "Wall On Edge");
        type_into(h, "Height", "60");
        pick3d(h, DVec3::new(60.0, 80.0, 3.0));
        pick3d(h, DVec3::new(60.0, 0.0, 3.0));
        press(h, "OK");
        h.run_steps(5);
    });
    ok_or_log(&mut h, "Wall On Edge", "blocks", "none");
    shot(&mut h, "bracket_b_flanges");
    // Fold/Unfold: the flat pattern.
    attempt(&mut h, "Fold/Unfold", |h| {
        sm_tool(h, "Fold/Unfold");
        h.run_steps(10);
    });
    view_shot(&mut h, "Top View", "09_bracket_unfolded");
    attempt(&mut h, "Fold/Unfold again", |h| {
        sm_tool(h, "Fold/Unfold");
        h.run_steps(10);
    });
    // A Ø30 hole for the motor spigot and mounting holes: the sheet metal
    // workbench has no Cutout; Hole on the base wall instead.
    hole(
        &mut h,
        DVec3::new(60.0, 40.0, 3.0),
        None,
        HoleSpec {
            kind: "Simple",
            diameter: 30.0,
            depth: 3.0,
            head: None,
            thread: None,
        },
        "bracket spigot hole",
    );
    issue("Sheet metal | Cutout, Flange, Bend from flat, Hem | not in the ribbon (WALLS has Sheet Metal Parameters, Wall, Wall On Edge, Fold/Unfold) | workaround | Hole/Pocket after the walls (not shown flat)");
    eprintln!("bracket solids {:?}", solids(&h));
    paint(&mut h, "PartBody", "#285ADC");
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "09_bracket_iso");
    save_part(&mut h, &files, "MotorBracket");
}

// ---------------------------------------------------------------- product

const PARTS: &[&str] = &[
    "HousingLower",
    "HousingUpper",
    "InputShaft",
    "OutputShaft",
    "Pinion",
    "Gear",
    "Bearing6204",
    "Bearing6204",
    "Bearing6205",
    "Bearing6205",
    "BoltM10x35",
    "MotorBracket",
];

/// Edit Compass on the instance row `row`: turns about V by `turn`
/// degrees when not zero, then moves it to `at`.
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
    menu(h, "View", "Reset Compass");
    h.run_steps(3);
    let lang = kangal_core::i18n::Lang::En;
    if let Some(e) = h.state().session.error {
        issue(&format!(
            "Edit Compass on {row} | {} | workaround | -",
            kangal_core::i18n::tr(lang, e)
        ));
    }
}

/// Presses `label`, through its group's menu when the ribbon does not
/// show it.
pub(super) fn press_in(h: &mut H, group: &str, label: &str) {
    if h.query_all_by_label(label).next().is_none() {
        press(h, group);
    }
    press(h, label);
}

pub(super) fn place(h: &mut H, row: &str, turn: f64, at: (f64, f64, f64)) {
    attempt(h, &format!("Edit Compass on {row}"), |h| {
        compass_place(h, row, turn, at)
    });
}

/// A constraint between the elements at `first` and `second`, clicked in
/// the view; returns whether the dialog or the constraint was made.
pub(super) fn constrain(
    h: &mut H,
    tool_name: &str,
    first: DVec3,
    second: DVec3,
    value: Option<&str>,
) -> bool {
    let ok = attempt(h, &format!("{tool_name} by clicks"), |h| {
        super::harness_vice_product_tests::constrain_in(h, tool_name, first, second, false);
        if h.state().session.active_id().is_some() {
            if let Some(v) = value {
                let key = h
                    .state()
                    .session
                    .dialog()
                    .unwrap_or_default()
                    .iter()
                    .find(|f| {
                        matches!(
                            f.value,
                            kangal_core::command::FieldValue::Length(_)
                                | kangal_core::command::FieldValue::Angle(_)
                        )
                    })
                    .map(|f| f.key);
                if let Some(k) = key {
                    let label = kangal_core::i18n::tr(kangal_core::i18n::Lang::En, k).to_string();
                    type_into(h, &label, v);
                }
            }
            press(h, "OK");
            h.run_steps(5);
        }
        super::harness_vice_product_tests::update_all(h);
    });
    let ok = ok && ok_or_log(h, tool_name, "workaround", "Edit Compass");
    let n = ISSUE_PICTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    shot(
        h,
        &format!("product_step_{n:02}_{}", tool_name.replace(' ', "_")),
    );
    ok
}

/// The product: the saved parts put into a new product with Existing
/// Component, the lower housing fixed, the rest placed with constraints
/// (Coincidence, Contact, Offset, Angle), Snap and the compass; the bolt
/// put into every hole of the pattern with Reuse Pattern; Clash,
/// Sectioning and Explode; then its drawing with a bill of material and
/// balloons.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_10_product() {
    use super::harness_vice_product_tests::{existing, instances, translation, update_all};
    let files = MemoryFiles::default();
    let mut unique: Vec<&str> = PARTS.to_vec();
    unique.dedup();
    for name in &unique {
        let location = out_location(&format!("{name}.kpart"));
        match std::fs::read_to_string(&location) {
            Ok(text) => {
                files.files.borrow_mut().insert(location, text);
            }
            Err(e) => panic!("{location}: run the part trials first ({e})"),
        }
    }
    let mut h = gear_harness(&files);
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    let chosen: Vec<String> = PARTS
        .iter()
        .map(|p| out_location(&format!("{p}.kpart")))
        .collect();
    let chosen: Vec<&str> = chosen.iter().map(|s| s.as_str()).collect();
    timed("Existing Component of twelve parts", || {
        existing(&mut h, &files, "Product1", &chosen)
    });
    let names = instances(&h);
    eprintln!("instances {names:?}");
    shot(&mut h, "product_a_inserted");

    // The lower housing fixed.
    attempt(&mut h, "Fix Component on the lower housing", |h| {
        let at = scrolled_to_row(h, "HousingLower (HousingLower.1)");
        pause(h);
        click_at(h, at);
        press(h, "Fix Component");
        h.run_steps(5);
    });

    // The bits that share the origin moved out of the way first.
    place(
        &mut h,
        "BoltM10x35 (BoltM10x35.1)",
        0.0,
        (-49.0, -BOLT_Y, 140.0),
    );
    place(
        &mut h,
        "MotorBracket (MotorBracket.1)",
        0.0,
        (-60.0, -220.0, -66.0),
    );
    place(&mut h, "Bearing6204 (Bearing6204.1)", 0.0, (0.0, 37.0, 0.0));
    place(
        &mut h,
        "Bearing6204 (Bearing6204.2)",
        0.0,
        (0.0, -37.0, 0.0),
    );
    place(&mut h, "Bearing6205 (Bearing6205.1)", 0.0, (A, 37.5, 0.0));
    place(&mut h, "Bearing6205 (Bearing6205.2)", 0.0, (A, -37.5, 0.0));
    place(&mut h, "Gear (Gear.1)", 0.0, (A, 0.0, 0.0));
    // The cover lifted and moved aside, the output shaft near its seat:
    // constraints take them home.
    place(
        &mut h,
        "HousingUpper (HousingUpper.1)",
        0.0,
        (0.0, 0.0, 120.0),
    );
    place(
        &mut h,
        "OutputShaft (OutputShaft.1)",
        0.0,
        (A - 12.0, 0.0, 6.0),
    );
    view_shot(&mut h, "Isometric View", "product_b_placed");

    // Output shaft: Coincidence of its stub's axis with the lower bore.
    let stub = DVec3::new(A - 12.0, -80.0, 6.0 + 11.0);
    let bore = DVec3::new(A - 26.0 * 0.5, 44.0, -26.0 * 0.866);
    let made = constrain(&mut h, "Coincidence Constraint", stub, bore, None);
    let t = translation(&h, "OutputShaft.1");
    eprintln!("output shaft after Coincidence {t}");
    if !made || (t.x - A).abs() > 0.01 || t.z.abs() > 0.01 {
        issue(&format!(
            "Coincidence Constraint shaft stub / bore | the shaft is at {t}, (70, y, 0) expected | workaround | Edit Compass"
        ));
        place(&mut h, "OutputShaft (OutputShaft.1)", 0.0, (A, 0.0, 0.0));
    }
    // Its shoulder against the bearing: Offset 0 along y is the compass's
    // job here; Contact between the shaft end face and a plane is shown on
    // the cover instead.

    // Cover: Contact of the flange faces, Coincidence of the input bores.
    let lower_flange_top = DVec3::new(150.0, 0.0, 0.0);
    let upper_flange_bottom = DVec3::new(150.0, 0.0, 120.0);
    let c1 = constrain(
        &mut h,
        "Contact Constraint",
        upper_flange_bottom,
        lower_flange_top,
        None,
    );
    let t = translation(&h, "HousingUpper.1");
    eprintln!("cover after Contact {t} ({c1})");
    if t.length() > 0.01 {
        issue(&format!(
            "Contact Constraint flange / flange (cover lifted 120 along z) | the cover went to {t}: the plane contact also slid it in the plane, (0, 0, 0) or (0, 0, z=0 with x, y kept) expected | workaround | Edit Compass"
        ));
        place(
            &mut h,
            "HousingUpper (HousingUpper.1)",
            0.0,
            (0.0, 0.0, 0.0),
        );
    }

    // Bracket: Offset 0 of its base's top face to the housing's floor
    // (it moves 3 down) and an Angle constraint of its upright to the
    // housing's end wall.
    constrain(
        &mut h,
        "Offset Constraint",
        DVec3::new(0.0, -200.0, -63.0),
        DVec3::new(50.0, 0.0, -66.0),
        Some("0"),
    );
    constrain(
        &mut h,
        "Angle Constraint",
        DVec3::new(0.0, -160.0, -30.0),
        DVec3::new(-45.0, 0.0, -30.0),
        Some("90"),
    );
    let t = translation(&h, "MotorBracket.1");
    eprintln!("bracket at {t}");
    if (t.z + 69.0).abs() > 0.01 {
        issue(&format!(
            "Offset Constraint 0, bracket base top face / housing floor | the bracket is at {t}, z = -69 expected | workaround | Edit Compass"
        ));
    }

    // Snap: the bolt's shank axis onto the first cover hole's axis.
    attempt(&mut h, "Snap of the bolt onto the cover's bolt hole", |h| {
        deselect(h);
        press(h, "Snap");
        h.run_steps(3);
        pick3d(h, DVec3::new(-49.0 + 5.0, -BOLT_Y, 140.0 - 20.0));
        pick3d(
            h,
            DVec3::new(-49.0 + 11.0 * 0.6, -BOLT_Y - 11.0 * 0.8, 11.5),
        );
        press(h, "OK");
        h.run_steps(5);
    });
    let t = translation(&h, "BoltM10x35.1");
    eprintln!("bolt after Snap {t}");
    // Seated on the spot face (the floor of the 1 deep counterbore at z = 11).
    place(
        &mut h,
        "BoltM10x35 (BoltM10x35.1)",
        0.0,
        (BOLT_X.0, -BOLT_Y, 11.0),
    );

    // Reuse Pattern: a bolt in every hole of the cover's pattern.
    let before = instances(&h).len();
    attempt(
        &mut h,
        "Reuse Pattern of the bolt on the bolt hole pattern",
        |h| {
            deselect(h);
            press_in(h, "PRODUCT STRUCTURE", "Reuse Pattern");
            h.run_steps(3);
            pick3d(h, DVec3::new(BOLT_X.0 + 10.2, -BOLT_Y, 11.0));
            slot(h, "Component to instantiate");
            let at = scrolled_to_row(h, "BoltM10x35 (BoltM10x35.1)");
            pause(h);
            click_at(h, at);
            h.run_steps(3);
            press(h, "OK");
            h.run_steps(10);
        },
    );
    let after = instances(&h).len();
    if after != before + 3 {
        issue(&format!(
            "Reuse Pattern of the bolt | {} new instances, 3 expected | workaround | Edit Compass of copies (Copy/Paste)",
            after as i64 - before as i64
        ));
    }
    update_all(&mut h);
    hide_references(&mut h);
    view_shot(&mut h, "Isometric View", "10_gearbox_iso");
    view_shot(&mut h, "Top View", "10_gearbox_top");
    view_shot(&mut h, "Back View", "10_gearbox_side");

    // The cover hidden: the gears inside.
    attempt(&mut h, "Hide the cover", |h| {
        deselect(h);
        let at = scrolled_to_row(h, "HousingUpper (HousingUpper.1)");
        pause(h);
        click_at(h, at);
        press(h, "Hide/Show");
        h.run_steps(5);
    });
    view_shot(&mut h, "Isometric View", "10_gearbox_open_iso");
    view_shot(&mut h, "Top View", "10_gearbox_open_top");
    attempt(&mut h, "Show the cover", |h| {
        deselect(h);
        let at = scrolled_to_row(h, "HousingUpper (HousingUpper.1)");
        pause(h);
        click_at(h, at);
        press(h, "Hide/Show");
        h.run_steps(5);
    });

    // Clash: contact + clash, then a clearance of 1.
    attempt(&mut h, "Clash", |h| {
        deselect(h);
        press(h, "Clash");
        h.run_steps(3);
        let rows = timed("Clash, all components", || {
            press(h, "Apply");
            h.run_steps(30);
            let s = &h.state().session;
            s.list_rows("f_clash_results")
                .iter()
                .map(|r| s.list_row_text(r))
                .collect::<Vec<String>>()
        });
        for r in &rows {
            eprintln!("clash row: {r}");
        }
        let clashes: Vec<&String> = rows.iter().filter(|r| r.contains("Clash")).collect();
        issue(&format!(
            "Clash (all components, Contact + Clash) | {} rows, {} clashes: {:?} | not a bug | -",
            rows.len(),
            clashes.len(),
            clashes
        ));
        shot(h, "10_gearbox_clash");
        press(h, "OK");
        h.run_steps(3);
    });

    // Sectioning: through the gears (y = 0.5) and through the shaft axes
    // (z = 0.5).
    for (plane, pos, pic) in [
        ("ZX (normal Y)", "0.5", "10_gearbox_section_gears"),
        ("XY (normal Z)", "0.5", "10_gearbox_section_shafts"),
    ] {
        attempt(&mut h, &format!("Sectioning {plane} at {pos}"), |h| {
            deselect(h);
            press_in(h, "SPACE ANALYSIS", "Sectioning");
            h.run_steps(3);
            choose(h, "Plane", plane);
            type_into(h, "Position", pos);
            h.run_steps(10);
            let normal = if plane.starts_with("ZX") {
                "Back View"
            } else {
                "Top View"
            };
            press(h, normal);
            pause(h);
            press(h, "Fit All In");
            pause(h);
            shot(h, pic);
            press(h, "OK");
            h.run_steps(3);
        });
    }

    // Explode, pictured, then Cancel.
    attempt(&mut h, "Explode", |h| {
        deselect(h);
        press(h, "Explode");
        h.run_steps(10);
        type_into(h, "Spread", "1.5");
        h.run_steps(10);
        press(h, "Isometric View");
        pause(h);
        press(h, "Fit All In");
        pause(h);
        shot(h, "10_gearbox_exploded");
        press(h, "Cancel");
        h.run_steps(10);
    });

    // Save the product next to its parts.
    let location = out_location("Gearbox.kproduct");
    *files.save_as.borrow_mut() = Some(location.clone());
    menu(&mut h, "File", "Save As...");
    h.run_steps(10);
    let saved = files.files.borrow().get(&location).cloned();
    if let Some(text) = saved {
        std::fs::write(&location, text).expect("the product is written");
    } else {
        issue("Save As of the product | not saved | blocks | -");
    }

    // The assembly drawing: front and isometric views, BOM, balloons.
    assembly_drawing(&mut h);
}

pub(super) fn assembly_drawing(h: &mut H) {
    use super::harness_drawings_tests::{click_view, dialog_text, ribbon};
    let product = h.state().session.cx.doc.state.name.clone();
    attempt(h, "New Drawing A2 for the assembly", |h| {
        menu(h, "File", "New Drawing");
        h.run_steps(5);
        choose(h, "Format", "A2 ISO");
        choose(h, "Orientation", "Landscape");
        press(h, "OK");
        h.run_steps(10);
    });
    attempt(h, "Front View of the product", |h| {
        ribbon(h, "Front View");
        let row = {
            let s = &h.state().session;
            let texts: Vec<String> = s
                .list_rows("f_drw_source")
                .iter()
                .map(|r| s.list_row_text(r))
                .collect();
            texts
                .iter()
                .find(|t| t.contains(&product))
                .unwrap_or_else(|| panic!("no {product} in {texts:?}"))
                .clone()
        };
        dialog_text(h, &row);
        press(h, "OK");
        h.run_steps(5);
    });
    attempt(h, "Top projection of the product", |h| {
        ribbon(h, "Projection View");
        click_view(h, "Front view");
        choose(h, "Seen from", "Top");
        press(h, "OK");
        h.run_steps(5);
    });
    attempt(h, "Isometric View of the product", |h| {
        ribbon(h, "Isometric View");
        click_view(h, "Front view");
        press(h, "OK");
        h.run_steps(5);
    });
    attempt(h, "Bill of Material", |h| {
        ribbon(h, "Bill of Material");
        if !h.state().session.drawing_wants_point() {
            click_view(h, "Front view");
        }
        press(h, "OK");
        h.run_steps(5);
    });
    let rows = {
        let s = &h.state().session;
        s.cx.doc.drawing().and_then(|d| {
            d.active()
                .tables
                .first()
                .map(|t| format!("{:?}", t.content))
        })
    };
    eprintln!("bom {rows:?}");
    attempt(h, "Generate Balloons", |h| {
        press(h, "Fit All In");
        pause(h);
        ribbon(h, "Generate Balloons");
        click_view(h, "Front view");
        h.run_steps(5);
    });
    if trouble(h).is_some() {
        ok_or_log(h, "assembly drawing", "workaround", "-");
    }
    press(h, "Fit All In");
    pause(h);
    shot(h, "12_assembly_drawing");
}

// ---------------------------------------------------------------- drawing

/// The lower housing's manufacturing drawing: front, top and left views,
/// section A-A through the input bore, detail B of a bolt hole, a
/// dimension, a hole table; the title block reads the part number.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn gearbox_11_housing_drawing() {
    use super::harness_drawings_tests::{
        click_sheet, click_view, longest_line, on_view, ribbon, view, view_names,
    };
    let files = MemoryFiles::default();
    let location = out_location("HousingLower.kpart");
    let text = std::fs::read_to_string(&location).expect("run gearbox_01 first");
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some(location);
    let mut h = gear_harness(&files);
    menu(&mut h, "File", "Open...");
    h.run_steps(30);
    attempt(&mut h, "New Drawing A2", |h| {
        menu(h, "File", "New Drawing");
        h.run_steps(5);
        choose(h, "Format", "A2 ISO");
        choose(h, "Orientation", "Landscape");
        press(h, "OK");
        h.run_steps(10);
    });
    let mut steps: Vec<(&str, Box<dyn FnOnce(&mut H)>)> = Vec::new();
    steps.push((
        "Front View",
        Box::new(|h: &mut H| {
            ribbon(h, "Front View");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Projection View, top",
        Box::new(|h: &mut H| {
            ribbon(h, "Projection View");
            click_view(h, "Front view");
            choose(h, "Seen from", "Top");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Projection View, left",
        Box::new(|h: &mut H| {
            ribbon(h, "Projection View");
            click_view(h, "Front view");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Isometric View",
        Box::new(|h: &mut H| {
            ribbon(h, "Isometric View");
            click_view(h, "Front view");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Section View A-A through the input bore",
        Box::new(|h: &mut H| {
            ribbon(h, "Section View");
            click_view(h, "Front view");
            let a = on_view(h, "Front view", DVec3::new(0.0, 0.0, 12.0));
            let b = on_view(h, "Front view", DVec3::new(0.0, 0.0, -80.0));
            click_sheet(h, a);
            click_sheet(h, b);
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Detail View B of a bolt hole",
        Box::new(|h: &mut H| {
            ribbon(h, "Detail View");
            click_view(h, "Top view");
            let c = on_view(h, "Top view", DVec3::new(BOLT_X.0, -BOLT_Y, 0.0));
            let e = on_view(h, "Top view", DVec3::new(BOLT_X.0 + 14.0, -BOLT_Y, 0.0));
            click_sheet(h, c);
            click_sheet(h, e);
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Dimension on the longest line of the front view",
        Box::new(|h: &mut H| {
            let (a, b) = longest_line(h, "Front view").expect("a line");
            ribbon(h, "Dimensions");
            let mid = view(h, "Front view").to_sheet((a + b) / 2.0);
            click_sheet(h, mid);
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Hole Table of the top view",
        Box::new(|h: &mut H| {
            ribbon(h, "Hole Table");
            click_view(h, "Top view");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    for (what, step) in steps {
        attempt(&mut h, what, step);
        if trouble(&h).is_some() {
            ok_or_log(&mut h, what, "workaround", "left out");
        }
    }
    eprintln!("views {:?}", view_names(&h));
    press(&mut h, "Fit All In");
    pause(&mut h);
    shot(&mut h, "11_housing_drawing");
    let location = out_location("HousingLower.kdraw");
    *files.save_as.borrow_mut() = Some(location.clone());
    key_mod(&mut h, egui::Modifiers::COMMAND, Key::S);
    h.run_steps(10);
    let saved = files.files.borrow().get(&location).cloned();
    if let Some(text) = saved {
        std::fs::write(&location, text).expect("the drawing is written");
    }
}
