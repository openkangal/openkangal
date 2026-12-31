// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `tool_search` with the built-in modules installed.

use crate::help;
use crate::i18n::tr;
use crate::session::Session;
use crate::tool_search::*;
use crate::workbench::{command_info, commands, WorkbenchId};

fn ids(s: &Session, q: &str) -> Vec<&'static str> {
    s.search_tools(q).iter().map(|h| h.id).collect()
}

/// A session in the Sketcher, on a sketch of the xy plane.
fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    s
}

#[test]
fn name_prefix_ranks_before_words_and_summaries() {
    let s = sketcher();
    let hits = ids(&s, "circ");
    assert_eq!(hits.first(), Some(&"circle"), "{hits:?}");
    // The modes are one row, not one row each.
    assert!(!hits.contains(&"circle_3pt"), "{hits:?}");
    assert_eq!(ids(&s, "rect")[0], "rectangle");
}

#[test]
fn description_only_hits_do_not_follow_name_hits() {
    let s = Session::new();
    // Offset and Elongated Hole only mention circles in their summaries.
    let hits = ids(&s, "circ");
    assert!(!hits.contains(&"offset"), "{hits:?}");
    assert!(!hits.contains(&"elongated_hole"), "{hits:?}");
}

#[test]
fn matching_ignores_case_and_finds_later_words() {
    let s = Session::new();
    assert_eq!(ids(&s, "PAD")[0], "pad");
    assert!(ids(&s, "center").contains(&"rectangle_centered"));
}

#[test]
fn synonyms_find_the_tool() {
    let s = Session::new();
    // Extrude and Revolve are tools of their own (the SURFACE tab);
    // the synonyms still find Pad and Shaft after them.
    assert_eq!(ids(&s, "extrude")[0], "gsd_extrude");
    assert!(ids(&s, "extrude").contains(&"pad"));
    // "cut" finds the sheet metal Cutout by its name, the Edit command Cut and
    // Pocket.
    assert_eq!(ids(&s, "cut")[0], "sm_cutout");
    assert!(ids(&s, "cut").contains(&"pocket"));
    assert!(ids(&s, "cut").contains(&"cut"));
    assert_eq!(ids(&s, "revolve")[0], "gsd_revolve");
    assert!(ids(&s, "revolve").contains(&"shaft"));
    // "round" is the Sketcher's Corner and Part Design's Edge Fillet:
    // the one of the current workbench first.
    assert_eq!(ids(&s, "round")[0], "edge_fillet");
    assert_eq!(ids(&sketcher(), "round")[0], "corner");
    // The block that rounds a number is first beside a graph only.
    let mut graph = Session::new();
    assert!(graph.set_ribbon_tab(crate::artisan_workbench::TAB));
    assert_eq!(ids(&graph, "round")[0], "ab_round");
}

#[test]
fn family_name_and_summary_words_match() {
    let s = Session::new();
    let hits = s.search_tools("circles");
    assert_eq!((hits[0].id, hits[0].name.as_str()), ("circle", "Circles"));
    let circles = hits.iter().filter(|h| h.name == "Circles").count();
    assert_eq!(circles, 1, "{hits:?}");
    // A word that only the library summary has.
    let found = commands().iter().find_map(|c| {
        let e = help::entry(c.id)?;
        let name = tr(s.lang, c.id).to_lowercase();
        let w = words(e.summary.get(s.lang))
            .into_iter()
            .find(|w| w.len() > 6 && !name.contains(w.as_str()))?;
        Some((c.id, w))
    });
    let (id, w) = found.expect("some summary has a distinctive word");
    assert!(ids(&s, &w).contains(&id), "{w}");
}

#[test]
fn hidden_tools_are_found() {
    let mut s = Session::new();
    s.set_ribbon_family("fam_circle", false);
    assert!(ids(&s, "circle").contains(&"circle"));
}

