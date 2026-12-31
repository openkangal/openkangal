// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ARTISAN tab of the Part Design ribbon (docs/design/artisan-core.md
//! §16): the workbench's own commands and one command for each block of
//! `kangal_core::artisan_blocks`. A block's name and help come from its node
//! type, so they are written once.

use crate::help::artisan_blocks::block_help;
use crate::registry::{Cmd, Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;
use kangal_core::artisan_blocks::{blocks, Area, Size, AREAS};
use kangal_core::artisan_workbench::TAB;
use kangal_core::help::ToolHelp;
use std::sync::OnceLock;

type Row = (&'static str, &'static str, &'static str);

pub(super) fn register(r: &mut Registrar) {
    r.group(Group {
        name: "tb_ab_graph",
        place: Place::Ribbon(PD, TAB),
        order: 300,
        large: &["artisan_create", "artisan_parameters", "artisan_leave"],
        small: &[],
    });
    r.item("tb_ab_graph", 10, "artisan_create");
    // The canvas stays open beside a sketch, and a design graph has one of
    // its own: leaving and fitting belong to no workbench.
    let commands = [
        ("artisan_parameters", true),
        ("artisan_leave", false),
        ("artisan_insert_file", true),
        ("fit_graph", false),
    ];
    for (i, (id, in_part)) in commands.into_iter().enumerate() {
        let i = i as u32;
        let cmd = Cmd::new(id).order(1300 + i);
        r.command(if in_part { cmd.on(PD) } else { cmd });
        r.item("tb_ab_graph", 20 + i, id);
    }
    for (i, area) in AREAS.iter().enumerate() {
        register_area(r, 301 + i as u32, area);
    }
    let derived = derived();
    r.help(derived.help);
    r.help(crate::help::artisan_blocks::ENTRIES);
    r.strings(derived.text);
    r.strings(TEXT);
}

fn register_area(r: &mut Registrar, order: u32, area: &'static Area) {
    let sized = |size| -> &'static [&'static str] {
        let ids: Vec<&'static str> = area
            .blocks
            .iter()
            .filter(|b| b.size == size)
            .map(|b| b.command)
            .collect();
        ids.leak()
    };
    r.group(Group {
        name: area.group,
        place: Place::Ribbon(PD, TAB),
        order,
        large: sized(Size::Large),
        small: sized(Size::Small),
    });
    for (k, b) in area.blocks.iter().enumerate() {
        let k = k as u32;
        r.command(Cmd::new(b.command).on(PD).order(1000 + order * 100 + k));
        r.item(area.group, k, b.command);
    }
}

/// The names and help of the blocks, made once from their node types.
struct Derived {
    text: &'static [Row],
    help: &'static [ToolHelp],
}

fn derived() -> &'static Derived {
    static DERIVED: OnceLock<Derived> = OnceLock::new();
    DERIVED.get_or_init(|| {
        let nodes = kangal_core::artisan::registry();
        let mut text: Vec<Row> = Vec::new();
        let mut help: Vec<ToolHelp> = Vec::new();
        for b in blocks() {
            let Some(def) = nodes.get(b.node) else {
                continue;
            };
            let name: &'static str = format!("{} Block", def.title).leak();
            text.push((b.command, name, name));
            help.push(block_help(b.command, def));
        }
        Derived {
            text: text.leak(),
            help: help.leak(),
        }
    })
}

