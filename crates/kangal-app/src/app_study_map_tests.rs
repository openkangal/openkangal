// SPDX-License-Identifier: AGPL-3.0-or-later
//! The study map in the window (docs/design/study-map.md): an empty map, a
//! study and what it is computed on dragged onto it, wires pulled and cut, a
//! card moved, and the refusal in words.

use super::harness_parts_tests::right_click;
use super::tests::{click_at, drag, harness_sized, press};
use super::{assembly_tests, App};
use crate::files::MemoryFiles;
use eframe::egui::{self, vec2, Pos2, Rect};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kangal_core::analysis::{ItemId, StudyKind};
use kangal_core::study_map::{MapEdit, Step};
use kangal_core::DVec2;

type H = Harness<'static, App>;

const SIZE: egui::Vec2 = vec2(1400.0, 900.0);
/// All families of the list and two rows of cards are in sight.
const LARGE: egui::Vec2 = vec2(1600.0, 1200.0);
const STATIC: &str = "Static: Does it hold, and how far does it bend?";

/// A new analysis of a plate, its first dialog closed: the map is empty.
pub(super) fn empty_analysis(h: &mut H) {
    let v = DVec2::new;
    let text = assembly_tests::part_text("Beam", &[(false, v(0.0, 0.0), v(100.0, 20.0), 10.0)]);
    let at = Some("/work/Beam.kpart".to_owned());
    assert!(h.state_mut().session.opened(&text, at));
    h.run_steps(3);
    assert!(h.state_mut().session.run("new_analysis"));
    h.run_steps(3);
    h.state_mut().session.ok();
    h.run_steps(5);
}

/// A study of `kind` on all there is to compute on.
pub(super) fn study_on_all(h: &mut H, kind: StudyKind) -> ItemId {
    let s = &mut h.state_mut().session;
    let (after, at) = (None, None);
    let made = s.map_edit(&MapEdit::Add { kind, after, at });
    let to = made.expect("a study can be added").expect("its id");
    let connect = MapEdit::Connect {
        bases: s.cx.doc.analysis().unwrap().bases(),
        card: None,
        to,
    };
    s.map_edit(&connect).expect("all of it is connected");
    h.run_steps(5);
    to
}

/// The same with a static study on the plate.
pub(super) fn analysis(h: &mut H) {
    empty_analysis(h);
    study_on_all(h, StudyKind::Static);
}

fn window() -> H {
    window_of(SIZE)
}

fn window_of(size: egui::Vec2) -> H {
    let mut h = harness_sized(MemoryFiles::default(), size);
    analysis(&mut h);
    h
}

/// Where the widget with this name is.
pub(super) fn rect(h: &H, label: &str) -> Rect {
    h.get_by_label(label).rect()
}

/// Where the kind `label` stands at the left: the list is longer than the
/// window, so it is searched for by its name.
fn kind(h: &mut H, label: &str) -> egui::Pos2 {
    let name = label.split(':').next().unwrap_or(label);
    h.state_mut().study_map.search = name.to_owned();
    h.run_steps(3);
    rect(h, label).center()
}

fn results(h: &H) -> Vec<&'static str> {
    let wires = h.state().session.study_map().wires;
    wires.into_iter().map(|w| w.what).collect()
}

fn source_card(h: &H) -> Rect {
    let button = egui::Role::Button;
    h.get_by_role_and_label(button, "Computed on").rect()
}

/// The inputs of the only study that nothing goes into.
fn open_inputs(h: &H) -> Vec<Step> {
    let s = &h.state().session;
    s.open_inputs(s.study_map().cards[0].id)
}

