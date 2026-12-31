// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `ribbon` with the built-in modules installed.

use crate::ribbon::*;
use crate::session::Session;
use crate::workbench::{family, workbench, Item, Toolbar, WorkbenchId};
use serde_json::{json, Value};

fn create() -> &'static Toolbar {
    ribbon_group("tb_profile").unwrap()
}

fn keys(pins: &RibbonPins, g: &Toolbar) -> Vec<&'static str> {
    pins.pinned(g).iter().map(Item::key).collect()
}

#[test]
fn hole_is_large_by_default_and_groove_small_but_the_users_choice_wins() {
    let group = ribbon_group("tb_sketch_based").unwrap();
    let mut pins = RibbonPins::default();
    assert_eq!(
        keys(&pins, group),
        ["fam_pad", "fam_pocket", "shaft", "hole"]
    );
    assert!(!pins.is_pinned(group, "groove"));
    // The user swaps them back: stored choices win over the defaults.
    assert!(!pins.set(group, "groove", true), "a fifth large item");
    assert!(pins.set(group, "hole", false));
    assert!(pins.set(group, "groove", true));
    assert_eq!(
        keys(&pins, group),
        ["fam_pad", "fam_pocket", "shaft", "groove"]
    );
}

#[test]
fn the_defaults_obey_the_limit_and_name_items_of_their_group_in_order() {
    let pins = RibbonPins::default();
    for group in ribbon_groups() {
        let shown = keys(&pins, group);
        if group.palette.is_empty() {
            assert!(shown.len() <= MAX_LARGE, "{}: {shown:?}", group.name);
        }
        assert!(pins.is_default(group));
        if group.palette.is_empty() {
            let expected: Vec<_> = match defaults().iter().find(|d| d.0 == group.name) {
                Some((_, ids)) => ids.to_vec(),
                None => group
                    .items()
                    .iter()
                    .map(Item::key)
                    .take(MAX_LARGE)
                    .collect(),
            };
            assert_eq!(shown, expected, "{}", group.name);
        }
    }
    for (name, ids) in defaults() {
        let group = ribbon_group(name).unwrap_or_else(|| panic!("no group {name}"));
        assert!(ids.len() <= MAX_LARGE, "{name}");
        assert_eq!(
            keys(&pins, group),
            ids.to_vec(),
            "{name}: unknown or out of order"
        );
    }
    // The Sketcher at the target: four, four (MODIFY with 3D Geometry), three,
    // the palette, one. A palette is one slot of small toggles in two rows, all
    // shown: the large-button limit is not its limit.
    let sketcher = workbench(WorkbenchId::Sketcher).groups();
    let counts: Vec<_> = sketcher.iter().map(|g| pins.pinned(g).len()).collect();
    assert_eq!(counts, [4, 4, 3, 9, 1]);
    for g in ribbon_groups() {
        if g.palette.is_empty() {
            assert!(pins.pinned(g).len() <= MAX_LARGE, "{}", g.name);
        } else {
            assert_eq!(pins.pinned(g).len(), g.palette.len(), "{}", g.name);
        }
    }
    // Every ribbon group of every workbench is covered, the selection
    // groups too.
    let names: Vec<_> = ribbon_groups().iter().map(|g| g.name).collect();
    for wb in [WorkbenchId::PartDesign, WorkbenchId::Sketcher] {
        for g in workbench(wb).groups() {
            assert!(names.contains(&g.name));
        }
    }
    assert!(names.contains(&"tb_select") && names.contains(&"tb_selection_filter"));
}

