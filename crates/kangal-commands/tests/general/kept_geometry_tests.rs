// SPDX-License-Identifier: AGPL-3.0-or-later
//! Computed geometry kept from one opening to the next
//! (docs/design/kept-geometry.md): a part opened with it is the one that is
//! computed, to the last bit, and stays so when it is edited.

use crate::build::build;
use crate::command::FieldValue;
use crate::common::builds::compare;
use crate::common::products::{bracket, id_of, insert, pad, saved_parts, Disk};
use crate::doc::{FeatureId, FeatureKind};
use crate::kept_geometry::{of_another_program, KeptGeometry, MemoryStore};
use crate::naming::SubRef;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec2;

/// A session of a program that starts: nothing in memory but `store`.
fn started(store: &MemoryStore) -> Session {
    let mut s = Session::new();
    s.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
    s
}

fn opened(store: &MemoryStore, text: &str) -> Session {
    let mut s = started(store);
    assert!(s.opened(text, Some("/work/part.kpart".into())));
    s
}

/// Closes the program: what is being written is written.
fn close(mut s: Session) {
    s.set_kept_geometry(None);
}

fn save(s: &mut Session) -> String {
    let text = s.document_text();
    s.saved("/work/part.kpart".into());
    text
}

#[track_caller]
fn assert_computed(s: &Session, what: &str) {
    if let Err(e) = compare(&s.cx.build, &build(&s.cx.doc)) {
        panic!("{what}: differs from the part computed: {e}");
    }
}

/// Three sketches, two pads, a pocket, its pattern, a fillet and a chamfer.
const BRACKET_FEATURES: usize = 9;

