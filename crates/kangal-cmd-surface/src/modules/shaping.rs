// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `shaping`: the shape tools (docs/design/surface-options.md §5 to §9).
//! Corner stands in WIREFRAME before Connect Curve, Network in SURFACES beside
//! Multi-sections Surface, Near beside Extract, Untrim beside Trim, Deform
//! after the transformations.

use crate::commands::shaping::ShapingCommand;
use crate::registry::{Cmd, Factory, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    let tools: [(&str, &str, Factory); 6] = [
        ("gsd_corner", "Corner", |_| {
            Box::new(ShapingCommand::corner())
        }),
        ("gsd_network", "Network", |_| {
            Box::new(ShapingCommand::network())
        }),
        ("gsd_pattern", "SurfacePattern", |_| {
            Box::new(ShapingCommand::pattern())
        }),
        ("gsd_near", "Near", |_| Box::new(ShapingCommand::near())),
        ("gsd_untrim", "Untrim", |_| {
            Box::new(ShapingCommand::untrim())
        }),
        ("gsd_deform", "Deform", |_| {
            Box::new(ShapingCommand::deform())
        }),
    ];
    for (id, kind, factory) in tools {
        r.command(Cmd::new(id).on(PD).create(factory).order(1251));
        r.feature(FeatureHooks {
            kind,
            command: Some(id),
            tree_icon: id,
        });
    }
    r.item("tb_wireframe", 28, "gsd_corner");
    r.item("tb_surfaces", 75, "gsd_network");
    r.item("tb_gsd_operations", 17, "gsd_untrim");
    r.item("tb_gsd_operations", 22, "gsd_near");
    r.item("tb_gsd_operations", 34, "gsd_pattern");
    r.item("tb_gsd_operations", 35, "gsd_deform");
    super::cage::register(r);
    r.help(crate::help::shaping::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`: English in both columns until there
/// is a translation.
const TEXT: &[(&str, &str, &str)] = &[
    ("gsd_corner", "Corner", "Corner"),
    ("gsd_corner_title", "Corner Definition", "Corner Definition"),
    ("gsd_network", "Network Surface", "Network Surface"),
    (
        "gsd_network_title",
        "Network Surface Definition",
        "Network Surface Definition",
    ),
    ("gsd_near", "Near", "Near"),
    ("gsd_near_title", "Near Definition", "Near Definition"),
    ("gsd_untrim", "Untrim", "Untrim"),
    ("gsd_untrim_title", "Untrim Definition", "Untrim Definition"),
    ("gsd_deform", "Deform", "Deform"),
    ("gsd_deform_title", "Deform Definition", "Deform Definition"),
    ("f_corner_first", "First curve", "First curve"),
    ("f_corner_second", "Second curve", "Second curve"),
    ("f_corner_support", "Surface (optional)", "Surface (optional)"),
    ("f_corner_radius", "Radius", "Radius"),
    ("f_corner_solution", "Solution", "Solution"),
    ("f_corner_trim1", "Trim first curve", "Trim first curve"),
    ("f_corner_trim2", "Trim second curve", "Trim second curve"),
    (
        "err_corner_plane",
        "The curves do not lie in one plane: select the surface they lie on in the Surface box",
        "The curves do not lie in one plane: select the surface they lie on in the Surface box",
    ),
    (
        "err_corner_chain",
        "The pieces of a curve do not run on from one another",
        "The pieces of a curve do not run on from one another",
    ),
    (
        "err_corner_none",
        "No arc of this radius touches both curves",
        "No arc of this radius touches both curves",
    ),
    (
        "err_corner_smooth",
        "The curve has no sharp corner; pick a second curve for one between two",
        "The curve has no sharp corner; pick a second curve for one between two",
    ),
    (
        "err_corner_fit",
        "The arc does not fit at corner",
        "The arc does not fit at corner",
    ),
    ("f_gsd_corner_own", "Corner radius", "Corner radius"),
    ("f_network_first", "Curves one way", "Curves one way"),
    ("f_network_second", "Curves across", "Curves across"),
    (
        "f_network_tolerance",
        "Curves may miss each other by",
        "Curves may miss each other by",
    ),
    ("f_network_supports", "Tangent to (optional)", "Tangent to (optional)"),
    (
        "prompt_network_supports",
        "Select the surfaces the outer curves lie on, to leave them tangent (optional)",
        "Select the surfaces the outer curves lie on, to leave them tangent (optional)",
    ),
    (
        "err_gsd_network_support_off",
        "No outer curve lies on this surface over its whole length",
        "No outer curve lies on this surface over its whole length",
    ),
    (
        "err_gsd_network_tangent",
        "A curve of the net does not leave the surface tangent (curve in order across, angle): make it tangent first, with Connect Curve or a tangent of the Spline",
        "A curve of the net does not leave the surface tangent (curve in order across, angle): make it tangent first, with Connect Curve or a tangent of the Spline",
    ),
    (
        "err_gsd_network_corner",
        "Where two borders meet, their surfaces lie too differently to follow both (angle left)",
        "Where two borders meet, their surfaces lie too differently to follow both (angle left)",
    ),
    (
        "err_gsd_network_few",
        "Pick at least two curves each way",
        "Pick at least two curves each way",
    ),
    (
        "err_gsd_network_miss",
        "Two curves do not meet (curve one way, curve across, gap)",
        "Two curves do not meet (curve one way, curve across, gap)",
    ),
    (
        "err_gsd_network_order",
        "The curves are not met in the same order; pick them side by side in order",
        "The curves are not met in the same order; pick them side by side in order",
    ),
    (
        "f_near_element",
        "Element of several pieces",
        "Element of several pieces",
    ),
    ("f_near_place", "Near to", "Near to"),
    (
        "f_near_furthest",
        "Furthest piece instead",
        "Furthest piece instead",
    ),
    (
        "prompt_near_place",
        "Select the point, curve, plane or surface the piece is near",
        "Select the point, curve, plane or surface the piece is near",
    ),
    ("f_untrim_element", "Faces", "Faces"),
    ("f_untrim_holes", "Only the holes", "Only the holes"),
    (
        "prompt_untrim_face",
        "Select the face to take the borders off",
        "Select the face to take the borders off",
    ),
    (
        "err_untrim_one",
        "Pick faces or surfaces",
        "Pick faces or surfaces",
    ),
    (
        "err_untrim_closed",
        "The whole of this face cannot be laid out: it is closed both ways or runs into a pole",
        "The whole of this face cannot be laid out: it is closed both ways or runs into a pole",
    ),
    (
        "err_untrim_no_holes",
        "The face has no holes",
        "The face has no holes",
    ),
    ("f_deform_kind", "Shape", "Shape"),
    ("opt_deform_bend", "Bend", "Bend"),
    ("opt_deform_twist", "Twist", "Twist"),
    ("opt_deform_taper", "Taper", "Taper"),
    ("opt_deform_stretch", "Stretch", "Stretch"),
    ("opt_deform_shear", "Shear", "Shear"),
    ("opt_deform_pull", "Soft pull", "Soft pull"),
    ("opt_deform_flow", "Flow onto a curve", "Flow onto a curve"),
    (
        "opt_deform_size",
        "Size along each axis",
        "Size along each axis",
    ),
    (
        "opt_deform_flow_surface",
        "Flow onto a surface",
        "Flow onto a surface",
    ),
    ("opt_deform_cage", "Cage", "Cage"),
    (
        "opt_deform_raise",
        "Raised area",
        "Raised area",
    ),
    ("opt_deform_bulge", "Bulge, border kept", ""),
    ("f_deform_bulge_off", "Off the exact shape at most", ""),
    ("f_deform_bulge_border", "Border that stays", ""),
    (
        "deform_bulge_trimmed",
        "That of the whole surface beneath: a border inside it moves",
        "",
    ),
    (
        "err_deform_bulge_faces",
        "A bulge needs a surface of one face: take the face out with Extract first",
        "",
    ),
    (
        "err_deform_bulge_round",
        "The surface goes round and has no border there to keep: split it first",
        "",
    ),
    (
        "opt_deform_carry",
        "Curves onto curves",
        "Curves onto curves",
    ),
    (
        "f_deform_outline",
        "Outline on a face",
        "Outline on a face",
    ),
    (
        "f_deform_soft",
        "Width of the soft edge",
        "Width of the soft edge",
    ),
    (
        "f_deform_from",
        "From curves",
        "From curves",
    ),
    (
        "f_deform_to",
        "To curves",
        "To curves",
    ),
    (
        "f_deform_fades",
        "Only near the curves",
        "Only near the curves",
    ),
    (
        "f_deform_held",
        "Borders that stay",
        "Borders that stay",
    ),
    (
        "f_deform_hold",
        "Held in",
        "Held in",
    ),
    (
        "f_deform_cage_frame",
        "Box along the plane",
        "Box along the plane",
    ),
    (
        "f_deform_cage_count_x",
        "Points along X",
        "Points along X",
    ),
    (
        "f_deform_cage_count_y",
        "Points along Y",
        "Points along Y",
    ),
    (
        "f_deform_cage_count_z",
        "Points along Z",
        "Points along Z",
    ),
    (
        "f_deform_cage_local",
        "A point moves only what is near it",
        "A point moves only what is near it",
    ),
    (
        "err_deform_pairs",
        "One place of the From curves would go to two places: where two of them meet, their To curves must meet too",
        "One place of the From curves would go to two places: where two of them meet, their To curves must meet too",
    ),
    (
        "err_deform_pairs_count",
        "Pick as many To curves as From curves, in the same order",
        "Pick as many To curves as From curves, in the same order",
    ),
    (
        "err_deform_raise_face",
        "A raised area needs a surface or a face, not a curve",
        "A raised area needs a surface or a face, not a curve",
    ),
    (
        "err_deform_raise_open",
        "The outline must be one closed run of curves",
        "The outline must be one closed run of curves",
    ),
    (
        "err_deform_raise_corner",
        "The outline has a corner: round it with Corner first",
        "The outline has a corner: round it with Corner first",
    ),
    (
        "err_deform_raise_off",
        "The outline must lie on one face of the element, clear of its border: put it there with Projection",
        "The outline must lie on one face of the element, clear of its border: put it there with Projection",
    ),
    (
        "err_deform_raise_opening",
        "The face has an opening inside the outline",
        "The face has an opening inside the outline",
    ),
    (
        "err_deform_raise_room",
        "The soft edge is wider than the area has room for; it fits up to about",
        "The soft edge is wider than the area has room for; it fits up to about",
    ),
    (
        "err_deform_raise_middle",
        "The area cannot be moved so far: the face bends more tightly than the distance",
        "The area cannot be moved so far: the face bends more tightly than the distance",
    ),
    ("opt_deform_cure", "Tool for corners that close", ""),
    ("f_deform_held_face", "Face that is held (optional)", ""),
    ("f_cure_along", "Laminate grows along the skin (1e-6/K)", ""),
    ("f_cure_through", "Laminate grows through it (1e-6/K)", ""),
    ("f_cure_cooled", "It cools by (K)", ""),
    ("f_cure_shrink_along", "Resin shrinks it along the skin (%)", ""),
    ("f_cure_shrink_through", "Resin shrinks it through (%)", ""),
    ("f_cure_measured", "Right angle closes by, measured (0: computed)", ""),
    ("f_cure_tool", "Tool grows (1e-6/K)", ""),
    ("f_cure_warmed", "Tool gets warmer by (K)", ""),
    ("f_cure_told", "Right angle", ""),
    ("cure_told", "{}° from the tool to the part; the tool has {}°", ""),
    ("err_cure_surface", "Select a surface with faces", ""),
    ("err_cure_held", "The face that is held has to be one face of the element", ""),
    ("err_cure_shape", "Only flat faces and round ones along straight lines can be answered: a skin bent both ways keeps stress and needs a study", ""),
    ("err_cure_not_free", "A bend does not run through from border to border: it cannot turn freely, and stress stays in the part", ""),
    ("f_deform_cage_point", "Cage point", "Cage point"),
    ("f_deform_cage_x", "Move along X", "Move along X"),
    ("f_deform_cage_y", "Move along Y", "Move along Y"),
    ("f_deform_cage_z", "Move along Z", "Move along Z"),
    ("f_deform_onto_face", "Onto face", "Onto face"),
    ("f_deform_base_face", "From face", "From face"),
    (
        "err_deform_one_face",
        "Pick a surface of one face, or one of its faces",
        "Pick a surface of one face, or one of its faces",
    ),
    (
        "err_deform_beside",
        "The element reaches past the face it is taken from",
        "The element reaches past the face it is taken from",
    ),
    (
        "err_deform_flat",
        "Seen along the direction the element is only a line: pick another Direction",
        "Seen along the direction the element is only a line: pick another Direction",
    ),
    ("f_deform_x", "Factor along X", "Factor along X"),
    ("f_deform_y", "Factor along Y", "Factor along Y"),
    ("f_deform_z", "Factor along Z", "Factor along Z"),
    ("f_deform_onto", "Onto curve", "Onto curve"),
    ("f_deform_base", "From curve", "From curve"),
    (
        "f_deform_stretch",
        "Spread over the whole curve",
        "Spread over the whole curve",
    ),
    ("f_deform_element", "Element", "Element"),
    ("f_deform_axis", "Axis", "Axis"),
    ("f_deform_direction", "Direction", "Direction"),
    ("f_deform_center", "Point", "Point"),
    ("f_deform_angle", "Angle", "Angle"),
    ("f_deform_factor", "Factor at the end", "Factor at the end"),
    ("f_deform_distance", "Distance", "Distance"),
    ("f_deform_radius", "Reach", "Reach"),
    ("f_deform_reverse", "Reverse", "Reverse"),
    (
        "f_deform_middle",
        "From the middle to both sides",
        "From the middle to both sides",
    ),
    (
        "f_deform_to_ends",
        "As long as the element",
        "As long as the element",
    ),
    (
        "f_deform_skin",
        "Whole skin of the body",
        "Whole skin of the body",
    ),
    (
        "prompt_deform_axis",
        "Select a straight line or edge as the axis",
        "Select a straight line or edge as the axis",
    ),
    (
        "err_deform_axis",
        "The axis must be one straight line with a length",
        "The axis must be one straight line with a length",
    ),
    (
        "err_deform_flow_smooth",
        "The curve has a corner or a jump of its curvature: smooth it with Curve Smooth first",
        "The curve has a corner or a jump of its curvature: smooth it with Curve Smooth first",
    ),
    (
        "err_deform_flow_up",
        "The curve runs along the up direction somewhere: pick another Direction",
        "The curve runs along the up direction somewhere: pick another Direction",
    ),
    (
        "err_deform_direction",
        "Pick a direction: a curve has no side of its own",
        "Pick a direction: a curve has no side of its own",
    ),
    (
        "err_deform_value",
        "A factor and a reach must be above zero",
        "A factor and a reach must be above zero",
    ),
    (
        "err_deform_folds",
        "The shape would fold into itself: make the value smaller or the axis longer",
        "The shape would fold into itself: make the value smaller or the axis longer",
    ),
    ("gsd_pattern", "Surface Pattern", "Surface Pattern"),
    (
        "gsd_pattern_title",
        "Surface Pattern Definition",
        "Surface Pattern Definition",
    ),
    ("f_srf_pattern_kind", "Pattern", "Pattern"),
    ("opt_srf_pattern_rows", "Rows", "Rows"),
    ("opt_srf_pattern_round", "Round an axis", "Round an axis"),
    ("opt_srf_pattern_points", "At points", "At points"),
    ("opt_srf_pattern_curve", "Along a curve", "Along a curve"),
    ("f_srf_pattern_element", "Element", "Element"),
    ("f_srf_pattern_points", "Points", "Points"),
    (
        "f_srf_pattern_anchor",
        "Anchor (optional)",
        "Anchor (optional)",
    ),
    ("f_srf_pattern_curve", "Curve", "Curve"),
    (
        "f_srf_pattern_whole_curve",
        "Spread over the whole curve",
        "Spread over the whole curve",
    ),
    (
        "f_srf_pattern_turning",
        "Turn with the curve",
        "Turn with the curve",
    ),
    ("f_srf_pattern_left_out", "Left out", "Left out"),
    (
        "srf_pattern_click_one",
        "None; click the ring of a copy",
        "None; click the ring of a copy",
    ),
    (
        "err_pattern_curve_short",
        "The copies run past the end of the curve: fewer instances or a smaller spacing",
        "The copies run past the end of the curve: fewer instances or a smaller spacing",
    ),
    ("f_srf_pattern_direction", "Direction", "Direction"),
    (
        "f_srf_pattern_direction2",
        "Second direction",
        "Second direction",
    ),
    ("f_srf_pattern_axis", "Axis", "Axis"),
    ("f_srf_pattern_count", "Instances", "Instances"),
    ("f_srf_pattern_spacing", "Spacing", "Spacing"),
    ("f_srf_pattern_angle", "Angular spacing", "Angular spacing"),
    (
        "f_srf_pattern_whole",
        "Spread over the whole turn",
        "Spread over the whole turn",
    ),
    ("f_srf_pattern_reverse", "Reverse", "Reverse"),
    ("f_srf_pattern_count2", "Rows", "Rows"),
    ("f_srf_pattern_spacing2", "Row spacing", "Row spacing"),
    (
        "f_srf_pattern_staggered",
        "Every other row by half a step",
        "Every other row by half a step",
    ),
    (
        "prompt_pattern_axis",
        "Select the axis: a line, an edge or a round face",
        "Select the axis: a line, an edge or a round face",
    ),
    (
        "err_pattern_axis",
        "The element gives no axis",
        "The element gives no axis",
    ),
    (
        "err_pattern_many",
        "Too many copies: at most 2000",
        "Too many copies: at most 2000",
    ),
    (
        "err_pattern_turn",
        "The copies go round more than once and would lie on each other",
        "The copies go round more than once and would lie on each other",
    ),
    (
        "err_surface_pattern_spacing",
        "A spacing is zero, or the two directions are the same",
        "A spacing is zero, or the two directions are the same",
    ),
];