#[test]
fn a_mode_family_is_one_row_found_by_its_modes_names() {
    let mut s = Session::new();
    // Each mode family is one row whatever the query hits. Tools of
    // other workbenches may share a name (Drafting's Circle beside the
    // Wireframe's): a row is its name where it is.
    for q in ["rectangle", "circle", "arc", "measure", "3 point"] {
        let hits = s.search_tools(q);
        let mut names: Vec<_> = hits
            .iter()
            .map(|h| (h.name.clone(), h.location.clone()))
            .collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(n, names.len(), "{q}: {hits:?}");
    }
    // A mode's name finds the family and starts that mode.
    let hits = s.search_tools("3 point");
    let arcs = hits.iter().find(|h| h.name == "Arcs").expect("Arcs");
    assert!(arcs.id.contains("3pt"), "{arcs:?}");
    let hit = &s.search_tools("centered")[0];
    assert_eq!(
        (hit.id, hit.name.as_str()),
        ("rectangle_centered", "Rectangles")
    );
    assert_eq!(s.search_tools("measure item")[0].name, "Measure");
    assert_eq!(s.search_tools("measure item")[0].id, "measure_item");
    // The family's own name starts its current mode, as the button does.
    s.ribbon.note_used("circle_3pt");
    let hit = &s.search_tools("circles")[0];
    assert_eq!(hit.id, "circle_3pt");
    assert_eq!(hit.location, "Sketcher \u{203A} CREATE");
    // A family that is not a mode family keeps a row per command.
    let corner: Vec<_> = ids(&s, "chamfer");
    assert!(corner.contains(&"chamfer") && corner.contains(&"edge_chamfer"));
}

#[test]
fn disabled_row_has_a_reason_in_words() {
    let s = Session::new();
    // In Part Design the wireframe Circle comes first; the Sketcher's
    // follows, disabled, saying why.
    let hits = s.search_tools("circle");
    assert_eq!(hits[0].id, "gsd_circle");
    assert!(hits[0].enabled);
    let hit = hits.into_iter().find(|h| h.id == "circle").unwrap();
    assert!(!hit.enabled);
    assert_eq!(hit.reason.as_deref(), Some("Needs the Sketcher workbench"));
    assert_eq!(hit.location, "Sketcher \u{203A} CREATE");
    let undo = s.search_tools("undo").remove(0);
    assert_eq!(undo.reason.as_deref(), Some("Nothing to undo"));
    let pad = s.search_tools("pad").remove(0);
    assert!(pad.enabled && pad.reason.is_none());
}

/// "Symmetry" names a Part Design tool and a Sketcher tool. The one that can
/// start in the current workbench is first, so Enter (which runs the top row)
/// starts it; the other follows, unavailable.
#[test]
fn tools_that_can_start_now_rank_first() {
    let s = Session::new();
    let hits = s.search_tools("Symmetry");
    assert_eq!(hits[0].id, "part_symmetry", "{hits:?}");
    assert!(hits[0].enabled);
    let sketch = hits.iter().position(|h| h.id == "symmetry");
    assert!(
        sketch.is_some_and(|i| i > 0 && !hits[i].enabled),
        "{hits:?}"
    );
    // Every available row comes before every unavailable one.
    let first_off = hits.iter().position(|h| !h.enabled).unwrap();
    assert!(hits[first_off..].iter().all(|h| !h.enabled), "{hits:?}");

    // In the Sketcher it is the other way round.
    let s = sketcher();
    let hits = s.search_tools("Symmetry");
    assert_eq!(hits[0].id, "symmetry", "{hits:?}");
    assert!(hits[0].enabled);
}

#[test]
fn empty_and_unknown_queries_give_nothing() {
    let s = Session::new();
    assert!(s.search_tools("").is_empty());
    assert!(s.search_tools("   ").is_empty());
    assert!(s.search_tools("zzzqqq").is_empty());
}

#[test]
fn command_line_form_is_parsed() {
    assert_eq!(command_line_text("c:pad"), Some("pad"));
    assert_eq!(command_line_text("  C: Exit Sketch "), Some("Exit Sketch"));
    assert_eq!(command_line_text("c:"), Some(""));
    assert_eq!(command_line_text("pad"), None);
    assert_eq!(command_line_text("c"), None);
}

#[test]
fn command_line_names_resolve() {
    let s = Session::new();
    let t = |q: &str| command_line_target(&s, q);
    assert_eq!(t("c:pad"), Some("pad"));
    assert_eq!(t("c:PAD"), Some("pad"));
    assert_eq!(t("c:exit sketch"), Some("exit_sketch"));
    assert_eq!(t("c:exit_sketch"), Some("exit_sketch"));
    // A name, a mode's name, a family's name, an old id.
    assert_eq!(t("c:Centered Rectangle"), Some("rectangle_centered"));
    assert_eq!(t("c:circle_3pt"), Some("circle_3pt"));
    assert_eq!(t("c:circles"), Some("circle"));
    assert_eq!(t("c:element_standard"), Some("element_toggle"));
    // No synonyms and no part-words on Enter: "extrude" is the name of
    // the surface tool, not Pad's.
    assert_eq!(t("c:extrude"), Some("gsd_extrude"));
    assert_eq!(t("c:extr"), None);
    assert_eq!(t("c:pa"), None);
    assert_eq!(t("c:"), None);
}

