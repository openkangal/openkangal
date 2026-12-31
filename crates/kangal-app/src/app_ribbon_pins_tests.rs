// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the ribbon's large buttons chosen in the group menus, their
//! persistence, the layout with many of them, and the tool library.

use super::prefs::MemoryPrefs;
use super::ribbon_menu::pin_label;
use super::tests::ribbon_groups as tab_groups;
use super::tests::{harness, harness_sized, menu, press, ribbon_tab_list, show_tab};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::i18n::{tr, Lang};
use kangal_core::ribbon::{ribbon_group, ribbon_groups, Pin};
use kangal_core::workbench::{ribbon_end, workbench, Item, WorkbenchId};

fn in_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(5);
}

fn with_prefs(prefs: &MemoryPrefs) -> Harness<'static, App> {
    let app = App::with_files(Box::new(MemoryFiles::default())).with_prefs(Box::new(prefs.clone()));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut App| app.root(ui), app);
    h.run_steps(3);
    h
}

/// How many widgets carry `label`.
fn count(h: &Harness<'static, App>, label: &str) -> usize {
    h.query_all_by_label(label).count()
}

#[test]
fn ticking_a_box_in_a_group_menu_shows_the_tool_large_without_running_it() {
    let mut h = harness();
    in_sketcher(&mut h);
    assert_eq!(count(&h, "Axis"), 0, "Axis is only in the menu by default");
    press(&mut h, "CREATE");
    assert_eq!(count(&h, "Axis"), 1, "its menu entry");
    assert_eq!(count(&h, "Line"), 2, "menu entry and large button");
    // The large buttons are full: the box makes Axis a small button; nothing
    // runs, the menu stays open.
    press(&mut h, &pin_label(Lang::En, "axis"));
    assert_eq!(h.state().session.active_id(), None);
    assert_eq!(h.state().session.status_note, None);
    let create = ribbon_group("tb_profile").unwrap();
    assert_eq!(h.state().session.ribbon.pin_of(create, "axis"), Pin::Small);
    assert_eq!(count(&h, "Axis"), 2, "menu entry and small button");
    let axis_box = pin_label(Lang::En, "axis");
    let state = h.get_by_label(&axis_box);
    assert_eq!(
        state.accesskit_node().value().as_deref(),
        Some("Small button")
    );
    // Again: menu only.
    press(&mut h, &pin_label(Lang::En, "axis"));
    assert_eq!(h.state().session.ribbon.pin_of(create, "axis"), Pin::Menu);
    assert_eq!(count(&h, "Axis"), 1);
    // Line steps large -> small -> menu: only its menu entry is left.
    press(&mut h, &pin_label(Lang::En, "line"));
    assert_eq!(h.state().session.ribbon.pin_of(create, "line"), Pin::Small);
    assert_eq!(count(&h, "Line"), 2);
    press(&mut h, &pin_label(Lang::En, "line"));
    assert_eq!(h.state().session.active_id(), None);
    assert_eq!(count(&h, "Line"), 1);
    // Ticking Axis (in the room Line left): the tool is large in the ribbon.
    press(&mut h, &pin_label(Lang::En, "axis"));
    assert_eq!(h.state().session.active_id(), None);
    assert_eq!(count(&h, "Axis"), 2, "menu entry and large button");
    assert!(h.state().session.ribbon.is_pinned(create, "axis"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(count(&h, "Line"), 0, "menu closed: no Line anywhere");
    assert_eq!(count(&h, "Axis"), 1, "the large button");
    // The large buttons keep table order: Rectangle before Axis.
    let x = |h: &Harness<'static, App>, l: &str| h.get_by_label(l).rect().left();
    assert!(x(&h, "Circle") < x(&h, "Axis"));
    // Reset to default.
    press(&mut h, "CREATE");
    press(&mut h, "Reset to default");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.state().session.ribbon.is_default(create));
    assert_eq!(count(&h, "Line"), 1);
    assert_eq!(count(&h, "Axis"), 0);
    // A click on a menu row still runs the command and closes the menu: the
    // row of Axis (a single command; Circle is a family button now).
    press(&mut h, "CREATE");
    press(&mut h, "Axis");
    assert_eq!(h.state().session.active_id(), Some("axis"));
    assert!(
        h.query_by_label("Reset to default").is_none(),
        "menu closed"
    );
}

#[test]
fn a_family_row_of_a_group_menu_has_a_pin_box_and_a_sub_menu_of_its_commands() {
    let mut h = harness();
    in_sketcher(&mut h);
    press(&mut h, "CREATE");
    // The family's row: its box, and a sub-menu named after the family. The
    // commands are in the sub-menu, and have no box of their own.
    h.get_by_label(&pin_label(Lang::En, "fam_shapes"));
    assert!(h.query_by_label(&pin_label(Lang::En, "polygon")).is_none());
    assert_eq!(count(&h, "Polygon"), 0, "folded");
    press(&mut h, "Shapes");
    assert_eq!(count(&h, "Polygon"), 1);
    // A click on a command in the sub-menu runs it and closes everything.
    press(&mut h, "Polygon");
    assert_eq!(h.state().session.active_id(), Some("polygon"));
    assert!(h.query_by_label("Reset to default").is_none(), "all closed");
    let create = ribbon_group("tb_profile").unwrap();
    assert!(!h.state().session.ribbon.is_pinned(create, "polygon"));
    // Pinning the family (room first: Line twice, large -> small -> menu).
    press(&mut h, "CREATE");
    press(&mut h, &pin_label(Lang::En, "line"));
    press(&mut h, &pin_label(Lang::En, "line"));
    press(&mut h, &pin_label(Lang::En, "fam_shapes"));
    assert!(h.state().session.ribbon.is_pinned(create, "elongated_hole"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    // The button shows the command used last: Polygon.
    h.get_by_label("Polygon");
}

#[test]
fn a_mode_family_row_is_one_entry_without_a_sub_menu_that_starts_its_current_mode() {
    let mut h = harness();
    in_sketcher(&mut h);
    h.state_mut().session.run("arc_3pt");
    h.state_mut().session.cancel();
    h.run_steps(3);
    press(&mut h, "CREATE");
    // Its pin box and one row named after the family; the modes are not listed.
    h.get_by_label(&pin_label(Lang::En, "fam_arc"));
    assert_eq!(
        count(&h, "Three Point Arc Limits"),
        0,
        "no sub-menu entries"
    );
    let row = h
        .get_all_by_label("Arcs")
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap();
    row.click();
    h.run_steps(3);
    // The row starts the mode used last, as the button does.
    assert_eq!(h.state().session.active_id(), Some("arc_3pt"));
    assert!(h.query_by_label("Reset to default").is_none(), "closed");
}

#[test]
fn the_insert_menu_has_one_entry_per_mode_family() {
    let mut h = harness();
    in_sketcher(&mut h);
    press(&mut h, "Insert");
    // The menu bar's Insert and the ribbon's CREATE group share the name:
    // the menu's sub-menu is the upper one.
    h.get_all_by_label("CREATE")
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap()
        .click();
    h.run_steps(3);
    assert_eq!(count(&h, "Rectangles"), 1);
    assert_eq!(count(&h, "Circles"), 1);
    assert_eq!(count(&h, "Arcs"), 1);
    assert_eq!(count(&h, "Rectangle Centered"), 0);
    assert_eq!(count(&h, "Three Point Circle"), 0);
    // Other families still list their commands.
    assert_eq!(count(&h, "Polygon"), 1);
    assert_eq!(count(&h, "Elongated Hole"), 1);
    press(&mut h, "Circles");
    assert_eq!(h.state().session.active_id(), Some("circle"));
}

#[test]
fn pins_work_in_the_overflow_menu() {
    let mut h = harness_sized(MemoryFiles::default(), egui::vec2(520.0, 480.0));
    in_sketcher(&mut h);
    let more = tr(Lang::En, "ribbon_more");
    assert!(
        h.query_by_label(more).is_some(),
        "a narrow window has the overflow menu"
    );
    // The group is in the ribbon by name, or in the overflow menu.
    let inspect = tr(Lang::En, "tb_tools_2d");
    if h.query_by_label(inspect).is_some() {
        press(&mut h, inspect);
    } else {
        press(&mut h, more);
        h.get_by_label(inspect).hover();
        h.run_steps(3);
    }
    press(&mut h, &pin_label(Lang::En, "sketch_status"));
    let group = ribbon_group("tb_tools_2d").unwrap();
    assert!(h.state().session.ribbon.is_pinned(group, "sketch_status"));
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn the_choice_survives_a_restart() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    in_sketcher(&mut h);
    press(&mut h, "CREATE");
    press(&mut h, &pin_label(Lang::En, "line"));
    press(&mut h, &pin_label(Lang::En, "line"));
    press(&mut h, &pin_label(Lang::En, "fam_shapes"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    // A family button remembers the command used last, with the pins.
    press(&mut h, "Polygon");
    h.key_press(Key::Escape);
    h.run_steps(3);
    let stored = prefs.0.borrow().get(super::prefs::RIBBON_KEY).cloned();
    assert!(stored.is_some_and(|t| t.contains("fam_shapes") && t.contains("polygon")));
    drop(h);
    // A new window with the same store: the family is large again and shows
    // Polygon, the command used last.
    let mut h = with_prefs(&prefs);
    in_sketcher(&mut h);
    assert_eq!(count(&h, "Polygon"), 1);
    assert_eq!(count(&h, "Elongated Hole"), 0);
    let create = ribbon_group("tb_profile").unwrap();
    assert!(h.state().session.ribbon.is_pinned(create, "fam_shapes"));
    // Damaged stored text gives the defaults.
    prefs
        .0
        .borrow_mut()
        .insert(super::prefs::RIBBON_KEY.into(), "{not json".into());
    let h = with_prefs(&prefs);
    assert_eq!(h.state().session.ribbon, Default::default());
}

/// With every command of every group pinned, nothing leaves the window or
/// overlaps, at every width and in both languages.
#[test]
fn many_large_buttons_never_overlap_or_leave_the_window() {
    for size in [1280.0, 1024.0, 800.0, 640.0, 520.0] {
        for &lang in super::tests::UI_LANGS {
            let size = egui::vec2(size, 600.0);
            let mut h = harness_sized(MemoryFiles::default(), size);
            h.state_mut().session.lang = lang;
            for group in ribbon_groups() {
                // The limits stop at four large and six small items.
                for id in group.commands {
                    h.state_mut().session.ribbon.show(group, id);
                }
            }
            for wb in [WorkbenchId::PartDesign, WorkbenchId::Sketcher] {
                if wb == WorkbenchId::Sketcher {
                    in_sketcher(&mut h);
                }
                for shown in ribbon_tab_list(wb) {
                    show_tab(&mut h, shown);
                    h.run_steps(5);
                    let context = format!("{size:?} {lang:?} {wb:?} {shown:?}");
                    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                    let below = super::tests::ribbon_bottom(&h);
                    let top: Vec<_> = h
                        .root()
                        .children_recursive()
                        .filter_map(|n| {
                            let node = n.accesskit_node();
                            let b = node.bounding_box()?;
                            let rect = egui::Rect::from_min_max(
                                egui::pos2(b.x0 as f32, b.y0 as f32),
                                egui::pos2(b.x1 as f32, b.y1 as f32),
                            );
                            (super::tests::is_bar_control(node.role()) && rect.bottom() < below)
                                .then(|| (node.label().unwrap_or_default(), rect))
                        })
                        .collect();
                    for (label, r) in &top {
                        assert!(
                            window.expand(0.5).contains_rect(*r),
                            "{context}: {label} {r:?}"
                        );
                    }
                    for (i, a) in top.iter().enumerate() {
                        for b in &top[i + 1..] {
                            let (x, y) = (
                                (a.0.clone(), egui::Role::Button, a.1),
                                (b.0.clone(), egui::Role::Button, b.1),
                            );
                            if super::tests::arrow_on_its_button(&x, &y) {
                                continue;
                            }
                            let o = a.1.intersect(b.1);
                            assert!(
                                o.width() <= 0.5 || o.height() <= 0.5,
                                "{context}: {} overlaps {}",
                                a.0,
                                b.0
                            );
                        }
                    }
                    // The finish button and every group stay reachable.
                    if let Some(finish) = workbench(wb).finish {
                        assert!(h.query_by_label(tr(lang, finish)).is_some(), "{context}");
                    }
                    let more = h.query_by_label(tr(lang, "ribbon_more")).is_some();
                    for (tab, group) in tab_groups(wb) {
                        if tab.is_some() && tab != shown {
                            continue;
                        }
                        assert!(
                            more || h.query_by_label(tr(lang, group.name)).is_some(),
                            "{context}: {} lost",
                            group.name
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn every_sketcher_group_shows_icons_at_1280_with_the_defaults() {
    for &lang in super::tests::UI_LANGS {
        let mut h = harness();
        h.state_mut().session.lang = lang;
        in_sketcher(&mut h);
        for group in workbench(WorkbenchId::Sketcher)
            .groups()
            .iter()
            .chain(ribbon_end().iter().filter(|g| g.name != "tb_data"))
        {
            // Every default large button, not only some: the defaults fit.
            for item in h.state().session.ribbon.pinned(group) {
                let shown = match item {
                    Item::Single(id) => id,
                    Item::Family(f) => h.state().session.ribbon.current(f),
                };
                assert!(
                    h.query_by_label(tr(lang, shown)).is_some(),
                    "{lang:?}: {} does not show {shown} at 1280",
                    group.name
                );
            }
        }
    }
}

/// With the defaults every Part Design CREATE and MODIFY command has a button
/// (large or small) at about 1300 points, in both languages; a click on a small
/// one runs its command; narrower, the small columns go first and the commands
/// stay in the group menu.
#[test]
fn every_part_design_create_and_modify_command_is_one_click_away_at_1300() {
    for &lang in super::tests::UI_LANGS {
        let mut h = harness_sized(MemoryFiles::default(), egui::vec2(1300.0, 800.0));
        h.state_mut().session.lang = lang;
        h.run_steps(5);
        assert!(
            h.query_by_label(tr(lang, "ribbon_more")).is_none(),
            "{lang:?}: no overflow"
        );
        for name in ["tb_sketch_based", "tb_dress_up"] {
            let group = ribbon_group(name).unwrap();
            // A family (Pads, Pockets) is one
            // button showing its current member; the others are a click on
            // its arrow away.
            for item in group.items() {
                let id = match item {
                    Item::Single(id) => id,
                    Item::Family(f) => h.state().session.ribbon.current(f),
                };
                // A tool for one trade stays in the group's menu.
                if [
                    "antenna_layout",
                    "bar_frame",
                    "bladed_wheel",
                    "cable_bundle",
                    "fillet_radii",
                    "pipe_run",
                    "hole_list",
                    "hose",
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
                .contains(&id)
                {
                    continue;
                }
                assert!(
                    h.query_by_label(tr(lang, id)).is_some(),
                    "{lang:?}: {id} has no button at 1300"
                );
            }
        }
        // Small buttons sit in columns of two beside the large ones.
        let rect = |h: &Harness<'static, App>, id: &str| h.get_by_label(tr(lang, id)).rect();
        let (hole, groove, stiffener, rib) = (
            rect(&h, "hole"),
            rect(&h, "groove"),
            rect(&h, "stiffener"),
            rect(&h, "rib"),
        );
        assert!(groove.left() > hole.right(), "{lang:?}");
        assert!(groove.height() < hole.height() * 0.6, "{lang:?}");
        assert!((groove.left() - stiffener.left()).abs() < 0.5, "{lang:?}");
        assert!(stiffener.top() > groove.bottom() - 0.5, "{lang:?}");
        assert!(rib.left() > groove.right(), "{lang:?}");
        assert!(stiffener.bottom() <= hole.bottom() + 0.5, "{lang:?}");
    }
    // A click on a small button runs its command.
    let mut h = harness_sized(MemoryFiles::default(), egui::vec2(1300.0, 800.0));
    h.run_steps(5);
    press(&mut h, "Draft Angle");
    assert_eq!(h.state().session.active_id(), Some("draft_angle"));
    // Narrower: the small buttons go before any large one, and stay in the
    // group's menu.
    let mut h = harness_sized(MemoryFiles::default(), egui::vec2(1000.0, 800.0));
    h.run_steps(5);
    if h.query_by_label("Removed Multi-sections Solid").is_none() {
        assert!(h.query_by_label("Pad").is_some());
        press(&mut h, "CREATE");
        h.get_by_label("Removed Multi-sections Solid");
    }
}

/// The tabs of Part Design that hold few groups (FREEFORM, SHEET METAL,
/// GENERATIVE TEXTURE) show every command of their groups at 1280 with the
/// defaults, so a tool is found by its name on its tab: Implicit Graph on
/// GENERATIVE TEXTURE, the fifth generator of FIELDS, which only the group menu
/// held.
#[test]
fn every_command_of_the_narrow_part_design_tabs_has_a_button_at_1280() {
    for &lang in super::tests::UI_LANGS {
        for tab in ["tab_freeform", "tab_sheet_metal", "tab_gen_texture"] {
            let mut h = harness();
            h.state_mut().session.lang = lang;
            h.run_steps(3);
            show_tab(&mut h, Some(tab));
            for (_, group) in tab_groups(WorkbenchId::PartDesign)
                .into_iter()
                .filter(|(t, _)| *t == Some(tab))
            {
                for item in group.items() {
                    let id = match item {
                        Item::Single(id) => id,
                        Item::Family(f) => h.state().session.ribbon.current(f),
                    };
                    assert!(
                        h.query_by_label(tr(lang, id)).is_some(),
                        "{lang:?}: {id} of {} has no button on {tab} at 1280",
                        group.name
                    );
                }
            }
        }
    }
    // A click on the button starts the command.
    let mut h = harness();
    h.run_steps(3);
    show_tab(&mut h, Some("tab_gen_texture"));
    press(&mut h, "Implicit Graph");
    assert_eq!(h.state().session.active_id(), Some("gt_graph"));
}

// ---- tool library -----------------------------------------------------------------

#[test]
fn f2_over_a_ribbon_button_opens_the_library_and_the_command_keeps_running() {
    let mut h = harness();
    in_sketcher(&mut h);
    press(&mut h, "Line");
    assert_eq!(h.state().session.active_id(), Some("line"));
    h.get_by_label("Circle").hover();
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert!(h.state().library.open);
    assert_eq!(h.state().library.selected, Some("circle"));
    assert_eq!(
        h.state().session.active_id(),
        Some("line"),
        "still drawing a line"
    );
    h.get_by_label("Tool Library");
    h.get_by_label("Draws a circle from its centre and a point on it.");
    // The developers' part is there, folded.
    h.get_by_label("For developers");
    // Esc while the library does not have the focus still cancels the command.
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
    assert!(h.state().library.open);
    // F2 while a command runs (nothing hovered) opens that command's entry.
    h.state_mut().session.run("rectangle");
    h.event(egui::Event::PointerGone);
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert_eq!(h.state().library.selected, Some("rectangle"));
    // A click in the library gives it the focus: Esc then closes it and
    // leaves the command running.
    let text = h.get_by_label("Draws an axis-aligned rectangle from two opposite corners.");
    text.click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("rectangle"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!h.state().library.open);
    assert_eq!(h.state().session.active_id(), Some("rectangle"));
}

#[test]
fn the_library_searches_by_name_and_opens_from_the_help_menu() {
    let mut h = harness();
    menu(&mut h, "?", "Tool Library (F2)");
    assert!(h.state().library.open);
    assert_eq!(h.state().library.selected, None);
    h.get_by_label("Choose a tool from the list.");
    // Every section heading is there.
    h.get_by_label("Sketcher › CREATE");
    let search = |h: &mut Harness<'static, App>, text: &str| {
        h.state_mut().library.search.clear();
        let field = h.get_by_label("Search");
        field.click();
        h.run_steps(2);
        h.get_by_label("Search").type_text(text);
        h.run_steps(3);
    };
    search(&mut h, "hexagon");
    assert!(h.query_by_label("Polygon").is_some());
    assert!(h.query_by_label("Three Point Circle").is_none());
    search(&mut h, "THREE POINT CIRCLE");
    press(&mut h, "Three Point Circle");
    assert_eq!(h.state().library.selected, Some("circle_3pt"));
    h.get_by_label("Draws the circle through three points.");
    // Esc in the search box closes the library.
    let field = h.get_by_label("Search");
    field.click();
    h.run_steps(2);
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!h.state().library.open);
}

/// View > Toolbars: one check box per toolbar of the current workbench, its
/// families under it; the Tools menu no longer repeats them.
#[test]
fn unticking_a_group_in_view_toolbars_removes_it_from_the_ribbon_and_a_restart_keeps_it() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    in_sketcher(&mut h);
    let ribbon_buttons = count(&h, "FILTER");
    assert!(ribbon_buttons >= 1, "the group is in the ribbon");
    let checkbox = |h: &Harness<'static, App>| {
        h.query_all_by_role_and_label(egui::accesskit::Role::CheckBox, "FILTER")
            .count()
    };
    // Not in the Tools menu any more.
    press(&mut h, "Tools");
    assert_eq!(checkbox(&h), 0, "one place: View > Toolbars");
    h.get_by_label(tr(Lang::En, "ribbon_reset_all"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    press(&mut h, "View");
    press(&mut h, "Toolbars");
    assert_eq!(checkbox(&h), 1);
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "FILTER")
        .click();
    h.run_steps(3);
    // The menu stays open; the ribbon lost the group, its commands did not go.
    assert_eq!(count(&h, "FILTER"), 1, "only the check box is left");
    assert!(!h
        .state()
        .session
        .dock_toolbars(kangal_core::toolbar_layout::Dock::Bottom)
        .iter()
        .any(|g| g.name == "tb_selection_filter"));
    assert!(h.state().session.enabled("filter_point"));
    // The families of a group are a sub-list under it.
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Circles");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(count(&h, "FILTER"), 0);
    let stored = prefs.0.borrow().get(super::prefs::RIBBON_KEY).cloned();
    assert!(stored.is_some_and(|t| t.contains("tb_selection_filter")));
    drop(h);
    // A new window with the same store: still hidden, in the Sketcher only.
    let mut h = with_prefs(&prefs);
    assert_eq!(count(&h, "FILTER"), ribbon_buttons, "Part Design shows it");
    in_sketcher(&mut h);
    assert_eq!(count(&h, "FILTER"), 0);
    // Reset ribbon brings it back.
    press(&mut h, "Tools");
    press(&mut h, tr(Lang::En, "ribbon_reset_all"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(count(&h, "FILTER"), ribbon_buttons);
    assert_eq!(h.state().session.ribbon, Default::default());
}
