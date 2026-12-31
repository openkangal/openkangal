// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several cases in one analysis (docs/design/analysis-document.md), as a
//! user works: the bracket of session_static_case_tests.rs with a second
//! static case and a frequency case, computed on one mesh, saved with the
//! results file and opened again; then the part changes. Damaged results
//! files, sensors, symbols and the report on the same bracket.

use super::static_case_tests::{
    accepted, bracket_and_analysis, click_faces, plate_top, set_up, solve, tree_row,
};
use crate::analysis::StudyKind;
use crate::analysis_state::Status;
use crate::command::{FieldValue, FileRequest, SymbolKind};
use crate::common::products::id_of;
use crate::common::studies::begin_study;
use crate::i18n::{tr, Lang};
use crate::workspace::{ResultsFile, Workspace};

const PART: &str = "/work/Bracket.kpart";
const ANALYSIS: &str = "/work/Bracket analysis.kanalysis";

/// Saves the active document at `at`: its text, and the results file asked
/// for. The first save tells the document where its part is, which asks for
/// a second one.
fn save_at(ws: &mut Workspace, at: &str) -> (String, Option<Vec<u8>>) {
    assert!(ws.run("save_as"));
    let (mut text, mut results) = (None, None);
    while let Some(request) = ws.take_file_request() {
        assert!(matches!(request, FileRequest::Save { .. }), "{request:?}");
        text = Some(ws.file_session().document_text());
        ws.saved(at.to_owned());
        while let Some(file) = ws.take_results_file() {
            let ResultsFile::Write { location, bytes } = file else {
                panic!("{file:?}");
            };
            assert_eq!(location, "/work/Bracket analysis.kresults");
            results = Some(bytes);
        }
    }
    (text.expect("a save"), results)
}

/// Closes the analysis and opens `text` again with `results` beside it.
fn reopen(ws: &mut Workspace, text: &str, results: Option<&[u8]>) {
    assert!(!ws.cx.doc.is_modified(), "nothing to save before the close");
    assert!(ws.run("close"));
    let id = ws
        .open_document(text, Some(ANALYSIS.into()))
        .expect("opens");
    let Some(ResultsFile::Read { document, location }) = ws.take_results_file() else {
        panic!("no read");
    };
    assert_eq!(document, id);
    assert_eq!(location, "/work/Bracket analysis.kresults");
    ws.results_read(document, results);
    ws.sync_products();
    assert_eq!(ws.error, None);
}

/// The row of `text` in the list `key` of the dialog, chosen; or the choice of
/// these words, where `key` offers a few.
pub(crate) fn choose(ws: &mut Workspace, key: &'static str, text: &str) {
    if let Some(FieldValue::Choice { options, .. }) = ws.dialog_row(key).map(|f| f.value) {
        let mut words = options.iter().map(|o| tr(Lang::En, o));
        let selected = words.position(|w| w.starts_with(text));
        let selected = selected.unwrap_or_else(|| panic!("no {text} in {key}: {options:?}"));
        ws.set_field(key, FieldValue::Choice { options, selected });
        return;
    }
    let rows = ws.list_rows(key);
    let is = |r: &crate::command::ListRow| r.text.as_deref().is_some_and(|t| t.starts_with(text));
    let selected = rows.iter().position(is);
    assert!(selected.is_some(), "no {text} in {key}");
    let rows = rows.len();
    ws.set_field(key, FieldValue::List { rows, selected });
}

/// Is there a picture in Results of the case `name`?
fn pictured(ws: &mut Workspace, name: &str) -> bool {
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(ws, "f_ana_cases", name);
    }
    let shown = ws.preview.is_some();
    let fields = ws.dialog().unwrap();
    assert_eq!(fields.iter().any(|f| f.key == "f_ana_show"), shown);
    ws.cancel();
    shown
}

