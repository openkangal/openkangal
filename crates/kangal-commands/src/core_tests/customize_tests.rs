// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the user's own toolbars, tabs and favourites
//! (`toolbar_custom.rs`, `customize.rs`) with the built-in modules installed.

use crate::ribbon::{Pin, RibbonPins};
use crate::toolbar_custom::FAVOURITES;
use crate::toolbar_layout::Dock;
use crate::workbench::WorkbenchId;
use crate::workspace::Workspace;
use serde_json::{json, Value};

const PD: WorkbenchId = WorkbenchId::PartDesign;

fn part() -> Workspace {
    let mut ws = Workspace::new();
    ws.run("new");
    assert_eq!(ws.cx.workbench, PD);
    ws
}

fn names(ws: &Workspace) -> Vec<&'static str> {
    ws.ribbon_layout().iter().map(|t| t.name).collect()
}

#[test]
fn an_own_toolbar_stands_beside_the_others() {
    let mut ws = part();
    let before = names(&ws);
    let key = ws.add_own_toolbar("  My tools ", false).unwrap();
    assert_eq!(ws.bar_title(key), "My tools");
    for tool in ["pad", "pocket", "measure_item"] {
        assert!(ws.add_to_toolbar(key, tool), "{tool}");
    }
    assert!(!ws.add_to_toolbar(key, "pad"), "it is there already");
    assert!(!ws.add_to_toolbar(key, "no_such_tool"));
    let mut now = names(&ws);
    assert_eq!(now.pop(), Some(key), "after the program's own");
    assert_eq!(now, before);
    let bar = ws.ribbon.layout().toolbar(PD, key).unwrap();
    let large: Vec<_> = ws.ribbon_pinned(&bar).iter().map(|i| i.key()).collect();
    assert_eq!(large, ["pad", "pocket", "measure_item"]);
    assert!(ws.has_button("measure_item"));
    // It moves like any other and has pins like any other.
    assert!(ws.move_toolbar(key, Dock::Left, 0, [0, 0]));
    assert!(ws.set_ribbon_size(&bar, "pad", Pin::Menu));
    assert!(ws.move_own_tool(key, "measure_item", -2));
    let read = RibbonPins::from_json(&ws.ribbon.to_json());
    assert_eq!(read, ws.ribbon);
    assert_eq!(read.layout().place(PD, key), Some((Dock::Left, 0)));
    // Deleting it leaves nothing behind.
    assert!(ws.delete_own(key));
    assert_eq!(ws.ribbon, RibbonPins::default());
    assert_eq!(names(&ws), before);
}

#[test]
fn a_toolbar_is_in_its_workbench_or_in_every_one() {
    let mut ws = part();
    let here = ws.add_own_toolbar("Here", false).unwrap();
    let all = ws.add_own_toolbar("All", true).unwrap();
    let has = |ws: &Workspace, wb, key| ws.ribbon.layout().toolbar(wb, key).is_some();
    assert!(has(&ws, PD, here) && has(&ws, PD, all));
    let sketcher = WorkbenchId::Sketcher;
    assert!(!has(&ws, sketcher, here) && has(&ws, sketcher, all));
    assert!(ws.set_own_everywhere(here, true));
    assert!(has(&ws, sketcher, here));
}

#[test]
fn a_whole_family_can_be_placed_and_keeps_one_button() {
    let mut ws = part();
    let key = ws.add_own_toolbar("Circles", true).unwrap();
    assert!(ws.add_to_toolbar(key, "fam_circle"));
    let bar = ws.ribbon.layout().toolbar(PD, key).unwrap();
    assert_eq!(bar.items().len(), 1);
    assert!(bar.commands.len() > 1);
}

#[test]
fn tools_are_added_to_and_taken_off_the_programs_toolbars() {
    let mut ws = part();
    let bar = |ws: &Workspace| ws.ribbon.layout().toolbar(PD, "tb_dress_up").unwrap();
    let before = bar(&ws).commands;
    assert!(ws.add_to_toolbar("tb_dress_up", "measure_item"));
    assert!(ws.ribbon.on_ribbon(&bar(&ws), "measure_item"));
    let gone = before[0];
    assert!(ws.remove_from_toolbar("tb_dress_up", gone));
    assert!(bar(&ws).item_of(gone).is_none());
    // The command itself is untouched.
    assert!(crate::workbench::command_info(gone).is_some());
    let read = RibbonPins::from_json(&ws.ribbon.to_json());
    assert_eq!(read, ws.ribbon);
    ws.reset_toolbar_tools("tb_dress_up");
    assert_eq!(bar(&ws).commands, before);
    // The way out of the Sketcher stays where it is.
    assert!(!ws.remove_from_toolbar("tb_sketcher", "exit_sketch"));
}

#[test]
fn the_last_tool_of_a_programs_toolbar_stays() {
    let mut ws = part();
    let name = "tb_view";
    let all = ws.ribbon.layout().toolbar(PD, name).unwrap().commands;
    let taken = all
        .iter()
        .filter(|c| ws.remove_from_toolbar(name, c))
        .count();
    assert_eq!(taken, all.len() - 1);
    assert_eq!(
        ws.ribbon.layout().toolbar(PD, name).unwrap().items().len(),
        1
    );
}