/// Everything is put on an empty map and connected with the mouse; what is
/// cut again stays open.
#[test]
fn a_study_is_put_on_the_empty_map_and_connected_by_hand() {
    let mut h = harness_sized(MemoryFiles::default(), SIZE);
    empty_analysis(&mut h);
    let map = |h: &H| h.state().session.study_map();
    assert_eq!(map(&h), Default::default(), "nothing comes by itself");
    let middle = h.state().study_map.rect.expect("the map is drawn").center();
    // The list is long: the study is searched for, as a user would.
    let still = kind(&mut h, STATIC);
    drag(&mut h, still, middle);
    assert_eq!(map(&h).cards.len(), 1);
    assert!(map(&h).sources.is_empty());
    assert_eq!(
        open_inputs(&h),
        [Step::Geometry, Step::Material, Step::Mesh]
    );
    // What it is computed on, as a card left of it.
    // Its words are a label of their own within the row.
    let all = h.get_by_role_and_label(egui::Role::Button, "All of it");
    let all = all.rect().center();
    let left = rect(&h, "Static.1").left_center() - vec2(180.0, 60.0);
    drag(&mut h, all, left);
    assert_eq!(map(&h).sources.len(), 1);
    assert_eq!(open_inputs(&h).len(), 3, "it lies there and leads nowhere");
    let card = source_card(&h);
    let dot = |h: &H, row: usize| {
        let on = h.state().session.study_map().sources[0].rows[row].clone();
        let name = format!("Computed on {} {}", on.name, on.text);
        rect(h, &name).right_center() - vec2(3.0, 0.0)
    };
    assert!(card.contains(dot(&h, 0)));
    for (row, left) in [(0, 2), (2, 1)] {
        let to = rect(&h, "Static.1").center_top() + vec2(0.0, 8.0);
        let from = dot(&h, row);
        drag(&mut h, from, to);
        assert_eq!(open_inputs(&h).len(), left);
    }
    assert_eq!(open_inputs(&h), [Step::Material]);
    // The open input offers what could go there.
    let at = rect(&h, "Static.1 Material").center();
    click_at(&mut h, at);
    h.run_steps(3);
    let offers = &map(&h).cards[0];
    let offer = h.state().session.offers(offers.id, Step::Material)[0]
        .name
        .clone();
    // The same words stand in the list at the left.
    let page = h.state().study_map.rect.expect("the map is drawn");
    let named = h.get_all_by_label(&offer);
    let places: Vec<Pos2> = named.map(|n| n.rect().center()).collect();
    let at = places.iter().find(|p| page.contains(**p));
    let at = *at.expect("it is offered");
    click_at(&mut h, at);
    h.run_steps(3);
    assert!(open_inputs(&h).is_empty());
    // A wire is cut: nothing takes its place.
    let id = map(&h).cards[0].id;
    let grip = branch(&way(&h, id, "mesh"));
    right_click(&mut h, grip);
    press(&mut h, "Cut Wire");
    h.run_steps(3);
    assert_eq!(open_inputs(&h), [Step::Mesh]);
}

/// One family of kinds is open at a time; a search opens all it finds.
#[test]
fn the_families_of_the_list_open_and_close() {
    use egui::Role;
    let mut h = window_of(LARGE);
    let bend = "Buckling";
    let heat = "Steady Heat";
    let shows = |h: &H, name: &str| {
        let kinds = h.state().session.study_kinds();
        let kind = kinds.iter().find(|k| k.name == name).expect("a kind");
        let label = format!("{}: {}", kind.name, kind.question);
        h.query_by_role_and_label(Role::Button, &label).is_some()
    };
    assert!(shows(&h, bend) && !shows(&h, heat));
    let click = |h: &mut H, name: &str| {
        // Left of the map: a group of the ribbon may have the same name.
        let map = h.state().study_map.rect.expect("the map is drawn");
        let family = |h: &H| {
            let mut named = h.get_all_by_role_and_label(Role::Button, name);
            let beside = |p: Pos2| p.x < map.left() && p.y > map.top();
            let node = named.find(|n| beside(n.rect().center()));
            let node = node.expect("a family");
            // The open family may be longer than the list is high.
            node.scroll_to_me();
            node.rect().center()
        };
        family(h);
        h.run_steps(3);
        let at = family(h);
        click_at(h, at);
        h.run_steps(3);
    };
    click(&mut h, "HEAT");
    assert!(!shows(&h, bend) && shows(&h, heat), "the other one closed");
    click(&mut h, "HEAT");
    assert!(!shows(&h, bend) && !shows(&h, heat));
    h.state_mut().study_map.search = "in".to_owned();
    h.run_steps(3);
    assert!(shows(&h, bend) && shows(&h, heat));
}

#[test]
fn two_clicks_lead_into_a_new_static_study() {
    let mut h = window();
    assert!(h.state().session.shows_study_map());
    assert_eq!(h.state().session.study_map().cards.len(), 1);
    let at = rect(&h, "Static.1 Supports").center();
    click_at(&mut h, at);
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.active_id(), Some("ana_clamp"));
    assert!(!s.shows_study_map(), "the part is there to pick on");
}

