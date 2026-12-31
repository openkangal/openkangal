// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ribbon, menus, the status bar and the layout of the window.

use super::*;

fn in_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(3);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
}

#[test]
fn every_group_menu_lists_exactly_its_commands_and_starts_them() {
    for wb in [WorkbenchId::PartDesign, WorkbenchId::Sketcher] {
        for &lang in UI_LANGS {
            for (tab, group) in ribbon_groups(wb) {
                let mut h = harness();
                h.state_mut().session.lang = lang;
                if wb == WorkbenchId::Sketcher {
                    in_sketcher(&mut h);
                }
                h.run_steps(3);
                show_tab(&mut h, tab);
                let before = labels(&h);
                // While the menu is closed its entries do not exist.
                press(&mut h, tr(lang, group.name));
                let mut expected = before.clone();
                if group.palette.is_empty() {
                    // A single command: its name and pin box; a family: a
                    // row (a sub-menu unless it is a mode family) and its
                    // pin box.
                    for item in group.items() {
                        let name = match item {
                            Item::Single(id) => id,
                            Item::Family(f) => f.name,
                        };
                        expected.push(tr(lang, name).to_owned());
                        expected.push(ribbon_menu::pin_label(lang, item.key()));
                    }
                    expected.push(tr(lang, "ribbon_reset").to_owned());
                    expected.push(tr(lang, "customize").to_owned());
                } else {
                    // A compact palette: plain entries, no boxes.
                    expected.extend(group.commands.iter().map(|id| tr(lang, id).to_owned()));
                }
                expected.sort();
                assert_eq!(labels(&h), expected, "menu {}", group.name);
                // A flyout family's sub-menu lists its commands; a mode
                // family has none (one row, the family's).
                if let Some(family) = group
                    .families
                    .iter()
                    .find(|f| !mode_families().contains(&f.name))
                {
                    let mut with = labels(&h);
                    press(&mut h, tr(lang, family.name));
                    with.extend(family.commands.iter().map(|id| tr(lang, id).to_owned()));
                    with.sort();
                    assert_eq!(labels(&h), with, "sub-menu {}", family.name);
                }
            }
        }
    }

    // Starting a command from a group menu works: the entry is the lower of
    // the two "Circle" buttons (icon and menu entry).
    let mut h = harness();
    in_sketcher(&mut h);
    press(&mut h, "CREATE");
    let entry = h
        .get_all_by_label("Circle")
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap();
    entry.click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("circle"));
}

#[test]
fn the_finish_button_leaves_the_sketcher() {
    let mut h = harness();
    assert!(h.query_by_label("Finish Sketch").is_none());
    in_sketcher(&mut h);
    let button = h.get_by_label("Finish Sketch").rect();
    assert!(button.right() > 1200.0, "at the right end: {button:?}");
    press(&mut h, "Finish Sketch");
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::PartDesign);
    assert!(h.query_by_label("Finish Sketch").is_none());
}

#[test]
fn the_workbench_switcher_shows_the_workbench_at_the_left_of_the_ribbon() {
    let mut h = harness();
    let switcher = h.get_by_role_and_label(egui::Role::Button, "Workbench");
    assert_eq!(
        switcher.accesskit_node().value().as_deref(),
        Some("Part Design")
    );
    let rect = switcher.rect();
    let ribbon = h.state().docking.frame.ribbon.unwrap();
    assert!(rect.left() < 40.0 && ribbon.contains_rect(rect), "{rect:?}");
    // As high as the ribbon's groups.
    assert!((rect.height() - GROUP_HEIGHT).abs() < 0.5, "{rect:?}");
    // The rows are not there until it is opened.
    assert!(h.query_by_label("Surface Design").is_none());
    in_sketcher(&mut h);
    let switcher = h.get_by_role_and_label(egui::Role::Button, "Workbench");
    assert_eq!(
        switcher.accesskit_node().value().as_deref(),
        Some("Sketcher")
    );
    // No tab strip anywhere.
    assert!(h.query_by_role(egui::Role::Tab).is_none());
}

#[test]
fn quick_access_undo_and_redo_work() {
    let mut h = harness();
    let count = |h: &Harness<'static, App>| h.state().session.cx.doc.state.features.len();
    let before = count(&h);
    in_sketcher(&mut h);
    press(&mut h, "Finish Sketch");
    assert_eq!(count(&h), before + 1);
    press(&mut h, "Undo");
    assert_eq!(count(&h), before);
    press(&mut h, "Redo");
    assert_eq!(count(&h), before + 1);
    // Quick access sits at the top, beside the menus.
    assert!(h.get_by_label("Undo").rect().top() < 40.0);
}