#[test]
fn two_static_cases_and_a_frequency_case_share_a_mesh() {
    let (mut ws, part, ana) = bracket_and_analysis(true);
    ws.activate_document(part);
    save_at(&mut ws, PART);
    ws.activate_document(ana);
    set_up(&mut ws, 0.5);
    let first = ws.current_study().unwrap();

    // A second static case with the same clamp and load, then a force on
    // top of it.
    assert!(begin_study(&mut ws, "ana_case_static"));
    assert_eq!(ws.field_text("f_ana_case_name"), "Static.2");
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.ok();
    accepted(&ws);
    let second = ws.current_study().unwrap();
    assert_ne!(first, second);
    assert!(tree_row(&ws, "Static.2").current);
    assert!(ws.run("ana_force"));
    let top = plate_top(&ws);
    click_faces(&mut ws, &[top]);
    ws.set_field("f_ana_force_x", FieldValue::Number(400.0));
    ws.ok();
    accepted(&ws);
    // A frequency case, held by the same clamp; loads are not copied.
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    let modes = |v| FieldValue::Integer {
        value: v,
        min: 1,
        max: StudyKind::MOST_MODES as i64,
    };
    assert!(ws.dialog().unwrap().iter().any(|f| f.value == modes(10)));
    ws.set_field("f_ana_modes", modes(4));
    choose(&mut ws, "f_ana_copy", "Static.2");
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap().clone();
    let names: Vec<&str> = a.studies.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Static.1", "Static.2", "Natural Frequencies.1"]);
    assert_eq!(a.studies[0].loads.len(), 1);
    assert_eq!(a.studies[1].loads.len(), 2);
    assert!(a.studies[2].loads.is_empty());
    assert_eq!(a.studies[2].restraints.len(), 1);
    assert!(a.studies.iter().all(|s| s.mesh == a.meshes[0].id));
    tree_row(&ws, "Restraints.3");

    // All of them, one undo step.
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    let solved = ws.cx.doc.analysis().unwrap().clone();
    let of = |i: usize| solved.studies[i].solution.as_ref().unwrap();
    assert_eq!(of(0).nodes, of(1).nodes);
    assert_eq!(of(0).nodes, of(2).nodes, "one mesh");
    let [one, two] = [0, 1].map(|i| of(i).as_static().unwrap().clone());
    assert!((one.reaction[2] - 1150.0).abs() < 0.5);
    assert!(two.max_displacement != one.max_displacement);
    let tones = of(2).as_frequency().unwrap();
    assert_eq!(tones.modes.len(), 4);
    assert!(tones.modes[0].frequency > 1.0, "held: no rigid motion");
    let rising = |w: &[crate::analysis::ModeValue]| w[0].frequency <= w[1].frequency;
    assert!(tones.modes.windows(2).all(rising));
    tree_row(&ws, "Mode 4");
    for name in names {
        assert!(pictured(&mut ws, name), "{name}");
    }

    // Saved and opened: values and pictures without another Compute.
    let (text, results) = save_at(&mut ws, ANALYSIS);
    let results = results.expect("a results file");
    reopen(&mut ws, &text, Some(&results));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    // With the elements inside, for cuts and for the next load.
    let mesh = &ws.cx.analysis.mesh.as_ref().expect("the volume mesh").1;
    assert_eq!(mesh.nodes(), of(0).nodes);
    assert_eq!(mesh.elements(), of(0).elements);
    let opened = ws.cx.doc.analysis().unwrap();
    assert_eq!(opened.studies, solved.studies);
    let part_at = opened.document.as_ref().unwrap().path.as_deref();
    assert_eq!(part_at, Some("Bracket.kpart"));
    assert!(pictured(&mut ws, "Static.2"));
    assert!(pictured(&mut ws, "Natural Frequencies.1"));

    // A thicker plate: nothing of the old part is shown as current.
    ws.activate_document(part);
    let plate = id_of(&ws, "Pad.1");
    ws.activate(plate);
    ws.set_field("f_length", FieldValue::Length(10.0));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.activate_document(ana_of(&ws));
    ws.sync_products();
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    assert!(!ws.enabled("ana_results"));
    // Saved in this state the old pictures are not written as current, and
    // the ones beside the file stay out of date when it opens.
    let (text, _) = save_at(&mut ws, ANALYSIS);
    reopen(&mut ws, &text, Some(&results));
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    assert!(!ws.enabled("ana_results"));
}