#[test]
fn an_own_tab_shows_the_toolbars_put_into_it() {
    let mut ws = part();
    let bar = ws.add_own_toolbar("Bar", false).unwrap();
    ws.add_to_toolbar(bar, "pad");
    let tab = ws.add_own_tab("Mine").unwrap();
    assert_eq!(ws.ribbon_tab(), Some(tab));
    assert_eq!(names(&ws), [bar], "a toolbar in no tab is in all");
    assert!(ws.set_bar_in_tab(tab, "tb_dress_up", true));
    assert!(ws.set_bar_in_tab(tab, bar, true));
    assert_eq!(names(&ws), ["tb_dress_up", bar]);
    // The switcher has a row for it, which the workspace can start.
    let row = ws.own_tab_rows()[0];
    ws.set_ribbon_tab("tab_solid");
    assert!(!names(&ws).contains(&bar), "it is in the own tab only");
    assert!(names(&ws).contains(&"tb_dress_up"), "still in its own tab");
    assert!(ws.start(&row));
    assert_eq!(ws.ribbon_tab(), Some(tab));
    // The program's own arrangement cannot be taken apart.
    assert!(!ws.set_bar_in_tab("tab_solid", "tb_dress_up", false));
    // Deleting the shown tab goes back to the first.
    assert!(ws.delete_own(tab));
    assert_eq!(ws.ribbon_tab(), Some("tab_solid"));
    assert!(names(&ws).contains(&bar));
}

#[test]
fn favourites_are_a_toolbar_of_every_workbench() {
    let mut ws = part();
    assert!(ws.set_favourite("pad", true));
    assert!(!ws.set_favourite("pad", true));
    assert!(ws.is_favourite("pad"));
    assert_eq!(ws.bar_title(FAVOURITES), "FAVOURITES");
    let sketcher = WorkbenchId::Sketcher;
    assert!(ws.ribbon.layout().toolbar(sketcher, FAVOURITES).is_some());
    assert!(ws.set_favourite("pad", false));
    assert_eq!(ws.ribbon, RibbonPins::default());
}

#[test]
fn the_standard_layout_is_one_step_away_and_back() {
    let mut ws = part();
    ws.add_own_toolbar("Bar", true).unwrap();
    ws.set_ribbon_group("tb_dress_up", false);
    let mine = ws.ribbon.clone();
    assert!(ws.run("standard_layout"));
    assert_eq!(ws.ribbon, RibbonPins::default());
    assert!(ws.can_restore_layout());
    assert!(ws.restore_layout());
    assert_eq!(ws.ribbon, mine);
    // Reset ribbon, the older command, keeps the user's own toolbars.
    ws.reset_ribbon();
    assert_eq!(ws.custom().toolbars().len(), 1);
}

#[test]
fn a_layout_goes_out_as_text_and_comes_back() {
    let mut ws = part();
    let key = ws.add_own_toolbar("Bar", true).unwrap();
    ws.add_to_toolbar(key, "pad");
    let text = ws.layout_text();
    let mut other = part();
    assert_eq!(other.import_layout(&text), Ok(Vec::new()));
    assert_eq!(other.ribbon, ws.ribbon);
    assert!(other.can_restore_layout());
    for bad in ["", "{}", "[1]", "{\"version\": 1}"] {
        assert!(other.import_layout(bad).is_err(), "{bad}");
    }
    assert_eq!(other.ribbon, ws.ribbon, "a refused text changes nothing");
}

/// A small build, or an older one, skips what it does not have and hands it
/// on unchanged.
#[test]
fn names_this_build_does_not_have_are_kept() {
    let stored = json!({
        "version": 1,
        "groups": {
            "tb_of_later": {"large": ["later_tool"], "small": [], "menu": []},
            "tb_dress_up": {"large": ["later_tool"], "small": [], "menu": []},
        },
        "current": {"fam_later": "later_tool"},
        "hidden": {"wb_later": {"groups": ["tb_x"], "families": []}},
        "layout": {"wb_part_design": {"left": ["tb_of_later"]}},
        "custom": {
            "toolbars": [{"key": "user_1", "title": "Bar", "workbench": null,
                "tools": ["pad", "later_tool"]}],
            "tabs": [], "in_tabs": {}, "groups": {},
        },
    });
    let pins = RibbonPins::from_json(&stored.to_string());
    let bar = pins.layout().toolbar(PD, "user_1").unwrap();
    assert_eq!(bar.commands, ["pad"]);
    assert_eq!(pins.layout().custom().missing(), ["later_tool"]);
    let again: Value = serde_json::from_str(&pins.to_json()).unwrap();
    assert_eq!(
        again["groups"]["tb_of_later"]["large"],
        json!(["later_tool"])
    );
    assert_eq!(
        again["groups"]["tb_dress_up"]["large"],
        json!(["later_tool"])
    );
    assert_eq!(again["current"]["fam_later"], "later_tool");
    assert_eq!(again["hidden"]["wb_later"]["groups"], json!(["tb_x"]));
    assert_eq!(
        again["layout"]["wb_part_design"]["left"],
        json!(["tb_of_later"])
    );
    assert_eq!(
        again["custom"]["toolbars"][0]["tools"],
        json!(["pad", "later_tool"])
    );
}
