// SPDX-License-Identifier: AGPL-3.0-or-later
//! The study map (docs/design/study-map.md) without a window: which page is
//! in front, what the cards say, and what joining, parting and adding
//! studies does, up to the stress of a warm bar that cannot grow.

use crate::analysis::{Base, Family, ItemId, Shared, StudyKind};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::{begin_with_static_case, study_on_all};
use crate::static_case_tests::accepted;
use crate::study_map::{Card, MapEdit, SourceCard, Step, StepState};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const HEAT: &str = "temperature";

/// The first study of `ws`.
fn first(ws: &Workspace) -> ItemId {
    ws.study_map().cards[0].id
}

fn card(ws: &Workspace, id: ItemId) -> Card {
    let cards = ws.study_map().cards;
    cards.into_iter().find(|c| c.id == id).expect("a card")
}

fn state(card: &Card, step: Step) -> StepState {
    let row = card.steps.iter().find(|s| s.step == step);
    row.expect("the study has the step").state
}

fn add(ws: &mut Workspace, kind: StudyKind, after: Option<ItemId>) -> ItemId {
    let edit = MapEdit::Add {
        kind,
        after,
        at: None,
    };
    ws.map_edit(&edit).unwrap().expect("a new study")
}

/// Compute on a card, as the window does it.
fn compute(ws: &mut Workspace, id: ItemId) {
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
}

#[test]
fn an_analysis_opens_on_the_map_and_picking_leads_into_the_study() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(!ws.shows_study_map(), "a part has none");
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(LENGTH, 20.0)),
        10.0,
    );
    steel(&mut ws);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    assert!(ws.shows_study_map(), "after New Analysis");
    // The mesh needs no pick: its dialog stands over the map.
    assert!(ws.run("ana_mesh"));
    assert!(ws.shows_study_map(), "under the mesh");
    ws.set_field("f_ana_size", FieldValue::Length(8.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.shows_study_map(), "after the mesh");
    let id = first(&ws);
    assert!(ws.open_step(id, Step::Mesh));
    assert_eq!(ws.active_id(), Some("ana_mesh"));
    assert!(ws.shows_study_map());
    // Its box is there to pick another body.
    let filled = None;
    let active = true;
    ws.set_field("f_ana_body", FieldValue::Slot { filled, active });
    assert!(!ws.shows_study_map(), "a body is picked in the view");
    ws.cancel();
    assert!(ws.shows_study_map(), "nothing was picked");
    // From the ribbon it is the same: only a pick leads into the study.
    assert!(ws.run("ana_clamp"));
    assert!(!ws.shows_study_map());
    ws.cancel();
    assert!(ws.shows_study_map(), "no face was picked");
    // A support is put on a face: a click on the row leads to it.
    assert!(ws.open_step(id, Step::Supports));
    assert_eq!(ws.active_id(), Some("ana_clamp"));
    assert!(!ws.shows_study_map());
    ws.cancel();
    assert!(!ws.shows_study_map(), "the study stays open");
    assert!(ws.run("ana_map"));
    assert!(ws.shows_study_map());
    assert!(!ws.enabled("ana_map"));
}