#[test]
fn a_kind_dropped_on_a_card_goes_on_from_it() {
    let mut h = window();
    let heat = kind(&mut h, "Steady Heat: How hot does it get in the end?");
    click_at(&mut h, heat);
    click_at(&mut h, heat);
    h.run_steps(5);
    assert_eq!(h.state().session.study_map().cards.len(), 2);
    // The new card is wholly in sight, down to its buttons.
    let compute = rect(&h, "Steady Heat.1 Compute");
    let map = h.state().study_map.rect.expect("the map is drawn");
    assert!(map.contains_rect(compute), "{compute:?} in {map:?}");
    // Whichever row it is let go on: one result fits, so it is joined.
    // A temperature goes from the new card into the static one.
    let from = rect(&h, "Steady Heat.1 Results").center();
    let to = rect(&h, "Static.1 Loads").center();
    drag(&mut h, from, to);
    assert_eq!(results(&h), ["temperature"]);
    // The other way there is nothing to give, and it says so.
    drag(&mut h, to, from);
    assert_eq!(results(&h).len(), 1);
    let kind = kind(&mut h, STATIC);
    let onto = rect(&h, "Steady Heat.1 Mesh").center();
    drag(&mut h, kind, onto);
    assert_eq!(h.state().session.study_map().cards.len(), 3);
    assert_eq!(results(&h).len(), 2);
    let study = rect(&h, "Static.1 Results").center();
    let heat = rect(&h, "Steady Heat.1 Mesh").center();
    drag(&mut h, study, heat);
    let message = h.state().study_map.message.clone();
    assert!(message.is_some_and(|m| !m.0.is_empty() && !m.0.starts_with("err_")));
}

/// The way of the wire into study `to` on screen.
fn way(h: &H, to: ItemId, what: &'static str) -> Vec<Pos2> {
    let way = h.state().study_map.way(to, what);
    way.unwrap_or_else(|| panic!("no {what:?} into {to}"))
}

/// The middle of the last piece of a wire: there it is a branch alone.
fn branch(way: &[Pos2]) -> Pos2 {
    way[way.len() - 2].lerp(way[way.len() - 1], 0.5)
}

/// The names and numbers of the studies.
fn studies(h: &H) -> Vec<(String, ItemId)> {
    let cards = h.state().session.study_map().cards;
    cards.into_iter().map(|c| (c.name, c.id)).collect()
}

fn is_clear(h: &H, way: &[Pos2]) -> bool {
    studies(h).iter().all(|(name, _)| {
        let card = rect(h, name).shrink(1.0);
        let inside = |p: &[Pos2]| (0..=30).any(|i| card.contains(p[0].lerp(p[1], i as f32 / 30.0)));
        !way.windows(2).any(inside)
    })
}

/// The static case is there first and takes what the heat case gives: no
/// wire goes behind a card, wherever the two stand.
#[test]
fn no_wire_goes_behind_a_card() {
    let mut h = window_of(LARGE);
    study_on_all(&mut h, StudyKind::HeatSteady);
    let from = rect(&h, "Steady Heat.1 Results").center();
    let to = rect(&h, "Static.1 Loads").center();
    drag(&mut h, from, to);
    let arrange = rect(&h, "Arrange").center();
    click_at(&mut h, arrange);
    h.run_steps(5);
    let ids = studies(&h);
    let (still, warm) = (rect(&h, &ids[0].0), rect(&h, &ids[1].0));
    assert!(warm.right() < still.left(), "what gives stands left");
    let source = source_card(&h);
    assert!(source.right() < warm.left(), "left of all");
    let shared = ["geometry", "material", "mesh"];
    let all_clear = |h: &H| {
        for (name, id) in &ids {
            for what in shared {
                assert!(is_clear(h, &way(h, *id, what)), "{what:?} into {name}");
            }
        }
        assert!(is_clear(h, &way(h, ids[0].1, results(h)[0])));
    };
    all_clear(&h);
    // The taker is put left of the giver: the wire goes round both.
    let grip = still.center_top() + vec2(0.0, 8.0);
    drag(
        &mut h,
        grip,
        egui::pos2(warm.left() - 0.7 * still.width(), grip.y + 60.0),
    );
    all_clear(&h);
}