#[test]
fn pinning_keeps_table_order_and_the_limit_and_reset_restores() {
    let mut pins = RibbonPins::default();
    let g = create();
    // Default: Profile, Line, Rectangles, Circles. Full: a fifth is refused.
    assert!(!pins.set(g, "polygon", true));
    assert_eq!(
        keys(&pins, g),
        ["profile", "line", "fam_rectangle", "fam_circle"]
    );
    assert!(pins.is_default(g), "a refused pin changes nothing");
    // Make room, then it goes in, in table order.
    assert!(pins.set(g, "line", false));
    assert!(pins.set(g, "polygon", true));
    assert_eq!(
        keys(&pins, g),
        ["profile", "fam_rectangle", "fam_circle", "fam_shapes"]
    );
    assert!(!pins.is_default(g));
    // Pinning what is pinned always works; a fifth again does not.
    assert!(pins.set(g, "circle", true));
    assert!(!pins.set(g, "axis", true));
    // A command of a family stands for the family.
    assert!(pins.is_pinned(g, "rectangle_oriented"));
    assert!(pins.set(g, "rectangle_oriented", false));
    assert!(!pins.is_pinned(g, "fam_rectangle"));
    assert!(pins.set(g, "arc_3pt", true));
    assert!(pins.is_pinned(g, "fam_arc"));
    // Setting an item back to its default forgets the choice.
    let mut other = RibbonPins::default();
    other.set(g, "line", false);
    other.set(g, "line", true);
    assert_eq!(other, RibbonPins::default());
    // Never more than the limit, whatever is asked.
    let mut all = RibbonPins::default();
    for id in g.commands {
        all.set(g, id, true);
    }
    assert_eq!(all.pinned(g).len(), MAX_LARGE);
    for id in g.commands {
        all.set(g, id, false);
    }
    assert!(all.pinned(g).is_empty());
    // Other groups are untouched; reset restores this one.
    let constraints = ribbon_group("tb_constraint").unwrap();
    pins.set(constraints, "contact", false);
    pins.reset(g);
    assert!(pins.is_default(g));
    assert!(!pins.is_default(constraints));
    pins.reset_all();
    assert_eq!(pins, RibbonPins::default());
    // A command of another group is ignored, and so is a compact palette.
    assert!(!pins.set(g, "contact", true));
    let palette = ribbon_group("tb_sketch_tools").unwrap();
    assert!(!pins.set(palette, "snap_to_point", false));
    assert_eq!(pins, RibbonPins::default());
    assert_eq!(pins.pinned(palette).len(), palette.palette.len());
}

#[test]
fn a_family_button_shows_the_command_used_last() {
    let mut pins = RibbonPins::default();
    let f = family("fam_arc").unwrap();
    assert_eq!(pins.current(f), "arc");
    pins.note_used("arc_3pt_limits");
    assert_eq!(pins.current(f), "arc_3pt_limits");
    pins.note_used("line"); // not in a family
    pins.note_used("circle_3pt"); // another family
    assert_eq!(pins.current(f), "arc_3pt_limits");
    assert_eq!(pins.current(family("fam_circle").unwrap()), "circle_3pt");
    // Back to the first: nothing to remember.
    pins.note_used("arc");
    assert_eq!(pins.current(f), "arc");
    // It survives the stored form, and unknown entries do not.
    pins.note_used("break");
    let read = RibbonPins::from_json(&pins.to_json());
    assert_eq!(read, pins);
    let odd = r#"{"version": 1, "current": {"fam_arc": "line", "fam_gone": "arc", "fam_trim": 4}}"#;
    assert_eq!(RibbonPins::from_json(odd), RibbonPins::default());
}

#[test]
fn the_stored_form_round_trips_and_ignores_what_it_does_not_know() {
    let mut pins = RibbonPins::default();
    let g = create();
    pins.set(g, "line", false);
    pins.set(g, "arc_3pt", true);
    let text = pins.to_json();
    let value = |t: &str| serde_json::from_str::<Value>(t).unwrap();
    assert_eq!(
        value(&text),
        json!({"version": 1, "groups": {"tb_profile": {"large": ["fam_arc"], "small": [], "menu": ["line"]}}, "current": {}, "hidden": {}, "layout": {}})
    );
    assert_eq!(RibbonPins::from_json(&text), pins);
    assert_eq!(
        value(&RibbonPins::default().to_json()),
        json!({"version": 1, "groups": {}, "current": {}, "hidden": {}, "layout": {}})
    );
    // Unknown groups and commands, wrong types, garbage: ignored.
    let stored = r#"{"version": 1, "groups": {
        "tb_gone": {"large": ["line"]},
        "tb_profile": {"large": ["no_such_tool", 3], "menu": "arc"},
        "tb_constraint": 5}}"#;
    assert_eq!(RibbonPins::from_json(stored), RibbonPins::default());
    assert_eq!(RibbonPins::from_json("not json"), RibbonPins::default());
    assert_eq!(RibbonPins::from_json(""), RibbonPins::default());
}