/// What a command found is looked at in the view, wherever it was started.
#[test]
fn what_was_found_is_shown_in_the_view() {
    let mut ws = analysis_of(Made::TwoBodies);
    assert!(ws.shows_study_map(), "New Analysis ends on the map");
    assert_eq!(connections(&ws), 1);
    let found = "1 connection between the bodies";
    let id = first(&ws);
    // The line on the card shows those New Analysis found.
    assert!(ws.open_step(id, Step::Connections));
    assert!(!ws.shows_study_map());
    assert_eq!(ws.cx.selection.len(), 1);
    ws.show_study_map();
    // Found again, from the map.
    assert!(ws.run("ana_find"));
    assert!(ws.shows_study_map(), "its settings need no view");
    ws.ok();
    accepted(&ws);
    assert_eq!(ws.status_text.as_deref(), Some(found));
    assert!(!ws.shows_study_map(), "their sides are lit");
    assert_eq!(ws.cx.selection.len(), 1);
    ws.show_study_map();
    // The mesh is looked at while its dialog is open.
    assert!(ws.run("ana_make_mesh"));
    assert_eq!(ws.error, None);
    assert!(!ws.shows_study_map(), "the mesh");
    ws.cancel();
    assert!(ws.shows_study_map(), "nothing was picked");
    // So are results, also without values to read.
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    ws.show_study_map();
    assert!(ws.open_step(id, Step::Results));
    let shown = |ws: &mut Workspace, selected| {
        let field = ws
            .dialog()
            .expect("a dialog")
            .into_iter()
            .find(|f| f.key == "f_ana_show");
        let Some(FieldValue::Choice { options, .. }) = field.map(|f| f.value) else {
            panic!("no choice of what is shown");
        };
        let selected = options.iter().position(|o| *o == selected).unwrap();
        ws.set_field("f_ana_show", FieldValue::Choice { options, selected });
    };
    for what in ["ana_show_von_mises", "ana_show_mesh", "ana_show_none"] {
        shown(&mut ws, what);
        assert!(!ws.shows_study_map(), "{what}");
    }
    ws.cancel();
    assert!(ws.shows_study_map());
    assert!(ws.run("ana_solution_quality"));
    assert!(!ws.shows_study_map(), "the doubtful places");
    ws.cancel();
    assert!(ws.shows_study_map());
}

fn connections(ws: &Workspace) -> usize {
    ws.cx.doc.analysis().unwrap().connections.len()
}

#[test]
fn a_card_says_what_is_missing_and_what_came_out() {
    let mut ws = analysis_of(Made::OneBody);
    let id = first(&ws);
    let c = card(&ws, id);
    assert_eq!(state(&c, Step::Geometry), StepState::Done);
    assert_eq!(state(&c, Step::Supports), StepState::Missing);
    assert_eq!(state(&c, Step::Results), StepState::Later);
    let (step, reason) = c.reason.expect("a reason");
    assert_eq!(step, Step::Supports);
    assert!(!reason.is_empty());
    assert!(!c.computable && c.figures.is_empty());
    assert_eq!(ws.card_picture(id), None);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let c = card(&ws, id);
    assert!(c.computable && c.reason.is_none());
    assert_eq!(state(&c, Step::Solution), StepState::Ready);
    // Computed on the map, the map stays in front.
    assert!(ws.run("ana_map"));
    compute(&mut ws, id);
    assert_eq!(ws.active_id(), None);
    assert!(ws.shows_study_map());
    let c = card(&ws, id);
    assert_eq!(state(&c, Step::Results), StepState::Done);
    assert_eq!(c.figures.len(), 2, "{:?}", c.figures);
    assert!(!c.computable);
    let picture = ws.card_picture(id).expect("a picture").rgba;
    let seen = picture.chunks(4).filter(|p| p[3] == 255).count();
    // The bar goes from side to side of it, not only as a dot.
    assert!(seen > 1000, "{seen} pixels");
    let colours: std::collections::BTreeSet<_> = picture.chunks(4).collect();
    assert!(colours.len() > 50, "{} colours", colours.len());
}