fn ana_of(ws: &Workspace) -> crate::workspace::DocumentId {
    let kind = crate::workspace::DocumentKind::Analysis;
    let found = ws.documents().into_iter().find(|d| d.kind == kind);
    found.expect("the analysis").id
}

#[test]
fn a_damaged_or_foreign_results_file_only_means_no_pictures() {
    let (mut ws, part, ana) = bracket_and_analysis(true);
    ws.activate_document(part);
    save_at(&mut ws, PART);
    ws.activate_document(ana);
    set_up(&mut ws, 0.5);
    solve(&mut ws);
    let (text, results) = save_at(&mut ws, ANALYSIS);
    let results = results.unwrap();
    let mut flipped = results.clone();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 0x55;
    let cut = &results[..results.len() - 7];
    for damaged in [None, Some(&b"{}"[..]), Some(cut), Some(&flipped)] {
        reopen(&mut ws, &text, damaged);
        // The values are the document's; only the picture is missing.
        assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
        assert!(!pictured(&mut ws, "Static.1"));
        let notes = crate::rotor_tests::notes_of_results(&mut ws);
        assert_eq!(notes, ["ana_note_no_fields"], "that is told");
    }
    reopen(&mut ws, &text, Some(&results));
    assert!(pictured(&mut ws, "Static.1"));
}

#[test]
fn symbols_stay_on_the_faces_and_edit_their_item() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    assert!(ws.analysis_symbols().is_empty());
    set_up(&mut ws, 0.5);
    let symbols = ws.analysis_symbols();
    let kinds: Vec<SymbolKind> = symbols.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [SymbolKind::Restraint, SymbolKind::Load]);
    // Spread over the plate, not one arrow at an edge, and outside of it.
    let tips: Vec<glam::DVec3> = (symbols[1].lines.iter().map(|l| l[1]))
        .filter(|p| (p.z - 8.0).abs() < 1e-6)
        .collect();
    let x = |f: fn(f64, f64) -> f64, from| tips.iter().map(|p| p.x).fold(from, f);
    assert!(tips.len() >= 6, "{}", tips.len());
    assert!(x(f64::max, 0.0) - x(f64::min, 60.0) > 25.0);
    // A double-click on one is Definition of its item.
    let item = symbols[1].item.expect("it stands for the pressure");
    ws.click(item, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_pressure"));
    ws.set_field("f_ana_pressure", FieldValue::Number(-1.0));
    // Its symbols follow the dialog, once: pulling now.
    let symbols = ws.analysis_symbols();
    let loads: Vec<_> = (symbols.iter().filter(|s| s.kind == SymbolKind::Load)).collect();
    assert_eq!(loads.len(), 1);
    assert!(loads[0].lines[0][1].z > 8.1);
    ws.cancel();
    // Another case has its own.
    assert!(begin_study(&mut ws, "ana_case_static"));
    ws.ok();
    accepted(&ws);
    assert!(ws.analysis_symbols().is_empty());
    let first = tree_row(&ws, "Static.1").item.unwrap();
    ws.click(first, false);
    assert_eq!(ws.analysis_symbols().len(), 2);
}