#[test]
fn stored_choices_never_exceed_the_limit() {
    let g = create();
    // A family member pins its family.
    let some = r#"{"version": 1, "groups": {"tb_profile":
        {"large": ["arc_3pt", "polygon", "point"], "menu": ["line", "arc"]}}}"#;
    let read = RibbonPins::from_json(some);
    assert!(read.pinned(g).len() <= MAX_LARGE);
    assert!(!read.is_pinned(g, "line"));
    assert!(read.is_pinned(g, "arc_3pt"));
    assert!(!read.is_pinned(g, "polygon"), "the fifth does not fit");
    // One in the menu made room for one large; the others of the file would be
    // a fifth.
    assert_eq!(read.pinned(g).len(), 4);
    // Everything large: only the first four of the file fit, in file order.
    let ids: Vec<_> = g.commands.iter().map(|c| format!("\"{c}\"")).collect();
    let all = format!(
        r#"{{"version": 1, "groups": {{"tb_profile": {{"large": [{}], "menu": []}},
            "tb_selection_filter": {{"large": ["filter_point", "filter_curve",
            "filter_surface", "filter_volume"], "menu": []}}}}}}"#,
        ids.join(",")
    );
    let read = RibbonPins::from_json(&all);
    for group in ribbon_groups() {
        if group.palette.is_empty() {
            assert!(read.pinned(group).len() <= MAX_LARGE, "{}", group.name);
        }
    }
    assert_eq!(read.pinned(g).len(), MAX_LARGE);
    // Never panics on a file whatever it holds.
    let _ = RibbonPins::from_json(r#"{"groups": {"tb_profile": {"large": null}}}"#);
}

const SK: WorkbenchId = WorkbenchId::Sketcher;
const PD: WorkbenchId = WorkbenchId::PartDesign;

fn names(groups: &[Toolbar]) -> Vec<&'static str> {
    groups.iter().map(|g| g.name).collect()
}

#[test]
fn a_hidden_group_leaves_the_layout_of_its_workbench_only() {
    let mut pins = RibbonPins::default();
    let filter = ribbon_group("tb_selection_filter").unwrap();
    let shown = |p: &RibbonPins, wb| -> Vec<&'static str> {
        ribbon_of(wb)
            .iter()
            .filter(|g| p.group_shown(wb, g))
            .map(|g| g.name)
            .collect()
    };
    let before = shown(&pins, SK);
    assert!(before.contains(&"tb_selection_filter"));
    assert!(pins.set_group_shown(SK, filter, false));
    let after = shown(&pins, SK);
    assert!(!after.contains(&"tb_selection_filter"));
    assert_eq!(after.len(), before.len() - 1);
    assert_eq!(
        names(&pins.visible(SK)),
        names(&RibbonPins::default().visible(SK))
    );
    // Per workbench: Part Design still shows it.
    assert!(shown(&pins, PD).contains(&"tb_selection_filter"));
    let entry = |p: &RibbonPins| {
        p.entries(SK)
            .into_iter()
            .find(|e| e.group == "tb_selection_filter")
            .unwrap()
    };
    assert!(!entry(&pins).shown);
    assert!(pins.set_group_shown(SK, filter, true));
    assert!(entry(&pins).shown);
    assert_eq!(pins, RibbonPins::default());
    // A group of another workbench is not in this ribbon.
    let sketch_group = ribbon_group("tb_profile").unwrap();
    assert!(!pins.set_group_shown(PD, sketch_group, false));
}

#[test]
fn hiding_a_family_hides_its_button_and_all_of_them_hide_the_group() {
    let mut pins = RibbonPins::default();
    let create = create();
    assert!(pins
        .pinned_in(SK, create)
        .iter()
        .any(|i| i.key() == "fam_circle"));
    assert!(pins.set_family_shown(SK, create, "fam_circle", false));
    assert!(!pins
        .pinned_in(SK, create)
        .iter()
        .any(|i| i.key() == "fam_circle"));
    // The family's commands are still listed by the group (menus).
    assert!(create.commands.contains(&"circle"));
    assert!(pins.group_shown(SK, create), "singles keep the group");
    // So they do in MODIFY: Output Feature and Profile Feature are in its
    // menu alone, which must stay to be reached.
    let modify = ribbon_group("tb_modify").unwrap();
    for f in modify.families {
        assert!(pins.set_family_shown(SK, modify, f.name, false));
    }
    assert!(pins.group_shown(SK, modify));
    // A group of families only disappears with its last family.
    let group = ribbon_group("tb_gsd_analysis").unwrap();
    let family = |i: &Item| matches!(i, Item::Family(_));
    assert!(group.items().iter().all(family), "families only");
    for f in group.families {
        assert!(pins.group_shown(PD, group));
        assert!(pins.set_family_shown(PD, group, f.name, false));
    }
    assert!(!pins.group_shown(PD, group));
    assert!(!names(&pins.visible(PD)).contains(&"tb_gsd_analysis"));
    // Showing the group shows its families again.
    assert!(pins.set_group_shown(PD, group, true));
    assert!(group.families.iter().all(|f| pins.family_shown(PD, f.name)));
    assert!(
        !pins.set_family_shown(PD, group, "fam_circle", false),
        "not its family"
    );
}