/// One end warm, held between two walls: `E` times the strain it wants.
/// "Heat, then Static" by dropping a static case on the heat card.
#[test]
fn a_static_case_dropped_on_heat_takes_its_temperatures() {
    let mut ws = analysis_of(Made::OneBody);
    let heat = study_on_all(&mut ws, StudyKind::HeatSteady);
    for (x, out) in [(0.0, -DVec3::X), (LENGTH, DVec3::X)] {
        assert!(ws.run("ana_fixed_temperature"));
        click_at(&mut ws, DVec3::new(x, 10.0, 5.0), out);
        ws.set_field("f_ana_degrees", FieldValue::Number(70.0 + ZERO_CELSIUS));
        ws.ok();
        accepted(&ws);
    }
    let still = add(&mut ws, StudyKind::Static, Some(heat));
    assert_eq!(ws.current_study(), Some(still));
    // What is to be mended is said first; the wire itself is right.
    let new = card(&ws, still);
    assert_eq!(new.reason.as_ref().unwrap().0, Step::Supports);
    assert_eq!(state(&new, Step::Inputs), StepState::Waiting);
    let map = ws.study_map();
    let wire = map.wires.iter().find(|w| w.what == HEAT).expect("a wire");
    assert_eq!((wire.from, wire.to, wire.ready), (heat, still, false));
    for (at, out) in [
        (DVec3::new(0.0, 10.0, 5.0), -DVec3::X),
        (DVec3::new(LENGTH, 10.0, 5.0), DVec3::X),
        (DVec3::new(20.0, 0.0, 5.0), -DVec3::Y),
        (DVec3::new(20.0, 10.0, 0.0), -DVec3::Z),
    ] {
        assert!(ws.run("ana_slider"));
        click_at(&mut ws, at, out);
        ws.ok();
        accepted(&ws);
    }
    let waiting = card(&ws, still);
    assert!(waiting.computable, "it waits only for the heat case");
    assert_eq!(state(&waiting, Step::Inputs), StepState::Waiting);
    assert_eq!(waiting.reason.unwrap().1, "waits for Steady Heat.1");
    assert!(ws.run("ana_map"));
    // One Compute makes both.
    compute(&mut ws, still);
    assert!(ws.study_map().wires.iter().all(|w| w.ready));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(still).unwrap();
    let got = study.solution.as_ref().unwrap().as_static().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let steel = crate::analysis_state::material(a, study, source).unwrap();
    let kelvin = |c: f64| c + ZERO_CELSIUS;
    let data = steel.full_data();
    let strain = data.thermal_strain_at(kelvin(70.0), kelvin(20.0)).unwrap()[0];
    let want = steel.young_modulus * strain;
    let off = got.max_von_mises / want - 1.0;
    assert!(off.abs() < 0.005, "{} for {want}", got.max_von_mises);
    // The wire cut: the static case has nothing of the heat any more.
    let (from, to) = (heat, still);
    let cut = MapEdit::Part {
        from,
        to,
        what: HEAT,
    };
    ws.map_edit(&cut).unwrap();
    assert_eq!(
        state(&card(&ws, still), Step::Solution),
        StepState::OutOfDate
    );
    // Pulled again, and by Undo as it was.
    let join = MapEdit::Join {
        from,
        to,
        what: HEAT,
    };
    ws.map_edit(&join).unwrap();
    assert_eq!(ws.map_edit(&join), Err("err_ana_join_there"));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    assert!(ws.run("undo"));
    assert!(!ws.study_map().wires.iter().any(|w| w.what == HEAT));
}

#[test]
fn what_does_not_fit_is_refused_with_its_reason() {
    let mut ws = analysis_of(Made::OneBody);
    let one = first(&ws);
    let heat = study_on_all(&mut ws, StudyKind::HeatSteady);
    let join = |from, to, what| MapEdit::Join { from, to, what };
    let into_heat = join(one, heat, "solution");
    assert_eq!(ws.map_edit(&into_heat), Err("err_ana_join_nothing"));
    let itself = join(heat, heat, HEAT);
    assert_eq!(ws.map_edit(&itself), Err("err_ana_join_self"));
    // A case that adds up solutions has no mesh.
    let sum = add(&mut ws, StudyKind::Combined, None);
    let mesh = |to| MapEdit::Connect {
        bases: vec![Base::Mesh(1)],
        card: None,
        to,
    };
    assert_eq!(ws.map_edit(&mesh(sum)), Err("err_ana_connect_unread"));
    // What another study needs stays; a refusal changes nothing.
    ws.map_edit(&join(heat, one, HEAT)).unwrap();
    let before = ws.cx.doc.analysis().unwrap().clone();
    assert_eq!(
        ws.map_edit(&MapEdit::Remove(heat)),
        Err("err_ana_study_needed")
    );
    assert_eq!(ws.cx.doc.analysis(), Some(&before));
    // Each reason has words.
    for key in [
        "err_ana_join_nothing",
        "err_ana_join_self",
        "err_ana_connect_unread",
        "err_ana_join_open",
        "err_ana_study_needed",
        "err_ana_join_refined",
        "err_ana_no_study",
    ] {
        let text = crate::i18n::tr(ws.lang, key);
        assert!(text != key && !text.is_empty(), "{key}");
    }
}