/// The bracket with bolt holes as a pattern, rounded edges and a
/// chamfer: booleans, dress-ups and copies one after the other.
fn finished_bracket(s: &mut Session) {
    bracket(s);
    let xy = id_of(s, "xy plane");
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(s.run("circle"));
    s.point(DVec2::new(20.0, 10.0), 0.0);
    s.point(DVec2::new(23.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.set_field("f_length2", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("rect_pattern"));
    let yz = id_of(s, "yz plane");
    s.click(yz, false);
    let two = FieldValue::Integer {
        value: 2,
        min: 1,
        max: 1000,
    };
    s.set_field("f_pat_instances1", two);
    s.set_field("f_pat_spacing1", FieldValue::Length(25.0));
    s.ok();
    assert_eq!(s.error, None);
    // The upright edges of the plate's free corners.
    for (command, x, size) in [("edge_fillet", 60.0, 4.0), ("edge_chamfer", 0.0, 1.5)] {
        s.click_empty();
        assert!(s.run(command));
        let (body, edge) = upright_edge(s, x);
        s.click_sub(body, SubRef::Edge(edge), false);
        let row = if command == "edge_fillet" {
            "f_fillet_radius"
        } else {
            "f_chamfer_length1"
        };
        s.set_field(row, FieldValue::Length(size));
        s.ok();
        assert_eq!(s.error, None, "{command}");
    }
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

/// An edge along z at `x`, y = 0.
fn upright_edge(s: &Session, x: f64) -> (FeatureId, usize) {
    let shape = &s.cx.build.shapes[0];
    let v = &shape.solid.vertices;
    let edge = shape.solid.edges.iter().position(|e| {
        let (a, b) = (v[e.start], v[e.end]);
        [a, b]
            .iter()
            .all(|p| (p.x - x).abs() < 1e-6 && p.y.abs() < 1e-6)
            && a.z != b.z
    });
    (shape.feature, edge.expect("an upright edge"))
}

#[test]
fn a_saved_part_opens_without_computing_and_edits_as_if_it_had() {
    let store = MemoryStore::default();
    let mut s = started(&store);
    finished_bracket(&mut s);
    let text = save(&mut s);
    close(s);
    let mut s = opened(&store, &text);
    assert_eq!(s.update_runs(), 0, "every result was kept");
    assert_eq!(s.update_cache().len().0, BRACKET_FEATURES);
    assert!(!s.cx.doc.is_modified());
    assert_computed(&s, "opened");
    // An edit near the end runs its feature and what follows it only.
    let radius = |s: &mut Session, value| {
        let fillet = id_of(s, "EdgeFillet.1");
        s.activate(fillet);
        s.set_field("f_fillet_radius", FieldValue::Length(value));
        s.ok();
        assert_eq!(s.error, None);
    };
    radius(&mut s, 6.0);
    assert_eq!(s.update_runs(), 2, "the fillet and the chamfer after it");
    assert_computed(&s, "after an edit at the end");
    // Names hold: a new feature on a kept face, and an edit at the start.
    pad(
        &mut s,
        true,
        |s| {
            assert!(s.run("circle"));
            s.point(DVec2::new(4.0, 20.0), 0.0);
            s.point(DVec2::new(6.0, 20.0), 0.0);
        },
        5.0,
    );
    let first = id_of(&s, "Pad.1");
    s.activate(first);
    s.set_field("f_length", FieldValue::Length(9.5));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_computed(&s, "after an edit at the start");
    // Closed without saving, the file is as before: so is what is kept.
    close(s);
    assert_eq!(opened(&store, &text).update_runs(), 0);
}

/// Every sample part, whatever kinds of features it has:
/// opened with kept geometry it is the part computed.
#[test]
fn every_sample_part_opens_as_computed() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../kangal-core/tests/samples");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "kpart"))
        .collect();
    files.sort();
    let (mut parts, mut spared) = (0, 0);
    let mut wrong = Vec::new();
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let store = MemoryStore::default();
        let mut s = opened(&store, &std::fs::read_to_string(&file).unwrap());
        // A sketch this opening moves is saved as moved: a new definition,
        // which runs once more, at the next opening.
        let moved = !s.cx.build.sketch_updates.is_empty();
        // Saved in the format of now.
        let text = save(&mut s);
        let computed = s.update_runs();
        close(s);
        let mut s = opened(&store, &text);
        if moved {
            let ran = s.cx.build.timings.features.iter().filter(|t| t.ran);
            for id in ran.map(|t| t.feature) {
                let kind = &s.cx.doc.feature(id).unwrap().kind;
                assert!(matches!(kind, FeatureKind::Sketch(_)), "{name}: {id:?}");
            }
            close(s);
            s = opened(&store, &text);
        }
        let again: Vec<&str> = run_again(&s).collect();
        if !again.is_empty() {
            wrong.push(format!("{name}: {again:?} ran again"));
        }
        if let Err(e) = compare(&s.cx.build, &build(&s.cx.doc)) {
            wrong.push(format!("{name}: {e} differs"));
        }
        parts += 1;
        spared += computed - s.update_runs();
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(parts > 50 && spared > 500, "{parts} parts, {spared} spared");
}

/// The features the opening ran.
fn run_again(s: &Session) -> impl Iterator<Item = &str> {
    let times = &s.cx.build.timings.features;
    let ran = times.iter().filter(|t| t.ran).map(|t| t.feature);
    ran.filter_map(|id| Some(s.cx.doc.feature(id)?.name.as_str()))
}

/// Whatever is wrong with the kept bytes, the part is computed.
#[test]
fn damaged_or_foreign_bytes_mean_computing() {
    let store = MemoryStore::default();
    let mut s = started(&store);
    bracket(&mut s);
    let text = save(&mut s);
    close(s);
    let whole = store.held().values().next().unwrap().1.clone();
    let mut changed = whole.clone();
    changed[whole.len() / 2] ^= 1;
    for bytes in [Vec::new(), whole[..whole.len() / 2].to_vec(), changed] {
        store.held().values_mut().for_each(|v| v.1 = bytes.clone());
        store.beside().values_mut().for_each(|v| *v = bytes.clone());
        let s = opened(&store, &text);
        assert!(s.update_runs() > 0);
        assert_computed(&s, "computed");
        assert!(s.kept_refused().is_some(), "it is said");
        close(s);
        let kept = store.held().values().next().unwrap().1.clone();
        assert_eq!(kept.len(), whole.len(), "opening it kept it again");
        // The file beside the part is still odd, the other one has it all.
        let s = opened(&store, &text);
        assert_eq!((s.update_runs(), s.kept_refused()), (0, None));
        close(s);
    }
    // Of another part (its bytes under this one's name): no key fits.
    let mut other = started(&MemoryStore::default());
    pad(
        &mut other,
        false,
        crate::common::products::circle(DVec2::ZERO, 7.0),
        3.0,
    );
    let foreign = MemoryStore::default();
    other.set_kept_geometry(Some(KeptGeometry::of_everything(foreign.clone())));
    save(&mut other);
    close(other);
    let bytes = foreign.held().values().next().unwrap().1.clone();
    store.beside().clear();
    store.held().values_mut().for_each(|v| v.1 = bytes.clone());
    assert_computed(&opened(&store, &text), "beside foreign geometry");
}

#[test]
fn the_option_switches_it_off_and_empties_the_store() {
    use crate::options::table::KEEP_GEOMETRY;
    use crate::options::RowValue;
    let store = MemoryStore::default();
    let mut s = started(&store);
    bracket(&mut s);
    let text = save(&mut s);
    let mut options = s.options().clone();
    options.set(&KEEP_GEOMETRY, &RowValue::Flag(false)).unwrap();
    s.change_options(options.clone());
    assert!(store.held().is_empty());
    save(&mut s);
    close(s);
    let mut s = started(&store);
    s.set_options(options);
    assert!(s.opened(&text, None));
    assert!(s.update_runs() > 0);
    close(s);
    assert!(store.held().is_empty(), "nothing is written");
    assert_eq!(store.beside().len(), 1, "what lies beside a part stays");
}

/// The room is turned into bytes: whatever the preferences say, it stays
/// within its limits.
#[test]
fn the_room_stays_within_its_limits() {
    use crate::options::table::KEEP_GEOMETRY_ROOM;
    use crate::options::RowValue;
    for (stored, megabytes) in [
        (1e300, 200_000),
        (-5.0, 100),
        (17_592_186_044_416.0, 200_000),
    ] {
        let read = KEEP_GEOMETRY_ROOM.read(&serde_json::json!(stored));
        assert_eq!(read, Some(RowValue::Whole(megabytes)), "{stored}");
    }
}

#[test]
fn compute_again_runs_every_feature_and_keeps_the_result() {
    let store = MemoryStore::default();
    let mut s = started(&store);
    finished_bracket(&mut s);
    let text = save(&mut s);
    close(s);
    let mut s = opened(&store, &text);
    assert!(s.run("compute_again"));
    assert_eq!(s.update_runs(), BRACKET_FEATURES as u64);
    assert!(!s.cx.doc.is_modified(), "the part is not changed");
    assert_computed(&s, "computed again");
    close(s);
    assert_eq!(opened(&store, &text).update_runs(), 0);
}

/// Everything `store` holds as a program with another kernel, whose content
/// keys are others too, would have left it.
fn of_another(store: &MemoryStore) {
    let foreign = |bytes: &mut Vec<u8>| *bytes = of_another_program(bytes).unwrap();
    store.held().values_mut().for_each(|v| foreign(&mut v.1));
    store.beside().values_mut().for_each(foreign);
}

fn set_radius(s: &mut Session, value: f64) {
    let fillet = id_of(s, "EdgeFillet.1");
    s.activate(fillet);
    s.set_field("f_fillet_radius", FieldValue::Length(value));
    s.ok();
    assert_eq!(s.error, None);
}

/// Another version of the program: the part opens as it was saved, says
/// where its shape is from, and computes what an edit changes.
#[test]
fn a_part_saved_by_another_version_opens_as_saved() {
    let store = MemoryStore::default();
    let mut s = started(&store);
    finished_bracket(&mut s);
    let text = save(&mut s);
    assert_eq!(s.made_earlier(), 0);
    close(s);
    of_another(&store);
    // The file beside the part alone, then the one of the state it was in.
    for store in [&store.sent(), &store] {
        let s = opened(store, &text);
        assert_eq!(s.update_runs(), 0);
        assert_eq!(s.made_earlier(), BRACKET_FEATURES);
        assert!(!s.cx.doc.is_modified());
        assert_computed(&s, "opened");
        close(s);
    }
    let mut s = opened(&store, &text);
    set_radius(&mut s, 6.0);
    assert_eq!(s.update_runs(), 2, "the fillet and the chamfer after it");
    assert_eq!(s.made_earlier(), BRACKET_FEATURES - 2);
    assert_computed(&s, "after an edit");
    // Saved and opened again, each result still says who made it.
    let edited = save(&mut s);
    close(s);
    let mut s = opened(&store, &edited);
    assert_eq!(s.update_runs(), 0);
    assert_eq!(s.made_earlier(), BRACKET_FEATURES - 2);
    // By wish everything is made anew, for the file as well.
    assert!(s.run("compute_again"));
    assert_eq!(s.update_runs(), BRACKET_FEATURES as u64);
    assert_eq!(s.made_earlier(), 0);
    close(s);
    let s = opened(&store.sent(), &edited);
    assert_eq!((s.update_runs(), s.made_earlier()), (0, 0));
}

/// A part whose file was changed elsewhere is not the one saved: another
/// version's results have no key that fits, and it is computed.
#[test]
fn a_changed_file_is_not_taken_for_the_saved_one() {
    let store = MemoryStore::default();
    let mut s = started(&store);
    finished_bracket(&mut s);
    save(&mut s);
    // Changed without the store.
    s.set_kept_geometry(None);
    set_radius(&mut s, 6.0);
    let changed = s.document_text();
    // By this version: only what changed is computed.
    let saved = store.sent();
    let s = opened(&saved, &changed);
    assert_eq!(s.update_runs(), 2);
    close(s);
    let old = store.sent();
    of_another(&old);
    let s = opened(&old, &changed);
    assert_eq!(s.update_runs(), BRACKET_FEATURES as u64);
    assert_eq!(s.made_earlier(), 0);
    assert_computed(&s, "computed");
}

/// The file beside the part is enough on another computer, under another
/// name too; without the setting there is none.
#[test]
fn the_shape_travels_with_the_part() {
    use crate::options::table::KEEP_BESIDE;
    use crate::options::RowValue;
    let store = MemoryStore::default();
    let mut s = started(&store);
    finished_bracket(&mut s);
    let text = save(&mut s);
    close(s);
    let there = store.sent();
    let bytes = there.beside().remove("/work/part.kgeom").unwrap();
    there.beside().insert("/mail/renamed.kgeom".into(), bytes);
    let mut s = started(&there);
    assert!(s.opened(&text, Some("/mail/renamed.kpart".into())));
    assert_eq!(s.update_runs(), 0);
    assert_computed(&s, "opened elsewhere");
    close(s);
    // Without it the part is computed, once.
    there.beside().clear();
    let s = opened(&there, &text);
    assert_eq!(s.update_runs(), BRACKET_FEATURES as u64);
    close(s);
    assert!(there.beside().is_empty(), "opening writes beside nothing");
    let mut s = opened(&there, &text);
    assert_eq!(s.update_runs(), 0);
    let mut options = s.options().clone();
    options.set(&KEEP_BESIDE, &RowValue::Flag(false)).unwrap();
    s.change_options(options);
    save(&mut s);
    close(s);
    assert!(there.beside().is_empty(), "the setting is off");
}

/// Two parts of a workspace each have their own; a copy under a new name
/// gets one too.
#[test]
fn the_documents_of_a_workspace_share_a_store() {
    let store = MemoryStore::default();
    let mut ws = Workspace::new();
    ws.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
    let mut texts = Vec::new();
    for name in ["/work/a.kpart", "/work/b.kpart"] {
        ws.new_document();
        bracket(&mut ws);
        texts.push(ws.document_text());
        ws.saved(name.into());
    }
    drop(ws);
    assert_eq!(store.held().len(), 2);
    let mut ws = Workspace::new();
    ws.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
    for (k, text) in texts.iter().enumerate() {
        assert!(ws.opened(text, Some(format!("/work/{k}.kpart"))));
        assert_eq!(ws.update_runs(), 0);
    }
}

/// An analysis computes on the shape its part was saved with, and says when an
/// earlier version made that.
#[test]
fn an_analysis_says_that_its_part_is_of_an_earlier_version() {
    let store = MemoryStore::default();
    let mut s = started(&store);
    bracket(&mut s);
    let text = save(&mut s);
    close(s);
    for foreign in [false, true] {
        if foreign {
            of_another(&store);
        }
        let mut ws = Workspace::empty();
        ws.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
        assert!(ws.opened(&text, Some("/work/part.kpart".into())));
        ws.new_analysis();
        assert!(ws.cx.doc.is_analysis());
        assert_eq!(ws.shows_earlier(), foreign);
        assert_eq!(ws.kept_by_part().0.len(), usize::from(foreign));
        ws.set_kept_geometry(None);
    }
}

/// The parts of a product come with their geometry too, also those the
/// program read as links; the instances show it as when it was computed.
#[test]
fn the_parts_of_a_product_open_without_computing() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let bolt = "/work/parts/Bolt.kpart";
    let files = ["/work/parts/Bracket.kpart", bolt, bolt];
    assert_eq!(insert(&mut ws, &disk, &files), 3);
    disk.save_as.push("/work/Top.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let store = MemoryStore::default();
    let mut open = || {
        let mut ws = Workspace::empty();
        ws.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
        let at = "/work/Top.kproduct";
        assert!(ws.opened(&disk.files[at], Some(at.into())));
        disk.serve(&mut ws);
        ws.sync_products();
        let runs: Vec<u64> = ws
            .documents()
            .iter()
            .map(|d| ws.document(d.id).unwrap())
            .filter(|s| !s.is_product())
            .map(|s| s.update_runs())
            .collect();
        let shapes = ws.cx.build.shapes.clone();
        assert!(!ws.shows_refused());
        let earlier = ws.kept_by_part().0;
        assert_eq!(ws.shows_earlier(), !earlier.is_empty());
        ws.set_kept_geometry(None);
        (runs, shapes, earlier)
    };
    let (computed, first, _) = open();
    assert!(computed.len() == 2 && computed.iter().all(|&n| n > 0));
    let (runs, second, earlier) = open();
    assert_eq!(runs, [0, 0], "both parts were kept");
    assert!(earlier.is_empty());
    of_another(&store);
    let (runs, _, earlier) = open();
    assert_eq!(runs, [0, 0], "by another version too");
    assert_eq!(earlier.len(), 2, "and it is said of both: {earlier:?}");
    assert_eq!(second.len(), 3);
    for (a, b) in first.iter().zip(&second) {
        assert_eq!(format!("{:?}", a.solid), format!("{:?}", b.solid));
        assert_eq!(a.mesh.volume().to_bits(), b.mesh.volume().to_bits());
    }
}

/// Compute Again of a product computes its parts, once each.
#[test]
fn compute_again_of_a_product_computes_its_parts() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let bolt = "/work/parts/Bolt.kpart";
    let files = ["/work/parts/Bracket.kpart", bolt, bolt];
    assert_eq!(insert(&mut ws, &disk, &files), 3);
    let runs = |ws: &Workspace| -> Vec<u64> {
        let all = ws.documents().into_iter();
        let parts = all.map(|d| ws.document(d.id).unwrap());
        parts
            .filter(|s| !s.is_product())
            .map(|s| s.cx.build.timings.features.iter().filter(|t| t.ran).count() as u64)
            .collect()
    };
    assert!(!ws.shows_earlier());
    assert!(ws.run("compute_again"));
    assert!(runs(&ws).iter().filter(|n| **n > 0).count() >= 2);
    assert_eq!(ws.cx.build.shapes.len(), 3);
}

/// A window that computes beside itself: opening a product comes back before
/// a part of it is computed, and the parts come one after the other; with
/// their geometry kept nothing is left to compute.
#[test]
fn a_product_is_shown_before_its_parts_are_computed() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let bolt = "/work/parts/Bolt.kpart";
    let files = ["/work/parts/Bracket.kpart", bolt, bolt];
    assert_eq!(insert(&mut ws, &disk, &files), 3);
    let whole = ws.cx.build.shapes.clone();
    disk.save_as.push("/work/Top.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let store = MemoryStore::default();
    let mut open = || {
        let mut ws = Workspace::empty();
        ws.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
        ws.set_computes_beside(Some(std::sync::Arc::new(|| {})));
        let at = "/work/Top.kproduct";
        assert!(ws.opened(&disk.files[at], Some(at.into())));
        disk.serve(&mut ws);
        ws
    };
    let runs = |ws: &Workspace| -> Vec<u64> {
        let all = ws.documents().into_iter();
        let parts = all.map(|d| ws.document(d.id).unwrap());
        parts
            .filter(|s| !s.is_product())
            .map(|s| s.update_runs())
            .collect()
    };
    let mut ws = open();
    assert_eq!(runs(&ws), [0, 0], "open, and nothing computed");
    assert!(ws.fills() && ws.cx.build.shapes.is_empty());
    ws.wait_filling(true, None);
    assert!(!ws.fills());
    assert!(runs(&ws).iter().all(|&n| n > 0));
    let shown = &ws.cx.build.shapes;
    assert_eq!(shown.len(), 3);
    for (a, b) in whole.iter().zip(shown) {
        assert_eq!(format!("{:?}", a.solid), format!("{:?}", b.solid));
    }
    assert!(ws.documents().iter().all(|d| !d.modified));
    ws.set_kept_geometry(None);
    // What was computed beside was kept as well.
    let mut ws = open();
    assert!(!ws.fills());
    assert_eq!(runs(&ws), [0, 0]);
    assert_eq!(ws.cx.build.shapes.len(), 3);
    ws.set_kept_geometry(None);
}

/// A part changed while it is computed beside the window ends as if it had
/// been computed at once; Cancel leaves the rest for Update.
#[test]
fn a_part_still_being_computed_can_be_edited_and_stopped() {
    let store = MemoryStore::default();
    let mut s = started(&store);
    finished_bracket(&mut s);
    let text = save(&mut s);
    close(s);
    let open = || {
        let mut ws = Workspace::empty();
        ws.set_computes_beside(Some(std::sync::Arc::new(|| {})));
        assert!(ws.opened(&text, Some("/work/part.kpart".into())));
        assert!(ws.waits_for_geometry());
        assert_eq!(ws.update_runs(), 0);
        ws
    };
    let mut ws = open();
    ws.start_filling();
    let plate = id_of(&ws, "Pad.1");
    if let Some(FeatureKind::Pad(p)) = ws.cx.doc.feature_mut(plate).map(|f| &mut f.kind) {
        p.first.length += 2.0;
    }
    ws.refresh();
    assert!(
        ws.waits_for_geometry(),
        "nothing is computed in this thread"
    );
    ws.wait_filling(false, None);
    assert!(!ws.fills() && !ws.needs_update());
    assert_computed(&ws, "edited meanwhile");
    assert!(ws.cx.doc.is_modified());
    let mut ws = open();
    ws.start_filling();
    ws.stop_filling();
    ws.wait_filling(false, None);
    assert!(!ws.fills());
    // It may have been done before it was stopped.
    assert!(ws.needs_update() || ws.update_runs() == BRACKET_FEATURES as u64);
    ws.run("update");
    assert!(!ws.needs_update());
    assert_computed(&ws, "after Update");
}