#[test]
fn a_group_that_leaves_a_mode_cannot_be_hidden() {
    // The finish button is not a group; a group listing the finish command
    // is protected.
    let wb = workbench(SK);
    let finish = wb.finish.unwrap();
    assert!(!wb.groups().iter().any(|g| g.commands.contains(&finish)));
    let fake = Toolbar::new("tb_fake", &["exit_sketch"]);
    assert!(RibbonPins::is_protected(SK, &fake));
    assert!(!RibbonPins::is_protected(PD, &fake));
    let mut pins = RibbonPins::default();
    assert!(!pins.set_group_shown(SK, &fake, false), "not in the ribbon");
    for e in pins.entries(SK) {
        assert!(!e.protected, "{}", e.group);
    }
    // Unknown names are refused by the session without a change.
    let mut s = Session::new();
    s.cx.workbench = SK;
    assert!(!s.set_ribbon_group("tb_nothing", false));
    assert!(!s.set_ribbon_family("fam_nothing", false));
    assert_eq!(s.ribbon, RibbonPins::default());
}

#[test]
fn hidden_tools_stay_runnable_and_a_running_command_is_not_cut_off() {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert_eq!(s.cx.workbench, SK);
    assert!(s.set_ribbon_group("tb_profile", false));
    assert!(!names(&s.ribbon_layout()).contains(&"tb_profile"));
    // Hidden: still runnable.
    assert!(s.run("line"));
    assert_eq!(s.active_id(), Some("line"));
    // Hiding the groups of the running command changes nothing about it.
    assert!(s.set_ribbon_family("fam_rectangle", false));
    assert!(s.set_ribbon_group("tb_profile", false));
    assert_eq!(s.active_id(), Some("line"));
    assert!(s.enabled("rectangle"));
    // Reset ribbon: everything back, pins too.
    let profile = ribbon_group("tb_profile").unwrap();
    s.ribbon.set(profile, "line", false);
    s.reset_ribbon();
    assert_eq!(s.ribbon, RibbonPins::default());
    assert!(names(&s.ribbon_layout()).contains(&"tb_profile"));
    assert_eq!(s.active_id(), Some("line"));
}

#[test]
fn pinning_through_the_session_notes_the_limit_and_resets_a_group() {
    let mut s = Session::new();
    s.cx.workbench = SK;
    let group = create();
    // Defaults show four large items: a fifth large one is refused with
    // a note; shown without a size it becomes a small button.
    assert_eq!(s.ribbon.pinned(group).len(), MAX_LARGE);
    assert_eq!(s.status_note, None);
    assert!(!s.set_ribbon_size(group, "fam_shapes", Pin::Large));
    assert_eq!(s.status_note, Some("ribbon_limit_large"));
    assert!(!s.ribbon.is_pinned(group, "fam_shapes"));
    s.status_note = None;
    assert!(s.set_ribbon_pin(group, "fam_shapes", true));
    assert_eq!(s.ribbon.pin_of(group, "polygon"), Pin::Small);
    assert_eq!(s.status_note, None);
    // Unpin one, then the other fits large; a plain success sets no note.
    assert!(s.set_ribbon_pin(group, "line", false));
    assert!(s.set_ribbon_size(group, "fam_shapes", Pin::Large));
    assert_eq!(s.status_note, None);
    // Room for small ones is left (tb_profile names none): six fit.
    let menu_only: Vec<_> = group
        .items()
        .iter()
        .map(Item::key)
        .filter(|k| !s.ribbon.on_ribbon(group, k))
        .collect();
    let room = MAX_SMALL - s.ribbon.small(group).len();
    for k in menu_only.iter().take(room) {
        assert!(s.set_ribbon_pin(group, k, true), "{k}");
    }
    assert!(s.ribbon.small(group).len() <= MAX_SMALL);
    s.status_note = None;
    assert!(!s.ribbon.is_default(group));
    s.reset_ribbon_group(group);
    assert!(s.ribbon.is_default(group));
    // A compact palette has no pins and no limit note.
    let palette = ribbon_group("tb_sketch_tools").unwrap();
    s.status_note = None;
    assert!(!s.set_ribbon_pin(palette, "grid_display", false));
    assert_eq!(s.status_note, None);
}