#[test]
fn command_line_lists_prefix_matches_only() {
    let s = Session::new();
    let hits = ids(&s, "c:ci");
    assert!(
        hits.contains(&"circle") && hits.contains(&"circle_3pt"),
        "{hits:?}"
    );
    // "extrude" is a synonym of pad, not a prefix of its id or name:
    // only the surface tools named Extrude, Extrapolate, Extract and Extremum
    // (with its Polar form) and the graph blocks named alike are listed.
    assert_eq!(
        ids(&s, "c:extr"),
        [
            "gsd_extrude",
            "gsd_extrapolate",
            "gsd_extremum",
            "gsd_extremum_polar",
            "gsd_extract",
            "ab_extreme_point",
            "ab_extrapolate",
            "ab_surface_extrude",
            "ab_extrude"
        ]
    );
    assert!(ids(&s, "c:pa").contains(&"pad"));
}

#[test]
fn command_line_runs_or_says_why_not() {
    let mut s = Session::new();
    assert_eq!(
        s.run_command_line("c:pad"),
        CommandLineResult::Started("pad")
    );
    assert_eq!(s.run_command_line("c:nonsense"), CommandLineResult::Unknown);
    let CommandLineResult::Unavailable(id, why) = s.run_command_line("c:circle") else {
        panic!("circle needs the Sketcher");
    };
    assert_eq!(
        (id, why.as_str()),
        ("circle", "Needs the Sketcher workbench")
    );
    assert_eq!(s.active_id(), Some("pad"));
}

#[test]
fn every_synonym_names_a_command() {
    for (_, id) in SYNONYMS {
        assert!(command_info(id).is_some(), "{id}");
    }
}

/// Show in the ribbon: a row's pin is the group menu's box; a tool without a
/// button in sight says where it is.
#[test]
fn a_search_row_pins_its_tool_and_a_hidden_tool_says_where_it_is() {
    let mut s = Session::new();
    // A Part Design tool only in its group's menu: every CREATE command is a
    // button by default, so Groove is moved there first.
    let id = "groove";
    let create = place_of(&s, id).unwrap().group;
    assert_eq!(pin_state(&s, id), Some(true), "a small button");
    assert!(s.set_ribbon_pin(&create, id, false));
    let place = place_of(&s, id).unwrap();
    let name = tr(s.lang, id).to_owned();
    let hit = search(&s, &name).into_iter().find(|h| h.id == id).unwrap();
    assert_eq!(hit.pin, Some(false));
    // Chosen while only in the menu: the status line names the group.
    assert_eq!(s.run_found(id), Some(place.group.name));
    let note = s.status_text.clone().expect("a note");
    assert!(note.contains(tr(s.lang, place.group.name)), "{note}");
    s.cancel();
    // The pin: the same state as the group menu's box; the large buttons
    // are full, so it is a small one again.
    assert!(s.toggle_search_pin(id));
    assert_eq!(pin_state(&s, id), Some(true));
    assert!(s.ribbon.on_ribbon(&place.group, place.key));
    assert!(s
        .ribbon_small(&place.group)
        .iter()
        .any(|i| i.key() == place.key));

    // Pinned and shown: no note.
    s.run_found(id);
    assert_eq!(s.status_text, None);
    s.cancel();
    // A hidden toolbar: the note says so.
    assert!(s.set_ribbon_group(place.group.name, false));
    s.run_found(id);
    let hidden = tr(s.lang, "search_found_hidden")
        .replacen("{}", &name, 1)
        .replacen("{}", tr(s.lang, place.group.name), 1);
    assert_eq!(s.status_text.as_deref(), Some(hidden.as_str()));
    s.cancel();
    // Unpin.
    assert!(s.toggle_search_pin(id));
    assert_eq!(pin_state(&s, id), Some(false));
    // A menu command has nothing to pin.
    assert_eq!(pin_state(&s, "options"), None);
    assert!(!s.toggle_search_pin("options"));
}
