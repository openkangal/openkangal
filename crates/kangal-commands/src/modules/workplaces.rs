// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `workplaces`: which trades have a workbench of their own
//! (docs/design/workplaces.md). It is registered last and moves what the
//! other modules have placed; the commands keep their names, so macros,
//! shortcuts and scripts know nothing of it.
//!
//! Decisions: Part Design keeps what shapes any part. What makes the parts of
//! one trade stood at the end of the menu of CREATE, where nobody looks for a
//! pump or a hose: it has a tab with its own row in the workbench menu. Whole
//! groups are named here, so that a command added to one of them comes along.

use crate::registry::{Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

const PIPES: &str = "tab_pipes";
const MACHINES: &str = "tab_machines";
const MACHINING: &str = "tab_machining";
const MANUFACTURING: &str = "tab_manufacturing";

/// A group made of commands of other groups.
struct Regrouped {
    name: &'static str,
    tab: &'static str,
    /// Its place among all groups of Part Design; the tabs follow it too:
    /// these stand behind Sheet Metal.
    order: u32,
    commands: &'static [&'static str],
}

const REGROUPED: &[Regrouped] = &[
    Regrouped {
        name: "tb_pipes",
        tab: PIPES,
        order: 205,
        commands: &["tube", "pipe_run", "hose", "cable_bundle"],
    },
    Regrouped {
        name: "tb_frames",
        tab: PIPES,
        order: 206,
        commands: &["bar_frame"],
    },
    Regrouped {
        name: "tb_wheels",
        tab: MACHINES,
        order: 207,
        commands: &["bladed_wheel", "volute", "stages"],
    },
    Regrouped {
        name: "tb_electric",
        tab: MACHINES,
        order: 208,
        commands: &["machine_layout", "core_layout", "antenna_layout"],
    },
    Regrouped {
        name: "tb_optics",
        tab: MACHINES,
        order: 209,
        commands: &["lens"],
    },
    // Beside the checks of a moulded part.
    Regrouped {
        name: "tb_make_moulds",
        tab: MANUFACTURING,
        order: 903,
        commands: &["mould_halves", "mould_holes"],
    },
];

/// Groups that go to another tab as they are.
const MOVED: &[(&str, &str)] = &[("tb_make_paths", MACHINING)];

/// Groups that stand in a second tab too, with their place there.
const SHARED: &[(&str, &str, u32)] = &[
    (PIPES, "tb_sketcher", 10),
    (PIPES, "tb_reference", 20),
    (MACHINES, "tb_sketcher", 10),
    (MACHINES, "tb_reference", 20),
    // First the tools and speeds, then the programs made for them. Before the
    // moved group too, for the ribbon has a shared one at its first place.
    (MACHINING, "tb_make_shop", 900),
];

pub fn register(r: &mut Registrar) {
    for g in REGROUPED {
        let group = Group {
            name: g.name,
            place: Place::Ribbon(PD, g.tab),
            order: g.order,
            large: g.commands,
            small: &[],
        };
        r.regroup(group, g.commands);
    }
    for (group, tab) in MOVED {
        r.move_group(group, tab);
    }
    for (tab, group, order) in SHARED {
        r.share_group(PD, tab, group, *order);
    }
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    (PIPES, "PIPES AND FRAMES", ""),
    ("tb_pipes", "PIPES AND CABLES", ""),
    ("tb_frames", "FRAMES", ""),
    (MACHINES, "MACHINE PARTS", ""),
    ("tb_wheels", "WHEELS AND CASINGS", ""),
    ("tb_electric", "ELECTRICAL", ""),
    ("tb_optics", "OPTICS", ""),
    // Not "Machining": the check of that name stands in the same drawer.
    (MACHINING, "CNC PROGRAMS", ""),
    ("wb_machining", "CNC Programs", ""),
    ("tb_make_moulds", "MOULDS", ""),
];