#[test]
fn hidden_groups_survive_the_stored_form() {
    let mut pins = RibbonPins::default();
    pins.set(create(), "line", false);
    pins.set_group_shown(SK, ribbon_group("tb_selection_filter").unwrap(), false);
    pins.set_family_shown(SK, create(), "fam_circle", false);
    let inspect = ribbon_group("tb_inspect").unwrap();
    pins.set_family_shown(PD, inspect, "fam_measure", false);
    let text = pins.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(
        value["hidden"]["wb_sketcher"],
        json!({"groups": ["tb_selection_filter"], "families": ["fam_circle"]})
    );
    assert_eq!(RibbonPins::from_json(&text), pins);
    // A text without `hidden` loads with everything shown.
    let bare = r#"{"version": 1, "groups": {"tb_profile": {"large": [], "menu": ["line"]}},
        "current": {"fam_arc": "arc_3pt"}}"#;
    let read = RibbonPins::from_json(bare);
    assert!(!read.is_pinned(create(), "line"));
    assert!(read.group_shown(SK, ribbon_group("tb_selection_filter").unwrap()));
    assert_eq!(read.current(family("fam_arc").unwrap()), "arc_3pt");
    // Unknown names and wrong shapes are ignored.
    let odd = r#"{"version": 1, "hidden": {"wb_gone": {"groups": ["tb_select"]},
        "wb_sketcher": {"groups": ["tb_gone", 4, "tb_inspect"], "families": "x"},
        "wb_part_design": 3}}"#;
    let mut expected = RibbonPins::default();
    expected.set_group_shown(SK, inspect, false);
    assert_eq!(RibbonPins::from_json(odd), expected);
    // reset_all clears hidden entries too.
    pins.reset_all();
    assert_eq!(pins, RibbonPins::default());
}

#[test]
fn every_part_design_create_and_modify_command_is_a_button_by_default() {
    let pins = RibbonPins::default();
    let keys = |items: Vec<Item>| -> Vec<&'static str> { items.iter().map(Item::key).collect() };
    let create = ribbon_group("tb_sketch_based").unwrap();
    assert_eq!(
        keys(pins.pinned(create)),
        ["fam_pad", "fam_pocket", "shaft", "hole"]
    );
    assert_eq!(
        keys(pins.small(create)),
        [
            "groove",
            "stiffener",
            "rib",
            "slot",
            "multi_sections",
            "removed_multi_sections"
        ]
    );
    let modify = ribbon_group("tb_dress_up").unwrap();
    assert_eq!(
        keys(pins.pinned(modify)),
        ["edge_fillet", "edge_chamfer", "shell"]
    );
    assert_eq!(
        keys(pins.small(modify)),
        ["fam_fillet_more", "thickness", "draft_angle", "thread_tap"]
    );
    for group in [create, modify] {
        for item in group.items() {
            // A tool for one trade, in the menu of the group: the row of small
            // buttons is full.
            if [
                "antenna_layout",
                "bar_frame",
                "bladed_wheel",
                "cable_bundle",
                "fillet_radii",
                "pipe_run",
                "hose",
                "hole_list",
                "lens",
                "core_layout",
                "machine_layout",
                "part_note",
                "stages",
                "standard_part",
                "tube",
                "volute",
                "weld_edge",
            ]
            .contains(&item.key())
            {
                assert!(!pins.on_ribbon(group, item.key()));
                continue;
            }
            assert!(pins.on_ribbon(group, item.key()), "{}", item.key());
        }
    }
    // The small defaults obey the limit and are no large items, in every
    // group; groups that name none show none.
    for group in ribbon_groups() {
        let small = pins.small(group);
        assert!(small.len() <= MAX_SMALL, "{}", group.name);
        for item in &small {
            assert!(!pins.is_pinned(group, item.key()), "{}", group.name);
        }
        let named = crate::registry::registry().small(group.name);
        assert_eq!(keys(small), named.to_vec(), "{}", group.name);
    }
}

