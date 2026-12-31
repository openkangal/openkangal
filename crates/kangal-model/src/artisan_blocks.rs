// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks of the Artisan ribbon (docs/design/artisan-core.md §16): one
//! command for each node type worth a button, by area. Running the command
//! puts the block into the open graph (artisan_workbench.rs). The title,
//! the text and the help of a block are those of its node type.

/// Where a block is shown in its ribbon group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Large,
    Small,
    /// Only in the group's menu.
    Menu,
}

/// A node type with a command of its own.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub command: &'static str,
    pub node: &'static str,
    pub size: Size,
}

/// A ribbon group of blocks: its name (an i18n key) and its blocks.
pub struct Area {
    pub group: &'static str,
    pub blocks: &'static [Block],
}

const fn block(command: &'static str, node: &'static str, size: Size) -> Block {
    Block {
        command,
        node,
        size,
    }
}

const fn large(command: &'static str, node: &'static str) -> Block {
    block(command, node, Size::Large)
}

const fn small(command: &'static str, node: &'static str) -> Block {
    block(command, node, Size::Small)
}

const fn menu(command: &'static str, node: &'static str) -> Block {
    block(command, node, Size::Menu)
}

pub const AREAS: &[Area] = &[
    Area {
        group: "tb_ab_inputs",
        blocks: &[
            large("ab_slider", "input.slider@1"),
            large("ab_dimension", "part.dimension@1"),
            large("ab_geometry", "part.reference@1"),
            small("ab_number", "input.number@1"),
            small("ab_integer", "input.integer@1"),
            small("ab_toggle", "input.boolean@1"),
            small("ab_text", "input.text@1"),
            menu("ab_dropdown", "input.dropdown@1"),
            menu("ab_text_panel", "input.panel@1"),
        ],
    },
    Area {
        group: "tb_ab_items",
        blocks: &[
            large("ab_catalogue", "item.catalogue@1"),
            large("ab_standard_item", "item.standard@1"),
        ],
    },
    Area {
        group: "tb_ab_math",
        blocks: &[
            large("ab_expression", "part.expression@1"),
            large("ab_macro", "script.macro@1"),
            small("ab_add", "math.add@1"),
            small("ab_subtract", "math.subtract@1"),
            small("ab_multiply", "math.multiply@1"),
            small("ab_divide", "math.divide@1"),
            small("ab_compare", "math.compare@1"),
            small("ab_curve_mapper", "seq.graph_map@1"),
            menu("ab_power", "math.power@1"),
            menu("ab_round", "math.round@1"),
            menu("ab_min", "math.min@1"),
            menu("ab_max", "math.max@1"),
            menu("ab_sin", "math.sin@1"),
            menu("ab_cos", "math.cos@1"),
            menu("ab_if", "logic.if@1"),
            menu("ab_total", "math.total@1"),
            menu("ab_remainder", "math.modulo@1"),
            menu("ab_square_root", "math.sqrt@1"),
            menu("ab_exponential", "math.exp@1"),
            menu("ab_logarithm", "math.ln@1"),
            menu("ab_arc_sine", "math.asin@1"),
            menu("ab_arc_cosine", "math.acos@1"),
            menu("ab_to_radians", "math.radians@1"),
            menu("ab_to_degrees", "math.degrees@1"),
            menu("ab_text_join", "text.join@1"),
            menu("ab_text_split", "text.split@1"),
            menu("ab_text_fill", "text.fill@1"),
            menu("ab_text_replace", "text.replace@1"),
            menu("ab_text_length", "text.length@1"),
            menu("ab_absolute", "math.abs@1"),
            menu("ab_negate", "math.negate@1"),
            menu("ab_tangent", "math.tan@1"),
            menu("ab_arc_tangent", "math.atan2@1"),
            menu("ab_and", "math.and@1"),
            menu("ab_or", "math.or@1"),
            menu("ab_not", "math.not@1"),
        ],
    },
    Area {
        group: "tb_ab_lists",
        blocks: &[
            large("ab_series", "seq.series@1"),
            large("ab_range", "seq.range@1"),
            small("ab_list_item", "list.item@1"),
            small("ab_list_length", "list.length@1"),
            small("ab_cull", "list.cull@1"),
            small("ab_dispatch", "list.dispatch@1"),
            small("ab_graft", "tree.graft@1"),
            small("ab_flatten", "tree.flatten@1"),
            menu("ab_remap", "seq.remap@1"),
            menu("ab_list_shift", "list.shift@1"),
            menu("ab_list_reverse", "list.reverse@1"),
            menu("ab_list_sort", "list.sort@1"),
            menu("ab_simplify", "tree.simplify@1"),
            menu("ab_branch", "tree.branch@1"),
            menu("ab_sub_list", "list.sub@1"),
            menu("ab_split_list", "list.split@1"),
            menu("ab_partition", "list.partition@1"),
            menu("ab_insert_items", "list.insert@1"),
            menu("ab_replace_items", "list.replace@1"),
            menu("ab_remove_index", "list.cull_index@1"),
            menu("ab_remove_nth", "list.cull_nth@1"),
            menu("ab_repeat_list", "list.repeat@1"),
            menu("ab_duplicate_items", "list.duplicate@1"),
            menu("ab_weave", "list.weave@1"),
            menu("ab_distinct", "set.distinct@1"),
            menu("ab_compare_lists", "set.combine@1"),
            menu("ab_find_in_list", "set.find@1"),
            menu("ab_choose_stream", "logic.stream@1"),
            menu("ab_merge", "tree.merge@1"),
            menu("ab_entwine", "tree.entwine@1"),
            menu("ab_swap_rows", "tree.flip@1"),
            menu("ab_trim_tree", "tree.trim@1"),
            menu("ab_prune_tree", "tree.prune@1"),
            menu("ab_unflatten", "tree.unflatten@1"),
            menu("ab_tree_statistics", "tree.statistics@1"),
            menu("ab_path_mapper", "tree.map@1"),
            menu("ab_random", "seq.random@1"),
            menu("ab_split_domain", "seq.split_domain@1"),
            menu("ab_inside_domain", "seq.inside@1"),
            menu("ab_domain", "seq.domain@1"),
            menu("ab_bounds", "seq.bounds@1"),
            menu("ab_explode_tree", "tree.explode@1"),
        ],
    },
    Area {
        group: "tb_ab_points",
        blocks: &[
            large("ab_point", "vector.point@1"),
            small("ab_plane", "vector.plane@1"),
            small("ab_grid", "vector.grid@1"),
            small("ab_deconstruct", "vector.deconstruct@1"),
            small("ab_two_points", "vector.two_points@1"),
            menu("ab_distance", "vector.distance@1"),
            menu("ab_unit_vector", "vector.unit@1"),
            menu("ab_three_points", "plane.three_points@1"),
            menu("ab_plane_axes", "plane.axes@1"),
            menu("ab_plane_offset", "plane.offset@1"),
            menu("ab_plane_parts", "plane.parts@1"),
            menu("ab_vector_angle", "vector.angle@1"),
            menu("ab_vector_turn", "vector.turn@1"),
            menu("ab_polar_point", "vector.polar@1"),
            menu("ab_polar_grid", "vector.polar_grid@1"),
            menu("ab_hex_grid", "vector.hex_grid@1"),
            menu("ab_distinct_points", "vector.distinct@1"),
            menu("ab_closest_of", "vector.closest_of@1"),
            menu("ab_extreme_point", "geometry.extremum@1"),
            menu("ab_plane_between", "plane.between@1"),
            menu("ab_planes_meet", "intersect.planes@1"),
            menu("ab_scatter", "geometry.scatter@1"),
            menu("ab_points_inside", "body.contains@1"),
            menu("ab_dot_product", "vector.dot@1"),
            menu("ab_cross_product", "vector.cross@1"),
            menu("ab_amplitude", "vector.amplitude@1"),
            menu("ab_point_on_plane", "vector.on_plane@1"),
            menu("ab_vertices", "body.vertices@1"),
        ],
    },
    Area {
        group: "tb_ab_curves",
        blocks: &[
            large("ab_circle", "curve.circle@1"),
            large("ab_curve_divide", "curve.divide@1"),
            small("ab_line", "curve.line@1"),
            small("ab_rectangle", "curve.rectangle@1"),
            small("ab_polyline", "curve.polyline@1"),
            small("ab_spline", "curve.spline@1"),
            small("ab_curve_offset", "curve.offset@1"),
            small("ab_curve_fillet", "curve.fillet@1"),
            menu("ab_arc", "curve.arc@1"),
            menu("ab_curve_join", "curve.join@1"),
            menu("ab_curve_project", "curve.project@1"),
            menu("ab_curve_evaluate", "curve.evaluate@1"),
            menu("ab_helix", "curve.helix@1"),
            menu("ab_spiral", "curve.spiral@1"),
            menu("ab_spine", "curve.spine@1"),
            menu("ab_polygon", "curve.polygon@1"),
            menu("ab_ellipse", "curve.ellipse@1"),
            menu("ab_isocurve", "curve.iso@1"),
            menu("ab_boundary", "curve.boundary@1"),
            menu("ab_split_curve", "curve.split_at@1"),
            menu("ab_section", "geometry.section@1"),
            menu("ab_parallel", "curve.parallel@1"),
            menu("ab_extrapolate", "geometry.extrapolate@1"),
            menu("ab_connect", "curve.connect@1"),
            menu("ab_trim", "geometry.trim@1"),
            menu("ab_pieces", "geometry.pieces@1"),
            menu("ab_near", "geometry.near@1"),
            menu("ab_invert", "geometry.invert@1"),
            menu("ab_text_outlines", "curve.text@1"),
            menu("ab_table_curve", "curve.table@1"),
            menu("ab_curve_closest", "curve.closest@1"),
            menu("ab_curve_points", "curve.points@1"),
            menu("ab_curve_corners", "curve.corners@1"),
            menu("ab_curve_values", "curve.analysis@1"),
            menu("ab_offset_space", "curve.offset_space@1"),
            menu("ab_project_plane", "curve.project_plane@1"),
            menu("ab_curves_meet", "intersect.curve_curve@1"),
            menu("ab_curve_meets_surface", "intersect.curve_surface@1"),
        ],
    },
    Area {
        group: "tb_ab_surfaces",
        blocks: &[
            large("ab_surface_extrude", "surface.extrude@1"),
            small("ab_surface_sweep", "surface.sweep@1"),
            small("ab_pipe", "surface.pipe@1"),
            small("ab_pipe_variable", "surface.pipe_variable@1"),
            small("ab_surface_divide", "surface.divide@1"),
            menu("ab_faces", "body.faces@1"),
            menu("ab_edges", "body.edges@1"),
            menu("ab_faces_toward", "body.faces_toward@1"),
            menu("ab_surface_revolve", "surface.revolve@1"),
            menu("ab_fill", "surface.fill@1"),
            menu("ab_surface_sections", "surface.sections@1"),
            menu("ab_surface_between", "surface.between@1"),
            menu("ab_network", "surface.network@1"),
            menu("ab_surface_offset", "surface.offset@1"),
            menu("ab_thicken", "surface.thicken@1"),
            menu("ab_join", "geometry.join@1"),
            menu("ab_blend", "surface.blend@1"),
            menu("ab_cylinder", "surface.cylinder@1"),
            menu("ab_copy_faces", "surface.faces@1"),
            menu("ab_untrim", "surface.untrim@1"),
            menu("ab_healing", "surface.heal@1"),
            menu("ab_surface_evaluate", "surface.evaluate@1"),
            menu("ab_surface_closest", "surface.closest@1"),
            menu("ab_surface_part", "surface.part@1"),
            menu("ab_surface_of_points", "surface.of_points@1"),
            menu("ab_surfaces_meet", "intersect.surface_surface@1"),
        ],
    },
    Area {
        group: "tb_ab_bodies",
        blocks: &[
            large("ab_extrude", "solid.extrude@1"),
            large("ab_boolean", "solid.boolean@1"),
            small("ab_revolve", "solid.revolve@1"),
            small("ab_loft", "solid.loft@1"),
            small("ab_box", "solid.box@1"),
            small("ab_cap", "solid.cap@1"),
            small("ab_solid_fillet", "solid.fillet@1"),
            small("ab_solid_chamfer", "solid.chamfer@1"),
            menu("ab_pad", "solid.pad@1"),
            menu("ab_pocket", "solid.pocket@1"),
            menu("ab_hole", "solid.hole@1"),
            menu("ab_rib", "solid.rib@1"),
            menu("ab_slot", "solid.slot@1"),
            menu("ab_stiffener", "solid.stiffener@1"),
            menu("ab_shell", "solid.shell@1"),
            menu("ab_sphere", "solid.sphere@1"),
            menu("ab_thickness", "solid.thickness@1"),
            menu("ab_draft", "solid.draft@1"),
            menu("ab_split", "geometry.split@1"),
            menu("ab_sew", "solid.sew@1"),
            menu("ab_remove_faces", "solid.remove_faces@1"),
            menu("ab_fillet_variable", "solid.fillet_variable@1"),
            menu("ab_fillet_faces", "solid.fillet_faces@1"),
            menu("ab_fillet_over", "solid.fillet_over@1"),
            menu("ab_cut_pieces", "solid.pieces@1"),
        ],
    },
    Area {
        group: "tb_ab_transform",
        blocks: &[
            large("ab_move", "transform.move@1"),
            small("ab_rotate", "transform.rotate@1"),
            small("ab_mirror", "transform.mirror@1"),
            small("ab_scale", "transform.scale@1"),
            menu("ab_pattern_rectangular", "pattern.rectangular@1"),
            menu("ab_pattern_circular", "pattern.circular@1"),
            menu("ab_pattern_points", "pattern.points@1"),
            menu("ab_orient", "transform.orient@1"),
            menu("ab_stretch", "transform.stretch@1"),
            menu("ab_bend", "transform.bend@1"),
            menu("ab_twist", "transform.twist@1"),
            menu("ab_taper", "transform.taper@1"),
            menu("ab_shear", "transform.shear@1"),
            menu("ab_pull", "transform.pull@1"),
        ],
    },
    Area {
        group: "tb_ab_fields",
        blocks: &[
            large("ab_tpms_fill", "field.tpms@1"),
            large("ab_lattice_fill", "field.lattice@1"),
            small("ab_field_shell", "field.shell@1"),
            small("ab_field_boolean", "field.boolean@1"),
            small("ab_mesh", "mesh.of_field@1"),
            menu("ab_infill", "field.infill@1"),
            menu("ab_voronoi_fill", "field.voronoi@1"),
            menu("ab_field_offset", "field.offset@1"),
            menu("ab_voxel_grid", "field.grid@1"),
            menu("ab_sizes_near", "field.sizes_near@1"),
            menu("ab_sizes_along", "field.sizes_along@1"),
            menu("ab_field_values", "field.values@1"),
            menu("ab_mesh_to_solid", "mesh.to_solid@1"),
            menu("ab_mesh_sizes", "mesh.sizes@1"),
            menu("ab_mesh_parts", "mesh.parts@1"),
            menu("ab_mesh_of_points", "mesh.of_points@1"),
            menu("ab_mesh_boolean", "mesh.boolean@1"),
        ],
    },
    Area {
        group: "tb_ab_output",
        blocks: &[
            large("ab_output", "part.output@1"),
            small("ab_texture_output", "part.texture@1"),
            large("ab_panel", "view.values@1"),
            small("ab_measure", "geometry.measure@1"),
            small("ab_closest_point", "geometry.closest_point@1"),
            menu("ab_mass", "measure.mass@1"),
            menu("ab_distance_between", "measure.distance@1"),
            menu("ab_clash", "body.clash@1"),
            menu("ab_publish_number", "output.number@1"),
            menu("ab_publish_point", "output.point@1"),
        ],
    },
];

/// Every block, area by area.
pub fn blocks() -> impl Iterator<Item = &'static Block> {
    AREAS.iter().flat_map(|a| a.blocks.iter())
}

/// The block command `id` puts on the canvas.
pub fn of_command(id: &str) -> Option<&'static Block> {
    blocks().find(|b| b.command == id)
}

/// Whether an option of a node is the program's own (the blocks of a
/// cluster, why a dimension has no value) and not for the user to type.
pub fn is_inner_option(name: &str) -> bool {
    [
        crate::item::block::DATA,
        crate::artisan_macro::TEXT,
        crate::artisan_cluster::DEFINITION,
        crate::artisan_cluster::PASSES,
        crate::artisan_dimension::PROBLEM,
    ]
    .contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_is_a_known_node_type_and_named_once() {
        let reg = crate::artisan::registry();
        let mut seen = std::collections::BTreeSet::new();
        for b in blocks() {
            assert!(reg.get(b.node).is_some(), "{}", b.node);
            assert!(seen.insert(b.command), "{} twice", b.command);
            assert!(seen.insert(b.node), "{} twice", b.node);
        }
    }
}