/// `(key, English, Turkish)`: English for now in both columns.
const TEXT: &[Row] = &[
    (TAB, "ARTISAN", "ARTISAN"),
    (
        "artisan_parameters",
        "Parameters to Blocks",
        "Parameters to Blocks",
    ),
    ("artisan_leave", "Leave Graph", "Leave Graph"),
    ("fit_graph", "Fit Graph", ""),
    ("search_why_no_graph", "No graph is open", ""),
    (
        "artisan_insert_file",
        "Blocks from File...",
        "Blocks from File...",
    ),
    ("aw_to_file", "Save to File...", "Save to File..."),
    ("aw_blocks", "Blocks", "Blocks"),
    ("aw_times", "Show Times", "Show Times"),
    ("tb_ab_graph", "GRAPH", "GRAPH"),
    ("tb_ab_inputs", "INPUTS", "INPUTS"),
    ("tb_ab_items", "ITEMS", ""),
    ("tb_ab_math", "MATH", "MATH"),
    ("tb_ab_lists", "LISTS", "LISTS"),
    ("tb_ab_points", "POINTS", "POINTS"),
    ("tb_ab_curves", "CURVES", "CURVES"),
    ("tb_ab_surfaces", "SURFACES", "SURFACES"),
    ("tb_ab_bodies", "BODIES", "BODIES"),
    ("tb_ab_transform", "TRANSFORM", "TRANSFORM"),
    ("tb_ab_fields", "TEXTURES", "TEXTURES"),
    ("tb_ab_output", "OUTPUT", "OUTPUT"),
    ("aw_title", "Artisan", "Artisan"),
    ("aw_new", "New graph", "New graph"),
    ("aw_graphs", "Graphs of this part", "Graphs of this part"),
    ("aw_examples", "Examples", "Examples"),
    (
        "aw_hint",
        "Pick a block from the ribbon to start a graph",
        "Pick a block from the ribbon to start a graph",
    ),
    ("aw_split", "Split", "Split"),
    (
        "aw_split_tip",
        "The canvas beside the 3D view",
        "The canvas beside the 3D view",
    ),
    ("aw_canvas", "Canvas", "Canvas"),
    (
        "aw_canvas_tip",
        "The canvas fills the window",
        "The canvas fills the window",
    ),
    ("aw_view", "3D", "3D"),
    (
        "aw_view_tip",
        "The 3D view fills the window",
        "The 3D view fills the window",
    ),
    ("aw_rename", "Rename...", "Rename..."),
    ("aw_group", "Group", "Group"),
    ("aw_group_selection", "Group Selection", "Group Selection"),
    ("aw_ungroup", "Ungroup", "Ungroup"),
    ("aw_edit_text", "Edit Text...", "Edit Text..."),
    ("aw_add_note", "Add Note...", "Add Note..."),
    ("aw_remove_note", "Remove Note", "Remove Note"),
    ("aw_preview", "Show in 3D", "Show in 3D"),
    ("aw_align_left", "Align Left", "Align Left"),
    ("aw_align_top", "Align Top", "Align Top"),
    ("aw_stack", "Stack Evenly", "Stack Evenly"),
    ("aw_line_up", "Line Up Evenly", "Line Up Evenly"),
    ("aw_by_wires", "Arrange by Wires", "Arrange by Wires"),
    ("aw_cluster", "Cluster", "Cluster"),
    ("aw_make_cluster", "Make Cluster", "Make Cluster"),
    ("aw_open_cluster", "Open Cluster", "Open Cluster"),
    // Inside and outside of a cluster.
    ("ak_inside", "Look Inside", ""),
    ("ak_back", "Back", ""),
    ("ak_back_tip", "Leave the cluster", ""),
    ("ak_outside", "Ports and Settings...", ""),
    ("ak_outside_tip", "What the closed cluster shows of the blocks inside. A name typed here stands at the port, on the wire and in the settings.", ""),
    ("ak_settings", "Settings", ""),
    ("ak_none", "None", ""),
    ("ak_add", "Show another", ""),
    ("ak_up", "Move up", ""),
    ("ak_out", "Show it no longer", ""),
    // The user's own blocks.
    ("al_title", "Library", ""),
    ("al_title_tip", "Your own blocks, to drag onto the canvas", ""),
    ("al_again", "Read Again", ""),
    ("al_again_tip", "Look for what others saved to the folder meanwhile", ""),
    ("al_browser", "A browser has no library folder: Save to File keeps blocks there", ""),
    ("al_no_folder", "Name a folder for your own blocks. A shared one serves several people.", ""),
    ("al_empty", "Nothing here: select blocks on the canvas and choose Save to Library in their menu", ""),
    ("al_link", "Link", ""),
    ("al_link_tip", "A cluster placed from here then says when the library has another version. The part changes only when you choose Update from Library.", ""),
    ("al_version", "Version {}", ""),
    ("al_other", "the library has version {}", ""),
    ("al_changed_here", "changed here", ""),
    ("al_gone", "not in the library", ""),
    ("al_to_library", "Save to Library...", ""),
    ("al_update", "Update from Library", ""),
    ("al_unlink", "Follow the Library No Longer", ""),
    ("al_save_title", "Save to Library", ""),
    ("al_name", "Name", ""),
    ("al_group", "Group", ""),
    ("al_note", "What it does", ""),
    ("al_picture", "Picture", ""),
    ("al_new_version", "As version {} of the block of this name", ""),
    ("al_save", "Save Block", ""),
    ("aw_to_graph", "Dimensions to Graph", "Dimensions to Graph"),
    ("aw_drop", "Drop to add {}", "Drop to add {}"),
];