/// The part under a new analysis, on the map and without a study.
fn new_analysis() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let corners = [DVec2::ZERO, DVec2::new(LENGTH, 20.0)];
    pad(&mut ws, false, rectangle(corners[0], corners[1]), 10.0);
    steel(&mut ws);
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    ws
}

/// It is a document like any other: it saves, opens, and says of every tool
/// that needs a study that there is none.
#[test]
fn a_new_analysis_has_no_study() {
    let mut ws = new_analysis();
    assert!(ws.shows_study_map());
    assert_eq!(ws.study_map(), Default::default());
    assert_eq!((ws.current_study(), ws.analysis_status()), (None, None));
    let bases: Vec<Step> = ws.map_sources().iter().map(|s| s.step).collect();
    assert_eq!(bases, [Step::Geometry, Step::Material, Step::Mesh]);
    for id in [
        "ana_compute",
        "ana_clamp",
        "ana_force",
        "ana_material",
        "ana_report",
    ] {
        assert!(!ws.enabled(id), "{id}");
        assert_eq!(ws.disabled_reason(id), Some("err_ana_no_study"), "{id}");
    }
    for id in ["ana_mesh", "ana_case_static", "ana_case_heat", "ana_part"] {
        assert!(ws.enabled(id), "{id}");
    }
    assert!(!ws.study_tree().is_empty() && !ws.analysis_tree().is_empty());
    assert!(ws.analysis_symbols().is_empty());
    // The mesh is set up before there is a study to use it.
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(8.0));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.meshes[0].size, Some(8.0));
    let text = ws.document_text();
    let opened = crate::doc::Document::read(&text).expect("it opens");
    assert_eq!(opened.analysis(), Some(a));
    // The first study comes alone, and undo takes it back.
    let one = add(&mut ws, StudyKind::Static, None);
    assert_eq!(ws.study_map().cards.len(), 1);
    ws.map_edit(&MapEdit::Remove(one)).unwrap();
    assert!(ws.study_map().cards.is_empty(), "the last one can go");
    assert!(ws.run("undo") && ws.run("undo"));
    assert!(ws.study_map().cards.is_empty());
}

fn led(ws: &Workspace, card: Option<ItemId>, base: Base) -> Vec<ItemId> {
    let sources = ws.study_map().sources;
    let of = |c: &SourceCard| c.id == card;
    let rows = sources.into_iter().filter(of).flat_map(|c| c.rows);
    let own = rows.filter(|r| r.base == base);
    own.flat_map(|r| r.studies).collect()
}

