// SPDX-License-Identifier: AGPL-3.0-or-later
//! The document model (docs/design/core-split.md): documents and what they
//! hold (parts, products, drawings, analyses), their files, parameters, and
//! the update that builds their geometry. It knows nothing of sessions,
//! commands, workbenches or options: those are `kangal-core`, which passes all
//! of this on under the same names (`kangal_core::doc` is `kangal_model::doc`).

pub mod absent;
pub mod analysis;
pub mod analysis_fields;
pub mod analysis_format;
#[doc(hidden)]
pub mod analysis_results;
pub mod analysis_stress;
pub mod artisan;
pub mod artisan_blocks;
pub mod artisan_cluster;
pub mod artisan_curves;
pub mod artisan_cuts;
mod artisan_deform;
pub mod artisan_dimension;
mod artisan_evaluate;
pub mod artisan_features;
mod artisan_field_blocks;
pub mod artisan_fields;
pub mod artisan_fragment;
pub mod artisan_geometry;
pub mod artisan_host;
mod artisan_infill;
pub mod artisan_joins;
pub mod artisan_layout_edits;
mod artisan_limits;
pub mod artisan_macro;
mod artisan_meetings;
mod artisan_mesh_blocks;
pub mod artisan_nodes;
pub mod artisan_part;
mod artisan_pieces;
mod artisan_planar;
mod artisan_rounds;
pub mod artisan_shapes;
pub mod artisan_solids;
mod artisan_stiffener;
pub mod artisan_surfaces;
mod artisan_table_curve;
mod artisan_text;
mod artisan_texture;
pub mod artisan_topology;
pub mod asm_chain;
pub mod asm_constraint;
pub mod asm_copy;
pub mod asm_datum;
pub mod asm_doubled;
pub mod asm_flexible;
pub mod asm_follow;
pub mod asm_limits;
pub mod asm_linkage;
pub mod asm_mirror;
#[doc(hidden)]
pub mod asm_notes;
pub mod asm_place;
pub mod asm_relations;
pub mod asm_requests;
pub mod asm_seats;
mod asm_sides;
pub mod bill;
pub mod bladed_wheel;
pub mod body;
pub mod build;
pub mod cable_bundle;
pub mod cage_round;
pub mod cage_skin;
mod circle_touching;
pub mod clash;
pub mod clash_mesh;
pub mod command;
pub mod compass;
pub mod component_state;
pub mod computation;
pub mod curve_smooth;
pub mod cut_pieces;
mod cutter_reach;
pub mod cutting;
pub mod defeature;
pub mod dependence_net;
pub mod design_loop;
pub mod detail;
pub mod develop;
pub mod doc;
pub mod document_macros;
pub mod draft_angle;
pub mod drag_snap;
mod drawing_file;
pub mod drawing_format;
pub mod drawing_generate;
mod drawing_values;
pub mod dress_up;
pub mod effect;
pub mod explode;
pub mod export;
pub mod extract;
pub mod extrude;
mod face_paint;
mod failed_faces;
pub mod flat_outline;
pub mod form_finding;
pub mod format;
pub mod found;
pub mod frame;
pub mod freeform;
mod freeform_edits;
mod freeform_match;
mod freeform_match_sides;
mod freeform_moved;
mod freeform_moves;
mod freeform_points;
mod freeform_stages;
pub mod graph_format;
pub mod graphics;
pub mod grip;
pub mod gsd_curve;
pub mod gsd_primitive;
pub mod gsd_surface;
pub mod gsd_wire;
pub mod hole;
pub mod hole_list;
pub mod hose;
pub mod identity;
pub mod implicit;
pub mod import;
pub mod in_context;
pub mod instance_name;
pub mod item;
mod kept;
pub mod kept_cuts;
pub mod kept_geometry;
pub mod kept_looks;
pub mod kinematics;
pub mod law;
pub mod layup;
pub mod lens;
pub mod let_go;
pub mod links;
pub mod lost_picks;
pub mod matching;
pub mod material;
pub mod measure;
pub mod mesh_tools;
pub mod middle_sizes;
pub mod mould_halves;
pub mod mould_holes;
pub mod move_face;
pub mod multi_sections;
pub mod named_views;
pub mod numbering;
mod open_chain;
pub mod operations;
pub mod organisation;
pub mod own_parts;
mod parallel;
pub mod params;
pub mod part_notes;
pub mod part_number;
pub mod pattern;
mod picked;
pub mod pieces;
pub mod pipe_run;
pub mod plugin_result;
pub mod product;
pub mod product_cuts;
pub mod product_format;
mod product_format_held;
#[cfg(test)]
mod product_format_tests;
mod product_format_welds;
pub mod product_version;
pub mod product_versions;
pub mod profile_source;
pub mod projection;
pub mod reference;
pub mod regroup;
pub mod replace;
mod replace_solid;
pub mod revolution;
pub mod rib;
pub mod screw_holes;
pub mod sew_surface;
pub mod shape_compare;
pub mod shape_text;
pub mod shaping;
pub mod sheet_metal;
pub mod shell;
pub mod shop_notes;
pub mod sketch_analysis;
pub mod sketch_positioning;
pub mod sketch_tree;
pub mod skin_check;
pub mod skin_fillet;
pub mod solid_combine;
pub mod spline_shape;
pub mod spline_ways;
pub mod spring;
pub mod stand_in;
pub mod standard_part;
pub mod stiffener;
pub mod surface_check;
mod surface_ends;
pub mod surface_fillet;
pub mod surface_ops;
pub mod surface_sweep;
pub mod surface_texture;
mod surface_trim;
mod surface_trim_pieces;
mod surface_turn_ends;
pub mod table_curve;
pub mod taking_apart;
pub mod template;
/// Helpers the tests of several crates use.
#[cfg(test)]
#[allow(dead_code, unused_imports)] // Each test program uses a part.
mod test_support;
pub mod texture_ops;
pub mod texture_reach;
pub mod texture_solid;
pub mod thickness;
pub mod thin_profile;
pub mod thread;
pub mod thread_tap;
pub mod timings;
pub mod transformation;
pub mod tree_ops;
pub mod union_trim;
pub mod units;
pub mod unloaded;
pub mod update;
pub mod variant;
pub mod version;
pub mod view_settings;
pub mod volute;
pub mod weld_edge;
pub mod welds;
pub mod wireframe;
mod wireframe_meet;
mod wireframe_nearest;
mod wireframe_smooth;

