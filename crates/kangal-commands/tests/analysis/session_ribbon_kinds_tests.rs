// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which groups stand in the ribbon of an analysis: the common ones always,
//! those for one kind of study while a study of that kind is open
//! (docs/design/study-kinds.md, "The window").

use crate::analysis::{Filled, StudyKind, WAVE_PORTS};
use crate::bars::{analysis_of, Made};
use crate::study_map::MapEdit;
use crate::workspace::Workspace;

/// What every study of strength works with.
const COMMON: [&str; 8] = [
    "tb_ana_model",
    "tb_ana_connections",
    "tb_ana_mesh",
    "tb_ana_cases",
    "tb_ana_restraints",
    "tb_ana_loads",
    "tb_ana_solution",
    "tb_ana_checks",
];

/// The groups with a button of their own, and those behind the dots.
fn groups(ws: &Workspace) -> [Vec<&'static str>; 2] {
    let all = ws.ribbon_layout().into_iter();
    let (aside, shown): (Vec<_>, Vec<_>) = all.partition(|g| ws.ribbon_sets_aside(g));
    [shown, aside].map(|list| list.iter().map(|g| g.name).collect())
}

fn open(ws: &mut Workspace, kind: StudyKind) {
    let (after, at) = (None, None);
    let made = ws.map_edit(&MapEdit::Add { kind, after, at });
    let id = made.unwrap().expect("a new study");
    assert!(ws.choose_study(id));
}

#[test]
fn a_static_study_has_the_common_groups_alone() {
    let mut ws = analysis_of(Made::OneBody);
    open(&mut ws, StudyKind::Static);
    let [shown, aside] = groups(&ws);
    let others: Vec<_> = shown.iter().filter(|g| !COMMON.contains(g)).collect();
    assert!(others.is_empty(), "{others:?}");
    assert_eq!(shown, COMMON);
    for name in [
        "tb_ana_wave_ports",
        "tb_ana_conductors",
        "tb_ana_printing",
        "tb_ana_board",
        "tb_ana_blocks",
        "tb_ana_flow",
    ] {
        assert!(aside.contains(&name), "{name} in {aside:?}");
    }
}

#[test]
fn a_study_of_waves_has_its_ports_and_not_the_rest() {
    let mut ws = analysis_of(Made::OneBody);
    open(&mut ws, StudyKind::Form(Filled::usual(&WAVE_PORTS)));
    let [shown, aside] = groups(&ws);
    for name in ["tb_ana_wave_ports", "tb_ana_model", "tb_ana_mesh"] {
        assert!(shown.contains(&name), "{name} in {shown:?}");
    }
    for name in ["tb_ana_printing", "tb_ana_board", "tb_ana_blocks"] {
        assert!(aside.contains(&name), "{name} in {aside:?}");
    }
}

/// Before the first study the ribbon is that of a static one, and a group
/// set aside is only out of sight: its commands stay where they are.
#[test]
fn without_a_study_the_ribbon_is_that_of_a_static_one() {
    let mut ws = analysis_of(Made::OneBody);
    let ids: Vec<_> = ws.study_map().cards.iter().map(|c| c.id).collect();
    for id in ids {
        ws.map_edit(&MapEdit::Remove(id)).unwrap();
    }
    assert!(ws.study_map().cards.is_empty());
    let without = groups(&ws);
    open(&mut ws, StudyKind::Static);
    assert_eq!(without, groups(&ws));
}