/// Every wire is drawn by hand; the result is that of the bar whose study
/// has all from the start.
#[test]
fn a_study_is_computed_once_all_was_led_to_it() {
    let mut known = analysis_of(Made::OneBody);
    clamp(&mut known);
    push_down(&mut known, 100.0);
    let id = first(&known);
    compute(&mut known, id);
    let mut ws = new_analysis();
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(8.0));
    ws.ok();
    let id = add(&mut ws, StudyKind::Static, None);
    assert!(ws.study_map().sources.is_empty() && ws.study_map().wires.is_empty());
    let open = [Step::Geometry, Step::Material, Step::Mesh];
    assert_eq!(ws.open_inputs(id), open);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    for step in open {
        let now = card(&ws, id);
        assert!(!now.computable, "{step:?} is missing");
        assert_eq!(state(&now, step), StepState::Missing);
        // A click on the open input lists what can go there.
        let offers = ws.offers(id, step);
        assert!(!offers.is_empty(), "{step:?}");
        ws.map_edit(&offers[0].edit).unwrap();
        assert_ne!(state(&card(&ws, id), step), StepState::Missing);
    }
    assert!(ws.open_inputs(id).is_empty());
    compute(&mut ws, id);
    let of = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        let v = a.studies[0].solution.as_ref().unwrap();
        v.as_static().unwrap().clone()
    };
    let (got, want) = (of(&ws), of(&known));
    let off = got.max_von_mises / want.max_von_mises - 1.0;
    assert!(off.abs() < 1e-9, "{off}");
    // Cut again: it is open, nothing takes its place, and no old value shows.
    let mesh = MapEdit::Disconnect(vec![(Shared::Mesh, id)]);
    ws.map_edit(&mesh).unwrap();
    assert_eq!(ws.open_inputs(id), [Step::Mesh]);
    assert!(!card(&ws, id).computable && card(&ws, id).figures.is_empty());
    assert!(ws.run("undo"));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

/// One mesh for three studies, from a card the user put there: one branch is
/// cut and the others stay. The same with a result.
#[test]
fn one_branch_is_cut_and_the_others_stay() {
    let mut ws = analysis_of(Made::OneBody);
    let one = first(&ws);
    let heat = study_on_all(&mut ws, StudyKind::HeatSteady);
    let two = study_on_all(&mut ws, StudyKind::Static);
    let base = Base::Mesh(ws.cx.doc.analysis().unwrap().meshes[0].id);
    assert_eq!(led(&ws, None, base), [one, heat, two]);
    let (rows, at) = (vec![base], [-400.0, 0.0]);
    ws.map_edit(&MapEdit::Place { rows, at }).unwrap();
    let card = ws.cx.doc.analysis().unwrap().sources[0].id;
    // The wires leave the card now; the geometry is on none.
    assert_eq!(led(&ws, Some(card), base), [one, heat, two]);
    assert_eq!(led(&ws, None, Base::Geometry), [one, heat, two]);
    let cut = MapEdit::Disconnect(vec![(Shared::Mesh, one)]);
    ws.map_edit(&cut).unwrap();
    assert_eq!(led(&ws, Some(card), base), [heat, two]);
    assert!(ws.run("undo"));
    assert_eq!(led(&ws, Some(card), base), [one, heat, two]);
    let what = HEAT;
    for to in [one, two] {
        let from = heat;
        ws.map_edit(&MapEdit::Join { from, to, what }).unwrap();
    }
    let ends = |ws: &Workspace| -> Vec<ItemId> {
        let wires = ws.study_map().wires.into_iter();
        wires.filter(|w| w.what == HEAT).map(|w| w.to).collect()
    };
    assert_eq!(ends(&ws), [one, two]);
    let (from, to) = (heat, one);
    ws.map_edit(&MapEdit::Part { from, to, what }).unwrap();
    assert_eq!(ends(&ws), [two]);
    assert!(ws.run("undo"));
    assert_eq!(ends(&ws), [one, two]);
    // The card goes with the wires that leave it.
    ws.map_edit(&MapEdit::Remove(card)).unwrap();
    assert!([one, heat, two]
        .iter()
        .all(|id| ws.open_inputs(*id) == [Step::Mesh]));
}

