// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every command has a place a person can find: a group of a workbench, a bar
//! or a menu (docs/design/workplaces.md); and the Insert menu is the ribbon in
//! words.

use crate::registry::{registry, Menu};
use crate::ribbon::group_of;
use crate::start_rows::start_entry;
use crate::workbench::*;
use crate::workspace::Workspace;
use std::collections::BTreeSet;

/// Commands without a button on purpose: a window or a row of the tree starts
/// them where they have something to work on.
const STARTED_BY_ANOTHER: &[&str] = &[
    // A double click on what they made.
    "asm_constraint_edit",
    "asm_row_edit",
    // The question that comes when two parts have one number.
    "asm_part_number_conflict",
    // The second step of New Drawing.
    "drw_new_drawing",
    // Import and Open, for a file that holds a mesh.
    "mesh_import",
    // The result of a plugin, in its menu.
    "result_alone",
    "result_release",
];

fn in_a_menu() -> BTreeSet<&'static str> {
    let menus = Menu::ALL.into_iter().flat_map(|m| registry().menu(m));
    let mut out: BTreeSet<_> = menus.copied().collect();
    out.extend(tree_menu().iter().filter_map(|e| match e {
        TreeMenuEntry::Command(id) => Some(*id),
        _ => None,
    }));
    out
}

#[test]
fn every_command_stands_in_a_workbench_a_bar_or_a_menu() {
    let mut there = in_a_menu();
    let bars = common_toolbars().iter().chain([no_document()]);
    for g in every_group().chain(bars) {
        there.extend(g.commands);
    }
    there.extend(workbenches().iter().filter_map(|w| w.finish));
    there.extend(tool_options());
    let lost: Vec<_> = commands()
        .iter()
        .map(|c| c.id)
        .filter(|id| !there.contains(id) && !STARTED_BY_ANOTHER.contains(id))
        // The buttons a user gives a macro.
        .filter(|id| !id.starts_with("user_macro_"))
        .collect();
    assert!(lost.is_empty(), "nowhere to be found: {lost:?}");
}

#[test]
fn a_trade_has_its_own_tab_and_the_commands_keep_their_names() {
    for (row, tab, commands) in [
        ("tab_pipes", "tab_pipes", vec!["pipe_run", "bar_frame"]),
        ("tab_machines", "tab_machines", vec!["bladed_wheel", "lens"]),
        ("wb_machining", "tab_machining", vec!["make_mill_program"]),
        (
            "wb_manufacturing",
            "tab_manufacturing",
            vec!["mould_halves"],
        ),
    ] {
        let mut ws = Workspace::new();
        assert!(ws.start(start_entry(row).unwrap()), "{row}");
        assert_eq!(ws.ribbon_tab(), Some(tab));
        let shown: Vec<_> = ws.ribbon_layout().iter().map(|g| g.name).collect();
        for id in commands {
            let group = group_of(id).unwrap();
            assert!(shown.contains(&group.name), "{id} in {shown:?}");
        }
    }
    // Each of them in one group, and none left in CREATE.
    let create = crate::ribbon::ribbon_group("tb_sketch_based").unwrap();
    for id in ["tube", "volute", "core_layout"] {
        assert!(!create.commands.contains(&id), "{id}");
        let groups = every_group().filter(|g| g.commands.contains(&id));
        assert_eq!(groups.count(), 1, "{id}");
    }
}

#[test]
fn the_search_tells_the_workbench_by_its_name_in_the_menu() {
    let mut ws = Workspace::new();
    ws.lang = crate::i18n::Lang::En;
    for (word, id, place) in [
        ("Hose", "hose", "PIPES AND FRAMES \u{203A} PIPES AND CABLES"),
        ("Hole", "hole", "Part Design \u{203A} CREATE"),
    ] {
        let hits = crate::tool_search::search(&ws, word);
        let hit = hits.iter().find(|h| h.id == id).expect(id);
        assert_eq!(hit.location, place);
    }
}

#[test]
fn the_insert_menu_holds_every_group_once_in_the_order_of_the_ribbon() {
    let mut ws = Workspace::new();
    let ribbon = |ws: &Workspace| -> Vec<_> { ws.ribbon_layout().iter().map(|g| g.name).collect() };
    for row in ["wb_part_design", "tab_pipes", "wb_machining"] {
        assert!(ws.start(start_entry(row).unwrap()));
        let menu = ws.insert_menu();
        let here: Vec<_> = menu.here.iter().map(|g| g.name).collect();
        let shown: Vec<_> = ribbon(&ws)
            .into_iter()
            .filter(|n| here.contains(n))
            .collect();
        assert_eq!(here, shown, "{row}");
        let further = menu.further.iter().flat_map(|(_, groups)| groups);
        let mut all: Vec<_> = here.into_iter().chain(further.map(|g| g.name)).collect();
        assert!(menu.further.iter().all(|(title, _)| *title != row));
        all.sort();
        let wb = workbench(WorkbenchId::PartDesign);
        let mut wanted: Vec<_> = wb.groups().iter().map(|g| g.name).collect();
        wanted.sort();
        assert_eq!(all, wanted, "{row}");
    }
}