pub use glam::{DVec2, DVec3};
pub use kangal_base::{
    base64, i18n, intern, name, platform, price, progress, progress_beside, progress_words, shared,
    sorting, workshop,
};
pub use kangal_drafting::{
    balloon_places, bend_rows, cell_formulas, drafting_symbols, drawing_block, drawing_bom,
    drawing_check, drawing_corner, drawing_cut, drawing_dim, drawing_dim_arrange, drawing_dim_box,
    drawing_dim_gaps, drawing_dim_look, drawing_hole, drawing_part_notes, drawing_pens,
    drawing_points, drawing_shape, drawing_source, drawing_style, drawing_true, drawing_view,
    drawing_view_label, drawing_view_look, drawing_view_room, drawing_weld, drawing_words,
    hatch_looks, hole_ring, sheet_compare, sheet_lists, sheet_pick, view_cast, view_parts,
    view_pictures, view_rules,
};
pub use kangal_kernel as kernel;
#[doc(hidden)]
pub use kangal_sketch::refs::reading_ids;
pub use kangal_sketch::{
    constrain, curve_offset, curve_steps, formula_curve, geom2, naming, sketch, sketch_label,
    sketch_pattern, spline, text_outline, tidy_sizes,
};
pub use kangal_vault::{content_hash, revision};

/// Drawings (`kangal_drafting::drawing`) and their files.
pub mod drawing {
    pub use crate::drawing_file::{read, source_text, to_json_at};
    pub use kangal_drafting::drawing::*;
}

/// Annotations of a drawing, and the values their texts link to.
pub mod drawing_annot {
    pub use crate::drawing_values::link_values;
    pub use kangal_drafting::drawing_annot::*;
}

/// Templates of sheets, and the values of their fields.
pub mod drawing_template {
    pub use crate::drawing_values::field_values;
    pub use kangal_drafting::drawing_template::*;
}