/// One result goes to two studies by a drag off its wire; cutting a branch
/// leaves the other, and so does Undo.
#[test]
fn a_wire_branches_to_one_more_study_and_a_branch_is_cut_alone() {
    let mut h = window();
    let mut add = |kind, at| {
        let edit = MapEdit::Add {
            kind,
            after: None,
            at: Some(at),
        };
        h.state_mut().session.map_edit(&edit).unwrap().unwrap()
    };
    let heat = add(StudyKind::HeatSteady, [-500.0, 0.0]);
    let second = add(StudyKind::Static, [0.0, 400.0]);
    h.run_steps(3);
    let first = studies(&h)[0].1;
    let place = MapEdit::Move(vec![(first, [0.0, 0.0])]);
    h.state_mut().session.map_edit(&place).unwrap();
    h.run_steps(3);
    let all = rect(&h, "Show All").center();
    click_at(&mut h, all);
    h.run_steps(5);
    let warmth = "temperature";
    let from = rect(&h, "Steady Heat.1 Results").center();
    let to = rect(&h, "Static.1").center_top() + vec2(0.0, 8.0);
    drag(&mut h, from, to);
    assert_eq!(results(&h), [warmth]);

    let grip = branch(&way(&h, first, warmth));
    let to = rect(&h, "Static.2").center_top() + vec2(0.0, 8.0);
    drag(&mut h, grip, to);
    assert_eq!(results(&h), [warmth, warmth]);
    let ways = [first, second].map(|id| way(&h, id, warmth));
    assert_eq!(ways[0][0], ways[1][0], "one trunk");
    assert!(ways.iter().all(|w| is_clear(&h, w)));
    assert!(h.state_mut().session.run("undo"));
    h.run_steps(3);
    assert_eq!(results(&h), [warmth]);
    assert!(h.state_mut().session.run("redo"));
    h.run_steps(3);

    let grip = branch(&way(&h, first, warmth));
    right_click(&mut h, grip);
    // Both branches run together there: the menu says which one goes.
    press(&mut h, "Cut Temperatures to Static.1");
    h.run_steps(3);
    let wires = h.state().session.study_map().wires;
    let left: Vec<_> = wires.iter().filter(|w| w.what == warmth).collect();
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].from, left[0].to), (heat, second));
}

#[test]
fn the_pictures_of_the_map_go_with_their_study_and_their_document() {
    let mut h = window();
    let ctx = h.ctx.clone();
    let id = h.state().session.study_map().cards[0].id;
    let document = h.state().session.cx.doc.meta.id.clone();
    let pictures = &mut h.state_mut().study_map.pictures;
    pictures.put(&ctx, id, &document);
    pictures.put(&ctx, id + 1000, &document);
    // Another study comes: the map is read again, without the one gone.
    let heat = kind(&mut h, "Steady Heat: How hot does it get in the end?");
    click_at(&mut h, heat);
    click_at(&mut h, heat);
    h.run_steps(5);
    assert_eq!(h.state().session.study_map().cards.len(), 2);
    assert_eq!(h.state().study_map.pictures.len(), 1);
    // The part is in front: nothing of the analysis is kept for the map.
    let part = h.state().session.documents()[0].id;
    assert!(h.state_mut().session.activate_document(part));
    h.run_steps(3);
    assert_eq!(h.state().study_map.pictures.len(), 0);
}

/// What a study is computed on stands left of all: it is in sight when it
/// comes, and still when the study is put at the edge of the map.
#[test]
fn what_a_study_is_computed_on_is_in_sight() {
    let mut h = window();
    let in_sight = |h: &H| {
        let map = h.state().study_map.rect.expect("the map is drawn");
        let card = source_card(h);
        assert!(map.contains_rect(card), "{card:?} in {map:?}");
    };
    in_sight(&h);
    let map = h.state().study_map.rect.expect("the map is drawn");
    let grip = rect(&h, "Static.1").center_top() + vec2(0.0, 8.0);
    let to = Pos2::new(map.left() + 130.0, grip.y);
    drag(&mut h, grip, to);
    h.run_steps(3);
    in_sight(&h);
}

#[test]
fn a_card_stays_where_it_is_put_and_opens() {
    let mut h = window();
    let grip = rect(&h, "Static.1").center_top() + vec2(0.0, 8.0);
    let to = grip + vec2(120.0, 60.0);
    drag(&mut h, grip, to);
    let moved = h.state().session.study_map().cards[0].place;
    let moved = moved.expect("a place of its own");
    let zoom = f64::from(h.state().study_map.cam.zoom);
    assert!((moved[0] * zoom - 120.0).abs() < 2.0, "{moved:?} at {zoom}");
    assert!((moved[1] * zoom - 60.0).abs() < 2.0, "{moved:?} at {zoom}");
    let open = rect(&h, "Static.1 Open").center();
    click_at(&mut h, open);
    h.run_steps(3);
    assert!(!h.state().session.shows_study_map());
    // The way back is in the tree.
    let back = rect(&h, "Back to Study Map").center();
    click_at(&mut h, back);
    h.run_steps(3);
    assert!(h.state().session.shows_study_map());
}