#[test]
fn a_study_gets_a_mesh_of_its_own() {
    let mut ws = analysis_of(Made::OneBody);
    let one = first(&ws);
    let two = study_on_all(&mut ws, StudyKind::HeatSteady);
    let (what, to) = (Shared::Mesh, two);
    ws.map_edit(&MapEdit::Own { what, to }).unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let [first, second] = [a.meshes[0].clone(), a.meshes[1].clone()];
    assert_eq!(first.size, second.size);
    assert_eq!(led(&ws, None, Base::Mesh(first.id)), [one]);
    assert_eq!(led(&ws, None, Base::Mesh(second.id)), [two]);
    let back = MapEdit::Connect {
        bases: vec![Base::Mesh(first.id)],
        card: None,
        to,
    };
    ws.map_edit(&back).unwrap();
    // The copy nobody uses is gone.
    assert_eq!(ws.cx.doc.analysis().unwrap().meshes.len(), 1);
}

/// From the ribbon: the dialog asks what the study is computed on, and takes
/// nothing by itself.
#[test]
fn the_dialog_of_a_study_connects_what_was_chosen() {
    let mut ws = analysis_of(Made::OneBody);
    study_on_all(&mut ws, StudyKind::HeatSteady);
    assert!(ws.run("ana_case_static"));
    let rows = ws.list_rows("f_ana_base").len();
    assert_eq!(rows, 4, "nothing, the part, two studies");
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    assert_eq!(ws.open_inputs(id).len(), 3);
    assert!(ws
        .cx
        .doc
        .analysis()
        .unwrap()
        .study(id)
        .unwrap()
        .inputs
        .is_empty());
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.contains("geometry") && said.contains("mesh"), "{said}");
    assert!(ws.run("ana_case_static"));
    let selected = Some(1);
    ws.set_field("f_ana_base", FieldValue::List { rows: 5, selected });
    ws.ok();
    accepted(&ws);
    assert!(ws.open_inputs(ws.current_study().unwrap()).is_empty());
}

#[test]
fn a_moved_card_keeps_its_place_and_the_solution() {
    let mut ws = analysis_of(Made::OneBody);
    let id = first(&ws);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    assert!(ws.run("ana_map"));
    compute(&mut ws, id);
    ws.map_edit(&MapEdit::Move(vec![(id, [320.0, -40.0])]))
        .unwrap();
    assert_eq!(card(&ws, id).place, Some([320.0, -40.0]));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    assert!(ws.run("undo"));
    assert_eq!(card(&ws, id).place, None);
}

#[test]
fn a_place_off_the_map_is_refused_and_in_a_file_counts_as_none() {
    let mut ws = analysis_of(Made::OneBody);
    let id = first(&ws);
    for far in [1.0e9, -1.0e300, f64::INFINITY, f64::NAN] {
        let to = MapEdit::Move(vec![(id, [0.0, far])]);
        assert_eq!(ws.map_edit(&to), Err("err_ana_map_place"));
        let new = MapEdit::Add {
            kind: StudyKind::HeatSteady,
            after: None,
            at: Some([far, 0.0]),
        };
        assert_eq!(ws.map_edit(&new), Err("err_ana_map_place"));
    }
    assert_eq!(ws.study_map().cards.len(), 1);
    let words = crate::i18n::tr(ws.lang, "err_ana_map_place");
    assert_ne!(words, "err_ana_map_place");
    // As a file from elsewhere has it: the study is there, laid out by its
    // links, and its place in the file is left alone.
    let far = Some([0.0, 3.0e9]);
    let study = ws.cx.doc.analysis_mut().and_then(|a| a.study_mut(id));
    study.expect("the study").place = far;
    assert_eq!(card(&ws, id).place, None);
    let study = ws.cx.doc.analysis().and_then(|a| a.study(id));
    assert_eq!(study.expect("the study").place, far);
}