#[test]
fn the_navigation_bar_works_and_leaves_the_rest_of_the_view_alone() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    h.run_steps(60);

    // It floats at the bottom centre, inside the view.
    let view = h.state().viewport.rect();
    let wire = h.get_by_label("Wireframe").rect();
    assert!(view.contains_rect(wire), "{wire:?} in {view:?}");
    assert!(wire.bottom() > view.bottom() - 60.0);
    assert!((wire.center().x - view.center().x).abs() < view.width() * 0.4);

    // Its buttons act: a display mode and a standard view.
    assert_eq!(h.state().session.checked("view_wireframe"), Some(false));
    press(&mut h, "Wireframe");
    assert_eq!(h.state().session.checked("view_wireframe"), Some(true));
    press(&mut h, "Shading");
    assert_eq!(h.state().session.checked("view_wireframe"), Some(false));
    let before = h.state().viewport.view_direction();
    press(&mut h, "Top View");
    h.run_steps(60);
    assert!(h.state().viewport.view_direction().angle_between(before) > 0.1);

    // Outside its own rectangle the view gets the clicks: select the pad,
    // then click empty space right next to the bar.
    press(&mut h, "Isometric View");
    h.run_steps(60);
    let on_top = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(20.0, 10.0, 20.0));
    click_at(&mut h, on_top);
    assert!(!h.state().session.cx.selection.is_empty());
    let bar = nodes(&h)
        .into_iter()
        .filter(|n| n.2.top() > view.bottom() - 80.0 && n.1 == egui::Role::Button)
        .fold(egui::Rect::NOTHING, |r, n| r.union(n.2));
    click_at(&mut h, egui::pos2(bar.left() - 25.0, bar.center().y));
    assert!(h.state().session.cx.selection.is_empty());
}

/// Nothing of the window is laid out outside it, and the buttons of the top
/// bars do not overlap, at a normal and at a narrow window, in both
/// workbenches and both languages.
#[test]
fn nothing_is_laid_out_outside_the_window_or_overlaps() {
    for size in [
        egui::vec2(1280.0, 800.0),
        egui::vec2(1024.0, 700.0),
        egui::vec2(800.0, 600.0),
        egui::vec2(640.0, 480.0),
        egui::vec2(520.0, 480.0),
    ] {
        for wb in [WorkbenchId::PartDesign, WorkbenchId::Sketcher] {
            for &lang in UI_LANGS {
                let mut h = harness_sized(MemoryFiles::default(), size);
                h.state_mut().session.lang = lang;
                if wb == WorkbenchId::Sketcher {
                    in_sketcher(&mut h);
                }
                for shown in ribbon_tab_list(wb) {
                    show_tab(&mut h, shown);
                    h.run_steps(5);
                    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                    let all = nodes(&h);
                    let context = format!("{size:?} {wb:?} {lang:?} {shown:?}");
                    for (label, _, rect) in &all {
                        assert!(
                            window.expand(0.5).contains_rect(*rect),
                            "{context}: {label:?} {rect:?} leaves {window:?}"
                        );
                    }
                    let below = ribbon_bottom(&h);
                    let top: Vec<_> = all
                        .iter()
                        .filter(|n| is_bar_control(n.1) && n.2.bottom() < below)
                        .collect();
                    assert!(top.len() > 10, "{context}: {} buttons", top.len());
                    for (i, a) in top.iter().enumerate() {
                        for b in &top[i + 1..] {
                            if arrow_on_its_button(a, b) {
                                continue;
                            }
                            let overlap = a.2.intersect(b.2);
                            assert!(
                                overlap.width() <= 0.5 || overlap.height() <= 0.5,
                                "{context}: {:?} {:?} overlaps {:?} {:?}",
                                a.0,
                                a.2,
                                b.0,
                                b.2
                            );
                        }
                    }
                    // The finish button is at the right end of the ribbon.
                    if let Some(finish) = workbench(wb).finish {
                        let r = h.get_by_label(tr(lang, finish)).rect();
                        assert!(r.right() > size.x - 30.0, "{context}: {r:?}");
                    }
                    // The bottom bar lies inside the view (above the status
                    // line and the tool search box).
                    let bar = h.state().docking.frame.bottom.expect("a bottom bar");
                    let view = h.state().viewport.rect();
                    assert!(view.contains_rect(bar), "{context}: {bar:?} in {view:?}");
                    // Every toolbar is reachable: by its name, or through the
                    // overflow menu of its dock, whose button is then visible.
                    let bottom_more = toolbar_dock::dock_more_label(lang, Dock::Bottom);
                    for group in kangal_core::toolbar_layout::toolbars_of(wb) {
                        let tab = ribbon_groups(wb)
                            .into_iter()
                            .find(|(_, g)| g.name == group.name)
                            .and_then(|(tab, _)| tab);
                        if tab.is_some() && tab != shown {
                            continue;
                        }
                        // It comes with an open vault; there is none here.
                        if group.name == kangal_core::vault_bridge::TOOLBAR {
                            continue;
                        }
                        let name = tr(lang, group.name);
                        if h.query_by_label(name).is_some() {
                            continue;
                        }
                        let label = match kangal_core::toolbar_layout::default_dock(group.name) {
                            Dock::Bottom => bottom_more.clone(),
                            _ => tr(lang, "ribbon_more").to_owned(),
                        };
                        let more = h
                            .query_by_label(&label)
                            .map(|n| n.rect())
                            .unwrap_or_else(|| panic!("{context}: {name} is lost"));
                        assert!(window.contains_rect(more), "{context}: {more:?}");
                        press(&mut h, &label);
                        h.get_by_label(name).hover();
                        h.run_steps(3);
                        let entries: Vec<&str> = if group.palette.is_empty() {
                            group.items().iter().map(Item::key).collect()
                        } else {
                            group.commands.to_vec()
                        };
                        for id in entries {
                            h.get_by_label(tr(lang, id));
                        }
                        h.key_press(Key::Escape);
                        h.run_steps(3);
                    }
                }
            }
        }
    }
}

