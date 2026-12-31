// SPDX-License-Identifier: AGPL-3.0-or-later
//! The built-in modules (docs/design/registry.md): each registers the
//! commands, ribbon places, strings and help entries it owns. Adding a tool to
//! an existing area is a change to that area's module only; a new area is one
//! new file here and one line in [`BUILTIN`].

use crate::registry::Module;

mod workplaces;

#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::modules::analysis;
#[cfg(feature = "assembly")]
pub use kangal_cmd_assembly::modules::{
    assembly, kinematics, standard_parts as asm_standard_parts,
};
#[cfg(feature = "composite")]
pub use kangal_cmd_composite::modules::composites;
#[cfg(feature = "drafting")]
pub use kangal_cmd_drafting::modules::drafting;
pub use kangal_cmd_general::modules::{
    all_checks, data, documents, general, import, inspect, interface, knowledge, materials,
    messages, selection, settings, shell, site, standard_parts, tree_ops, update, view,
};
#[cfg(feature = "graph")]
pub use kangal_cmd_graph::modules::design_graph;
#[cfg(feature = "make")]
pub use kangal_cmd_make::modules::manufacturing;
#[cfg(feature = "part")]
pub use kangal_cmd_part::modules::{
    bar_frame, bladed_wheel, cable_bundle, found_features, hole_list, in_context, lens,
    machine_layout, middle_sizes, move_face, part_bodies, part_design, part_fillets, part_notes,
    part_pattern, part_transform, pipes, reference, sheet_metal, standard_part, tube,
};
pub use kangal_cmd_sketch::modules::{
    cam, sketch_3d, sketch_analysis, sketch_constraints, sketch_create, sketch_modify,
    sketch_palette,
};
#[cfg(feature = "surface")]
pub use kangal_cmd_surface::modules::{
    curve_laws, cutting, freeform, generative_shape_design, gsd_shape_ops, gsd_surfaces,
    gsd_wire_ops, shaping, surface_options, table_curves,
};
#[cfg(feature = "texture")]
pub use kangal_cmd_texture::modules::{artisan, from_mesh, generative_texture};

/// Every built-in module, in registration order.
pub const BUILTIN: &[Module] = &[
    Module {
        name: "shell",
        register: shell::register,
    },
    Module {
        name: "general",
        register: general::register,
    },
    Module {
        name: "settings",
        register: settings::register,
    },
    Module {
        name: "site",
        register: site::register,
    },
    Module {
        name: "messages",
        register: messages::register,
    },
    Module {
        name: "view",
        register: view::register,
    },
    Module {
        name: "interface",
        register: interface::register,
    },
    Module {
        name: "macros",
        register: kangal_macro::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "part_design",
        register: part_design::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "part_fillets",
        register: part_fillets::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "bladed_wheel",
        register: bladed_wheel::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "lens",
        register: lens::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "machine_layout",
        register: machine_layout::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "middle_sizes",
        register: middle_sizes::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "hole_list",
        register: hole_list::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "part_notes",
        register: part_notes::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "found_features",
        register: found_features::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "in_context",
        register: in_context::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "move_face",
        register: move_face::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "cable_bundle",
        register: cable_bundle::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "pipes",
        register: pipes::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "tube",
        register: tube::register,
    },
    Module {
        name: "standard_parts",
        register: standard_parts::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "bar_frame",
        register: bar_frame::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "standard_part",
        register: standard_part::register,
    },
    Module {
        name: "sketch_create",
        register: sketch_create::register,
    },
    Module {
        name: "sketch_modify",
        register: sketch_modify::register,
    },
    Module {
        name: "sketch_constraints",
        register: sketch_constraints::register,
    },
    Module {
        name: "sketch_palette",
        register: sketch_palette::register,
    },
    Module {
        name: "cam",
        register: cam::register,
    },
    Module {
        name: "inspect",
        register: inspect::register,
    },
    Module {
        name: "materials",
        register: materials::register,
    },
    Module {
        name: "import",
        register: import::register,
    },
    Module {
        name: "sketch_analysis",
        register: sketch_analysis::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "part_transform",
        register: part_transform::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "part_bodies",
        register: part_bodies::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "part_pattern",
        register: part_pattern::register,
    },
    Module {
        name: "update",
        register: update::register,
    },
    Module {
        name: "tree_ops",
        register: tree_ops::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "reference",
        register: reference::register,
    },
    Module {
        name: "sketch_3d",
        register: sketch_3d::register,
    },
    Module {
        name: "documents",
        register: documents::register,
    },
    Module {
        name: "data",
        register: data::register,
    },
    Module {
        name: "knowledge",
        register: knowledge::register,
    },
    Module {
        name: "all_checks",
        register: all_checks::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "generative_shape_design",
        register: generative_shape_design::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "gsd_surfaces",
        register: gsd_surfaces::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "gsd_shape_ops",
        register: gsd_shape_ops::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "gsd_wire_ops",
        register: gsd_wire_ops::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "table_curves",
        register: table_curves::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "curve_laws",
        register: curve_laws::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "shaping",
        register: shaping::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "surface_options",
        register: surface_options::register,
    },
    #[cfg(feature = "assembly")]
    Module {
        name: "kinematics",
        register: kinematics::register,
    },
    #[cfg(feature = "assembly")]
    Module {
        name: "asm_standard_parts",
        register: asm_standard_parts::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "cutting",
        register: cutting::register,
    },
    #[cfg(feature = "assembly")]
    Module {
        name: "assembly",
        register: assembly::register,
    },
    #[cfg(feature = "drafting")]
    Module {
        name: "drafting",
        register: drafting::register,
    },
    #[cfg(feature = "analysis")]
    Module {
        name: "analysis",
        register: analysis::register,
    },
    #[cfg(feature = "texture")]
    Module {
        name: "artisan",
        register: artisan::register,
    },
    #[cfg(feature = "graph")]
    Module {
        name: "design_graph",
        register: design_graph::register,
    },
    #[cfg(feature = "composite")]
    Module {
        name: "composites",
        register: composites::register,
    },
    #[cfg(feature = "make")]
    Module {
        name: "manufacturing",
        register: manufacturing::register,
    },
    #[cfg(feature = "part")]
    Module {
        name: "sheet_metal",
        register: sheet_metal::register,
    },
    #[cfg(feature = "surface")]
    Module {
        name: "freeform",
        register: freeform::register,
    },
    #[cfg(feature = "texture")]
    Module {
        name: "generative_texture",
        register: generative_texture::register,
    },
    #[cfg(feature = "texture")]
    Module {
        name: "from_mesh",
        register: from_mesh::register,
    },
    Module {
        name: "selection",
        register: selection::register,
    },
    // The last one: it moves what the others have placed.
    Module {
        name: "workplaces",
        register: workplaces::register,
    },
];