#[test]
fn a_sensor_watches_the_mass_and_the_report_tells_all() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    assert!(ws.run("ana_sensor"));
    choose(&mut ws, "f_ana_sensor", "Mass");
    ws.ok();
    accepted(&ws);
    // The mass needs no Compute.
    assert!(tree_row(&ws, "Mass.1").text.ends_with(" kg"));
    let report = |ws: &mut Workspace| {
        assert!(ws.run("ana_report"));
        ws.ok();
        accepted(ws);
        let Some(FileRequest::Export {
            extension, bytes, ..
        }) = ws.take_file_request()
        else {
            panic!("no report");
        };
        assert_eq!(extension, "html");
        String::from_utf8(bytes).unwrap()
    };
    // Not computed: the inputs, no value and no picture of a result.
    let before = report(&mut ws);
    assert!(before.contains("Clamp.1") && before.contains("Steel"));
    assert!(before.contains("note critical"));
    // Values nobody has compared with a source are named with the material.
    assert!(before.contains("Steel: still to be checked with a data sheet: "));
    // Only where it is held and loaded can be drawn.
    assert_eq!(before.matches("<img").count(), 2);
    assert!(!before.contains("Largest von Mises"));
    solve(&mut ws);
    let after = report(&mut ws);
    assert!(!after.contains("note critical"));
    assert_eq!(after.matches("data:image/png;base64,").count(), 4);
    assert!(!after.contains("ana_"), "every text key has a text");
    assert!(!after.contains("https:") && !after.contains("src=\"http"));
}

/// A file with a load its case cannot take: it opens with its solution. Only a
/// new Compute stops, names the load and takes it out.
#[test]
fn a_load_a_case_cannot_take_leaves_its_stored_solution() {
    let (mut ws, part, ana) = bracket_and_analysis(true);
    ws.activate_document(part);
    save_at(&mut ws, PART);
    ws.activate_document(ana);
    set_up(&mut ws, 0.5);
    let values = solve(&mut ws);
    let mut old = ws.cx.doc.analysis().unwrap().clone();
    let mut load = old.studies[0].loads[0].clone();
    (load.id, load.name) = (old.next_id, "Fixed Temperature.1".into());
    load.what = crate::analysis::Load::FixedTemperature(300.0);
    old.next_id += 1;
    old.studies[0].loads.push(load);
    let source = ws.cx.analysis.source.clone().unwrap();
    let stamp = crate::analysis_state::stamp(&old, &old.studies[0], &source);
    // A file that lets it stand there.
    let study = &mut old.studies[0];
    let kept = ws.cx.analysis.results.get_mut(&study.id).unwrap();
    kept.0.clone_from(&stamp);
    study.solution.as_mut().unwrap().stamp = stamp;
    *ws.cx.doc.analysis_mut().unwrap() = old;

    let (text, results) = save_at(&mut ws, ANALYSIS);
    reopen(&mut ws, &text, results.as_deref());
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let stored = |ws: &Workspace| {
        let study = &ws.cx.doc.analysis().unwrap().studies[0];
        (study.loads.len(), study.solution.clone().unwrap())
    };
    let (loads, solution) = stored(&ws);
    assert_eq!((loads, solution.as_static()), (2, Some(&values)));
    assert!(pictured(&mut ws, "Static.1"));
    let row = tree_row(&ws, "Fixed Temperature.1");
    assert!(row.note.unwrap().contains("cannot act"));

    assert!(ws.run("ana_compute"));
    let said = |ws: &Workspace| {
        let rows = ws.list_rows("f_ana_notes").into_iter();
        let mut texts = rows.filter_map(|r| r.text);
        texts.any(|t| t.contains("Fixed Temperature.1"))
    };
    assert!(said(&ws));
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_compute"), "nothing is computed");
    assert_eq!(stored(&ws), (2, solution.clone()));
    ws.press("f_ana_take_out");
    assert_eq!(ws.active_id(), Some("ana_compute"));
    assert!(!said(&ws));
    ws.cancel();
    assert_eq!(stored(&ws).0, 1);
    assert!(ws.run("undo"));
    assert_eq!(stored(&ws), (2, solution));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}
