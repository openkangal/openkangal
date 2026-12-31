// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `assembly` about what counts of a component and which
//! product holds it (docs/design/component-state.md).

use crate::commands::asm_new_part_at::NewPartAt;
use crate::commands::component_state::{ComponentState, LoadedComponents, MoveInto};
use crate::commands::stand_in::MakeStandIn;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_component_state")
            .on(ASM)
            .create(|_| Box::new(ComponentState::new())),
    );
    r.command(
        Cmd::new("asm_loading")
            .on(ASM)
            .create(|_| Box::new(LoadedComponents::new())),
    );
    r.command(
        Cmd::new("asm_stand_in")
            .on(ASM)
            .create(|_| Box::new(MakeStandIn::new())),
    );
    r.command(
        Cmd::new("asm_move_into")
            .on(ASM)
            .create(|_| Box::new(MoveInto::new())),
    );
    r.command(
        Cmd::new("asm_new_part_at")
            .on(ASM)
            .create(|_| Box::new(NewPartAt::new())),
    );
    r.item("tb_product_structure", 35, "asm_new_part_at");
    r.item("tb_product_structure", 105, "asm_component_state");
    r.item("tb_product_structure", 108, "asm_loading");
    r.item("tb_product_structure", 109, "asm_stand_in");
    r.item("tb_product_structure", 115, "asm_move_into");
    r.help(crate::help::component_state::ENTRIES);
    r.help(crate::help::loading::ENTRIES);
    r.help(crate::help::stand_in::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("asm_component_state", "Component State", ""),
    ("asm_component_state_title", "Component State", ""),
    (
        "prompt_asm_component_state",
        "Select the components, then say what counts of them",
        "",
    ),
    ("f_asm_state_components", "Components", ""),
    ("f_asm_state_off", "Switched off", ""),
    ("f_asm_state_not_listed", "Not in lists", ""),
    ("f_asm_state_weightless", "Weighs nothing", ""),
    ("f_asm_state_lifted", "Its parts count one level up", ""),
    ("f_asm_state_typed", "Mass typed by hand", ""),
    ("f_asm_state_mass", "Mass (kg)", ""),
    ("f_asm_state_colour", "Colour in this product", ""),
    ("f_asm_state_clear", "See-through, %", ""),
    ("err_asm_state_none", "Select a component first", ""),
    ("err_asm_state_mass", "A mass is 0 kg or more", ""),
    (
        "note_asm_resting",
        "Constraints that rest while a component is off: {}",
        "",
    ),
    ("asm_row_off", "off", ""),
    ("asm_row_not_listed", "not listed", ""),
    ("asm_row_lifted", "parts one level up", ""),
    (
        "chk_component_mass",
        "The mass typed for {} is no mass",
        "",
    ),
    (
        "kin_part_off",
        "A component of the joint is switched off",
        "",
    ),
    // Loaded Components.
    ("asm_loading", "Loaded Components", ""),
    ("asm_loading_title", "Loaded Components", ""),
    ("prompt_asm_loading", "Select components, then OK", ""),
    ("prompt_asm_loading_ok", "OK opens and closes the files", ""),
    ("f_asm_loading_how", "Do", ""),
    ("asm_loading_unload", "Unload the selected", ""),
    ("asm_loading_load", "Load the selected", ""),
    ("asm_loading_all", "Load all", ""),
    ("asm_loading_rule", "Load by a rule", ""),
    ("f_asm_loading_components", "Components", ""),
    ("f_asm_loading_name", "Name has in it", ""),
    ("f_asm_loading_by_size", "Only large ones", ""),
    ("f_asm_loading_size", "Smallest size", ""),
    ("f_asm_loading_by_near", "Only near others", ""),
    ("f_asm_loading_near", "Near to", ""),
    ("f_asm_loading_distance", "Within", ""),
    ("f_asm_loading_by_most", "Only so many", ""),
    ("f_asm_loading_most", "At the most", ""),
    ("f_asm_loading_count", "Not loaded now", ""),
    ("err_asm_loading_none", "Select a component that shows a document", ""),
    (
        "err_asm_loading_near_none",
        "Select the components the others are to be near to",
        "",
    ),
    (
        "err_asm_loading_near",
        "The size of these components is not known yet: load them first",
        "",
    ),
    ("err_asm_loading_number", "A size or a distance is 0 or more", ""),
    ("note_asm_loading", "Components loaded or unloaded: {}", ""),
    (
        "note_asm_loading_stay",
        "These stay loaded, for they are not saved, active, flexible or of unknown size: {}",
        "",
    ),
    ("asm_row_unloaded", "not loaded", ""),
    ("absent_unloaded", "not loaded", ""),
    ("absent_unloaded_parts", "not loaded, its parts are not known", ""),
    // Stand-In.
    ("asm_stand_in", "Stand-In", ""),
    ("asm_stand_in_title", "Stand-In", ""),
    (
        "prompt_asm_stand_in",
        "Set how the outside is found, then OK makes a new part",
        "",
    ),
    ("f_stand_in_kind", "Made of", ""),
    ("stand_in_faces", "Outer faces", ""),
    ("stand_in_body", "Closed body", ""),
    ("f_stand_in_cell", "Fineness", ""),
    ("f_stand_in_shut", "Shut holes narrower than", ""),
    ("f_stand_in_triangles", "Triangles shown now", ""),
    (
        "err_stand_in_number",
        "The fineness is more than 0, the width of the holes 0 or more",
        "",
    ),
    ("err_stand_in_nothing", "Nothing is shown to make it of", ""),
    (
        "err_stand_in_cells",
        "So fine it does not fit into memory: take a larger fineness",
        "",
    ),
    ("stand_in_name", "{} Stand-In", ""),
    ("stand_in_of", "Stands for", ""),
    ("stand_in_id", "Id of the source", ""),
    ("stand_in_saved", "Source saved", ""),
    ("stand_in_mass", "Mass of the source, kg", ""),
    ("stand_in_mass_unknown", "not known", ""),
    // Put into Product.
    ("asm_move_into", "Put into Product", ""),
    ("asm_move_into_title", "Put into Product", ""),
    (
        "prompt_asm_move_components",
        "Select the components that go into another product",
        "",
    ),
    (
        "prompt_asm_move_into",
        "Select the product they go into: a component that holds others, or the top row of the tree",
        "",
    ),
    ("f_asm_move_components", "Components", ""),
    ("f_asm_move_into", "Into", ""),
    (
        "err_asm_move_where",
        "Select the product they go into",
        "",
    ),
    (
        "err_asm_move_what",
        "Select a component of this product",
        "",
    ),
    (
        "err_asm_move_below",
        "A component does not go into itself",
        "",
    ),
    (
        "err_asm_move_there",
        "A component chosen is in that product already",
        "",
    ),
    (
        "err_asm_move_joint",
        "A joint of a mechanism holds the component: delete the joint first",
        "",
    ),
    (
        "prompt_asm_new_part_at",
        "Select where the origin of the new part is: a flat face, a point, an edge or an axis, or type it",
        "",
    ),
    ("asm_new_part_at", "New Part at a Place", ""),
    ("asm_new_part_at_title", "New Part at a Place", ""),
    ("f_asm_at_element", "At an element", ""),
    ("f_asm_at_x", "X", ""),
    ("f_asm_at_y", "Y", ""),
    ("f_asm_at_z", "Z", ""),
    ("f_asm_at_turn", "Turned about its Z", ""),
    (
        "note_asm_moved_constraints",
        "Constraints that went to another product with it: {}",
        "",
    ),
];