#[test]
fn the_menu_box_steps_large_small_menu_and_skips_a_full_size() {
    let mut pins = RibbonPins::default();
    let modify = ribbon_group("tb_dress_up").unwrap();
    // Large -> small (room: four of six used) -> menu -> large again.
    assert!(pins.step(modify, "shell"));
    assert_eq!(pins.pin_of(modify, "shell"), Pin::Small);
    assert_eq!(
        pins.small(modify).iter().map(Item::key).collect::<Vec<_>>(),
        [
            "fam_fillet_more",
            "shell",
            "thickness",
            "draft_angle",
            "thread_tap"
        ],
        "table order"
    );
    assert!(pins.step(modify, "shell"));
    assert_eq!(pins.pin_of(modify, "shell"), Pin::Menu);
    assert!(pins.step(modify, "shell"));
    assert_eq!(pins.pin_of(modify, "shell"), Pin::Large);
    assert_eq!(pins, RibbonPins::default(), "back to the default");
    // CREATE: six small already, so a large one steps straight to the
    // menu, and from the menu (large full again after Groove moved up)
    // to small.
    let create = ribbon_group("tb_sketch_based").unwrap();
    assert!(pins.step(create, "hole"));
    assert_eq!(pins.pin_of(create, "hole"), Pin::Menu);
    assert!(pins.set_pin(create, "groove", Pin::Large));
    assert!(pins.step(create, "rib"));
    assert_eq!(pins.pin_of(create, "rib"), Pin::Menu);
    assert!(pins.step(create, "hole"));
    assert_eq!(pins.pin_of(create, "hole"), Pin::Small, "large is full");
    // The choice survives the stored form.
    assert_eq!(RibbonPins::from_json(&pins.to_json()), pins);
    // Both full (a group of eleven items): a menu item cannot step
    // anywhere, nothing changes.
    let profile = &Toolbar::new(
        "tb_eleven",
        &[
            "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "c10", "c11",
        ],
    );
    let items = profile.items();
    assert!(items.len() > MAX_LARGE + MAX_SMALL);
    for item in &items {
        pins.show(profile, item.key());
    }
    assert_eq!(pins.pinned(profile).len(), MAX_LARGE);
    assert_eq!(pins.small(profile).len(), MAX_SMALL);
    let last = items.last().unwrap().key();
    assert_eq!(pins.pin_of(profile, last), Pin::Menu);
    let before = pins.clone();
    assert!(!pins.step(profile, last));
    assert_eq!(pins, before);
    // Not in the group, or a palette: refused.
    assert!(!pins.step(create, "line"));
    let palette = ribbon_group("tb_sketch_tools").unwrap();
    assert!(!pins.step(palette, "grid_display"));
}

#[test]
fn a_stored_choice_stands_beside_the_defaults() {
    // Hole swapped for Groove: Groove large, Hole in the menu; the other
    // small defaults apply.
    let swapped = r#"{"version": 1, "groups": {"tb_sketch_based":
        {"large": ["groove"], "menu": ["hole"]}}, "current": {}, "hidden": {}, "layout": {}}"#;
    let read = RibbonPins::from_json(swapped);
    let create = ribbon_group("tb_sketch_based").unwrap();
    assert_eq!(read.pin_of(create, "groove"), Pin::Large);
    assert_eq!(read.pin_of(create, "hole"), Pin::Menu);
    assert_eq!(read.pin_of(create, "rib"), Pin::Small);
    let text = read.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(
        value["groups"]["tb_sketch_based"],
        json!({"large": ["groove"], "small": [], "menu": ["hole"]})
    );
    assert_eq!(RibbonPins::from_json(&text), read);
    // More small items than fit: the later ones are dropped.
    let profile = ribbon_group("tb_profile").unwrap();
    let ids: Vec<_> = profile
        .items()
        .iter()
        .map(|i| format!("\"{}\"", i.key()))
        .collect();
    let many = format!(
        r#"{{"version": 1, "groups": {{"tb_profile": {{"small": [{}]}}}}}}"#,
        ids.join(",")
    );
    let read = RibbonPins::from_json(&many);
    assert_eq!(read.small(profile).len(), MAX_SMALL);
}