#[test]
fn every_kind_has_a_family_a_name_and_a_question() {
    let ws = analysis_of(Made::OneBody);
    let kinds = ws.study_kinds();
    assert_eq!(kinds.len(), StudyKind::all_new().count());
    assert_eq!(kinds[0].family, Family::Structure);
    for k in &kinds {
        let family = crate::i18n::tr(ws.lang, k.family.key());
        assert_ne!(family, k.family.key());
        assert!(k.question.ends_with('?'), "{}: {}", k.name, k.question);
        assert_ne!(k.name, k.icon);
    }
}

#[test]
fn the_tree_of_a_study_shows_this_one_only() {
    let mut ws = analysis_of(Made::OneBody);
    let one = first(&ws);
    clamp(&mut ws);
    let heat = add(&mut ws, StudyKind::HeatSteady, None);
    let shows = |ws: &Workspace, text: &str| {
        let rows = ws.study_tree();
        rows.iter().any(|r| r.text.starts_with(text))
    };
    assert!(ws.open_study(one));
    assert!(shows(&ws, "Clamp.1") && shows(&ws, "Supports"));
    assert!(ws.open_study(heat));
    assert!(!shows(&ws, "Clamp.1") && !shows(&ws, "Supports"));
    // The whole of it stays readable for agents.
    let all = ws.analysis_tree();
    assert!(all.iter().any(|r| r.text.starts_with("Clamp.1")));
}

#[test]
fn the_start_menu_puts_a_study_on_the_map() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0)),
        10.0,
    );
    let kinds = |ws: &Workspace| -> Vec<&str> {
        let a = ws.cx.doc.analysis().unwrap();
        a.studies.iter().map(|s| s.kind.command()).collect()
    };
    ws.start_study(StudyKind::HeatSteady).unwrap();
    assert_eq!(kinds(&ws), ["ana_case_heat"]);
    assert!(ws.shows_study_map() && ws.active_id().is_none());
    // Only the study asked for, and it is for the user to connect it.
    assert_eq!(ws.open_inputs(first(&ws)).len(), 3);
    let part = ws.documents()[0].id;
    assert!(ws.activate_document(part));
    ws.start_study(StudyKind::Static).unwrap();
    assert_eq!(kinds(&ws), ["ana_case_static"]);
    assert_eq!(ws.study_map().cards[0].name, "Static.1");
    ws.start_study(StudyKind::HeatSteady).unwrap();
    assert_eq!(kinds(&ws).len(), 2);
    // Study Map alone changes nothing.
    let study = first(&ws);
    assert!(ws.open_study(study));
    assert!(ws.start_study_map() && ws.shows_study_map());
    assert_eq!(kinds(&ws).len(), 2);
}

/// The groups of loads follow the current case; the others stay.
#[test]
fn the_ribbon_sets_loads_of_other_cases_aside() {
    let mut ws = analysis_of(Made::OneBody);
    let aside = |ws: &Workspace| -> Vec<&'static str> {
        let groups = ws.ribbon_layout().into_iter();
        let aside = groups.filter(|g| ws.ribbon_sets_aside(g));
        aside.map(|g| g.name).collect()
    };
    let of_static = first(&ws);
    assert!(ws.choose_study(of_static));
    let hidden = aside(&ws);
    for name in [
        "tb_ana_heat",
        "tb_ana_flow",
        "tb_ana_rotor",
        "tb_ana_fatigue",
    ] {
        assert!(hidden.contains(&name), "{name} in {hidden:?}");
    }
    let always = ["tb_ana_model", "tb_ana_mesh", "tb_ana_cases"];
    for name in ["tb_ana_loads", "tb_ana_restraints", "tb_ana_solution"] {
        assert!(!hidden.contains(&name), "{name} in {hidden:?}");
    }
    let heat = add(&mut ws, StudyKind::HeatSteady, None);
    assert!(ws.choose_study(heat));
    let hidden = aside(&ws);
    assert!(!hidden.contains(&"tb_ana_heat"), "{hidden:?}");
    assert!(hidden.contains(&"tb_ana_loads"), "{hidden:?}");
    assert!(always.iter().all(|name| !hidden.contains(name)));
}