#[test]
fn a_command_dialog_opens_inside_the_view_clear_of_the_ribbon() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    let dialog = h.get_by_label("Pad Definition").rect();
    let view = h.state().viewport.rect();
    assert!(view.contains_rect(dialog), "{dialog:?} in {view:?}");
}

#[test]
fn ribbon_tools_show_enabled_and_checked_states() {
    let mut h = harness();
    // A Sketcher command is disabled in Part Design (it is not even shown),
    // and a started command's tool is highlighted.
    assert!(!h.state().session.enabled("constraint"));
    assert!(h.query_by_label("Constraint").is_none());
    in_sketcher(&mut h);
    press(&mut h, "Line");
    assert_eq!(h.state().session.active_id(), Some("line"));
    assert_eq!(
        h.get_by_label("Line").accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    assert_eq!(
        h.get_by_label("Circle").accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
}

/// Fold/Unfold is a state, not a command that runs: its ribbon button is
/// pressed while the sheets are flat (Session::checked).
#[test]
fn the_fold_unfold_button_shows_its_state() {
    let mut h = harness();
    show_tab(&mut h, Some("tab_sheet_metal"));
    let toggled =
        |h: &Harness<'static, App>| h.get_by_label("Fold/Unfold").accesskit_node().toggled();
    assert_eq!(toggled(&h), Some(egui::accesskit::Toggled::False));
    press(&mut h, "Fold/Unfold");
    h.run_steps(3);
    assert!(h.state().session.unfolded());
    assert_eq!(toggled(&h), Some(egui::accesskit::Toggled::True));
    press(&mut h, "Fold/Unfold");
    h.run_steps(3);
    assert_eq!(toggled(&h), Some(egui::accesskit::Toggled::False));
}

/// The icons of every ribbon group share one baseline, and so do the group
/// names; with SELECT and FILTER docked in the ribbon too.
#[test]
fn ribbon_icons_and_group_names_are_aligned() {
    for wb in [WorkbenchId::PartDesign, WorkbenchId::Sketcher] {
        // Wide enough for every group.
        let mut h = harness_sized(MemoryFiles::default(), egui::vec2(1800.0, 800.0));
        if wb == WorkbenchId::Sketcher {
            in_sketcher(&mut h);
        }
        for t in ribbon_end() {
            assert!(h
                .state_mut()
                .session
                .move_toolbar(t.name, Dock::Ribbon, usize::MAX, [0, 0]));
        }
        h.run_steps(3);
        let mut icon_tops = Vec::new();
        let mut name_tops = Vec::new();
        // Across every tab: the groups of one tab line up with another's.
        for shown in ribbon_tab_list(wb) {
            show_tab(&mut h, shown);
            let all = nodes(&h);
            for (tab, group) in ribbon_groups(wb) {
                if tab.is_some() && tab != shown {
                    continue;
                }
                let name = all.iter().find(|n| n.0 == tr(Lang::En, group.name));
                name_tops.push((
                    group.name,
                    name.unwrap_or_else(|| panic!("no {} on {wb:?}", group.name))
                        .2
                        .top(),
                ));
                let pins = &h.state().session.ribbon;
                let first_id = match pins.pinned(&group)[0] {
                    Item::Single(id) => id,
                    Item::Family(f) => pins.current(f),
                };
                let first = all.iter().find(|n| n.0 == tr(Lang::En, first_id));
                icon_tops.push((group.name, first.expect("first icon").2.top()));
            }
        }
        for tops in [icon_tops, name_tops] {
            let first = tops[0].1;
            for (name, top) in &tops {
                assert!(
                    (top - first).abs() < 0.5,
                    "{wb:?}: {name} at {top}, not {first}"
                );
            }
        }
    }
}
