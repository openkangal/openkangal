// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `from_mesh`: what is made and measured from a mesh of the part, such
//! as a 3D scan (docs/design/mesh-fit.md): Fit to Mesh, Align Mesh, Mesh
//! Deviation, Patch from Mesh, Curve on Mesh and Pull to Mesh, on the GENERATIVE TEXTURE tab of the Part Design ribbon.

use crate::commands::{
    AlignMesh, CurveOnMesh, FitToMesh, MeshDeviation, PatchFromMesh, PullToMesh,
};
use crate::registry::{Cmd, Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.group(Group {
        name: "tb_gt_from_mesh",
        place: Place::Ribbon(PD, "tab_gen_texture"),
        order: 225,
        large: &[
            "gt_mesh_fit",
            "gt_mesh_align",
            "gt_mesh_deviation",
            "gt_mesh_patch",
        ],
        small: &["gt_mesh_curve", "gt_mesh_pull"],
    });
    r.help(crate::help::from_mesh::ENTRIES);
    r.strings(TEXT);
    r.command(
        Cmd::new("gt_mesh_fit")
            .on(PD)
            .create(|_| Box::new(FitToMesh::default()))
            .order(1301),
    );
    r.item("tb_gt_from_mesh", 10, "gt_mesh_fit");
    r.command(
        Cmd::new("gt_mesh_align")
            .on(PD)
            .create(|_| Box::new(AlignMesh::default()))
            .order(1302),
    );
    r.item("tb_gt_from_mesh", 20, "gt_mesh_align");
    r.command(
        Cmd::new("gt_mesh_deviation")
            .on(PD)
            .create(|_| Box::new(MeshDeviation::default()))
            .order(1303),
    );
    r.item("tb_gt_from_mesh", 30, "gt_mesh_deviation");
    r.command(
        Cmd::new("gt_mesh_patch")
            .on(PD)
            .create(|_| Box::new(PatchFromMesh::default()))
            .order(1304),
    );
    r.item("tb_gt_from_mesh", 40, "gt_mesh_patch");
    r.command(
        Cmd::new("gt_mesh_curve")
            .on(PD)
            .create(|_| Box::new(CurveOnMesh::default()))
            .order(1305),
    );
    r.item("tb_gt_from_mesh", 50, "gt_mesh_curve");
    r.command(
        Cmd::new("gt_mesh_pull")
            .on(PD)
            .create(|_| Box::new(PullToMesh::default()))
            .order(1306),
    );
    r.item("tb_gt_from_mesh", 60, "gt_mesh_pull");
}

/// `(key, English, Turkish)`: the UI is English only for now, so both
/// columns hold the English text.
const TEXT: &[(&str, &str, &str)] = &[
    (
        "gt_mesh_patch",
        "Patch from Mesh",
        "",
    ),
    (
        "gt_mesh_patch_title",
        "Patch from Mesh",
        "",
    ),
    (
        "prompt_gt_mesh_patch",
        "Click the mesh on the free-form area; further clicks add to it",
        "",
    ),
    (
        "f_patch_mesh",
        "Mesh",
        "",
    ),
    (
        "f_patch_places",
        "Places clicked",
        "",
    ),
    (
        "f_patch_clear",
        "Clear the places",
        "",
    ),
    (
        "f_patch_edge",
        "Stops at edges sharper than",
        "",
    ),
    (
        "f_patch_turn",
        "Turns from the clicks by at most",
        "",
    ),
    (
        "f_patch_reach",
        "Distance from the clicks at most (0: any)",
        "",
    ),
    (
        "f_patch_order",
        "Degree",
        "",
    ),
    (
        "opt_patch_cubic",
        "3",
        "",
    ),
    (
        "opt_patch_quintic",
        "5",
        "",
    ),
    (
        "f_patch_spans_u",
        "Spans along",
        "",
    ),
    (
        "f_patch_spans_v",
        "Spans across",
        "",
    ),
    (
        "f_patch_refine",
        "Add spans where the mesh asks for them",
        "",
    ),
    (
        "f_patch_smooth",
        "Smoothness",
        "",
    ),
    (
        "opt_patch_near",
        "Nearer to the mesh",
        "",
    ),
    (
        "opt_patch_usual",
        "Usual",
        "",
    ),
    (
        "opt_patch_smooth",
        "Smoother",
        "",
    ),
    (
        "f_patch_tolerance",
        "Tolerance (0: the noise of the mesh)",
        "",
    ),
    (
        "f_patch_fit",
        "Fit the patch",
        "",
    ),
    (
        "f_patch_rms",
        "Root mean square deviation",
        "",
    ),
    (
        "f_patch_largest",
        "Largest deviation",
        "",
    ),
    (
        "f_patch_net",
        "Control points",
        "",
    ),
    (
        "f_patch_open",
        "Spans still too coarse",
        "",
    ),
    (
        "err_patch_few",
        "The region has too few points of the mesh for so many spans: take fewer spans or a larger region",
        "",
    ),
    (
        "err_patch_turns",
        "The region turns too far for one patch: lessen the turn from the clicks and make two",
        "",
    ),
    (
        "err_patch_folds",
        "The patch folds over itself: take a flatter region or a smoother patch",
        "",
    ),
    (
        "err_patch_failed",
        "No patch comes of this region",
        "",
    ),
    (
        "gt_mesh_curve",
        "Curve on Mesh",
        "",
    ),
    (
        "gt_mesh_curve_title",
        "Curve on Mesh",
        "",
    ),
    (
        "prompt_gt_mesh_curve",
        "Click places of the mesh the curve goes through",
        "",
    ),
    (
        "f_way_mesh",
        "Mesh",
        "",
    ),
    (
        "f_way_places",
        "Places",
        "",
    ),
    (
        "f_way_back",
        "Take back the last place",
        "",
    ),
    (
        "f_way_clear",
        "Clear the places",
        "",
    ),
    (
        "f_way_kind",
        "Between the places",
        "",
    ),
    (
        "opt_way_smooth",
        "One smooth curve",
        "",
    ),
    (
        "opt_way_shortest",
        "The shortest way, a corner at each place",
        "",
    ),
    (
        "f_way_closed",
        "Closed",
        "",
    ),
    (
        "f_way_tolerance",
        "Tolerance",
        "",
    ),
    (
        "f_way_length",
        "Length",
        "",
    ),
    (
        "f_way_largest",
        "Largest distance from the mesh",
        "",
    ),
    (
        "err_curve_places",
        "Click two places or more on the mesh; three for a closed curve",
        "",
    ),
    (
        "err_curve_apart",
        "The mesh does not hang together between two of the places",
        "",
    ),
    (
        "err_curve_failed",
        "No curve comes of these places",
        "",
    ),
    (
        "gt_mesh_pull",
        "Pull to Mesh",
        "",
    ),
    (
        "gt_mesh_pull_title",
        "Pull to Mesh",
        "",
    ),
    (
        "prompt_gt_mesh_pull",
        "Select the mesh the surface is to follow",
        "",
    ),
    (
        "prompt_gt_mesh_pull_face",
        "Click the face or surface that is pulled",
        "",
    ),
    (
        "f_pull_mesh",
        "Mesh",
        "",
    ),
    (
        "f_pull_face",
        "Surface",
        "",
    ),
    (
        "f_pull_spans",
        "Spans each way, at least",
        "",
    ),
    (
        "f_pull_held",
        "Border keeps",
        "",
    ),
    (
        "opt_pull_free",
        "Nothing",
        "",
    ),
    (
        "opt_pull_place",
        "Its place",
        "",
    ),
    (
        "opt_pull_tangent",
        "Its place and tangent planes",
        "",
    ),
    (
        "opt_pull_curvature",
        "Its place, tangent planes and curvature",
        "",
    ),
    (
        "f_pull_most",
        "Only points nearer than (0: all)",
        "",
    ),
    (
        "f_pull_smooth",
        "Smoothness",
        "",
    ),
    (
        "f_pull_pull",
        "Pull",
        "",
    ),
    (
        "f_pull_before",
        "Root mean square before",
        "",
    ),
    (
        "f_pull_after",
        "Root mean square after",
        "",
    ),
    (
        "f_pull_largest",
        "Largest deviation after",
        "",
    ),
    (
        "f_pull_moved",
        "Largest move of a control point",
        "",
    ),
    (
        "err_pull_no_face",
        "Click one face of a body or a surface",
        "",
    ),
    (
        "err_pull_few",
        "Too few points of the mesh lie over the surface for so many spans: take fewer spans, or let farther points count",
        "",
    ),
    ("tb_gt_from_mesh", "FROM A MESH", "FROM A MESH"),
    ("gt_mesh_fit", "Fit to Mesh", "Fit to Mesh"),
    ("gt_mesh_fit_title", "Fit to Mesh", "Fit to Mesh"),
    (
        "prompt_gt_mesh_fit",
        "Click the mesh on a face; further clicks add places of the same shape",
        "Click the mesh on a face; further clicks add places of the same shape",
    ),
    ("f_fit_mesh", "Mesh", "Mesh"),
    ("f_fit_places", "Places clicked", "Places clicked"),
    ("f_fit_clear", "Clear places", "Clear places"),
    ("f_fit_shape", "Shape", "Shape"),
    ("f_fit_angle", "Angle tolerance", "Angle tolerance"),
    (
        "f_fit_distance",
        "Distance tolerance (0: from the noise)",
        "Distance tolerance (0: from the noise)",
    ),
    (
        "f_fit_round",
        "With circle or sphere",
        "With circle or sphere",
    ),
    ("f_fit_found", "Found", "Found"),
    ("f_fit_radius", "Radius", "Radius"),
    ("f_fit_half_angle", "Half angle", "Half angle"),
    ("f_fit_length", "Length", "Length"),
    ("f_fit_area", "Area", "Area"),
    ("f_fit_mean", "Mean deviation", "Mean deviation"),
    ("f_fit_largest", "Largest deviation", "Largest deviation"),
    ("opt_fit_auto", "Automatic", "Automatic"),
    ("opt_fit_plane", "Plane", "Plane"),
    ("opt_fit_cylinder", "Cylinder", "Cylinder"),
    ("opt_fit_sphere", "Sphere", "Sphere"),
    ("opt_fit_cone", "Cone", "Cone"),
    ("fit_hole", "Cylinder, hollow", "Cylinder, hollow"),
    ("fit_hollow_sphere", "Sphere, hollow", "Sphere, hollow"),
    ("fit_hollow_cone", "Cone, hollow", "Cone, hollow"),
    (
        "err_fit_no_mesh",
        "Select a mesh: an imported one or the result of Convert to Mesh",
        "Select a mesh: an imported one or the result of Convert to Mesh",
    ),
    (
        "err_fit_no_place",
        "Click the mesh in the view on the face to fit",
        "Click the mesh in the view on the face to fit",
    ),
    (
        "err_fit_none",
        "No such shape there: choose another one, raise the tolerances or click elsewhere",
        "No such shape there: choose another one, raise the tolerances or click elsewhere",
    ),
    ("gt_mesh_align", "Align Mesh", "Align Mesh"),
    ("gt_mesh_align_title", "Align Mesh", "Align Mesh"),
    (
        "prompt_gt_mesh_align",
        "Select the imported mesh to move",
        "Select the imported mesh to move",
    ),
    (
        "prompt_gt_mesh_align_datum",
        "Select a plane, a line or a point fitted to the mesh",
        "Select a plane, a line or a point fitted to the mesh",
    ),
    ("f_align_mesh", "Mesh", "Mesh"),
    ("f_align_way", "Laid on", ""),
    ("opt_align_datums", "Axes and planes, by its datums", ""),
    ("opt_align_body", "A body, by best fit", ""),
    ("f_align_body", "Body", ""),
    ("f_align_start", "Starts from", ""),
    ("opt_align_any", "Any side: all ways round are tried", ""),
    ("opt_align_lies", "Where it lies", ""),
    ("opt_align_pairs", "Pairs of places", ""),
    ("f_align_pairs", "Pairs", ""),
    ("f_align_faces", "Fit on these faces only", ""),
    ("f_align_clear", "Clear pairs and faces", ""),
    ("f_align_choose", "Leave out what belongs to something else", ""),
    ("f_align_most", "Leave out what is farther than (0: nothing)", ""),
    ("f_align_find", "Find the best fit", ""),
    ("f_align_ways", "It fits as well", ""),
    ("align_ways", "way {} of {}", ""),
    ("f_align_next", "Show the next way", ""),
    ("f_align_rms", "Root mean square deviation", ""),
    ("f_align_largest", "Largest deviation", ""),
    ("f_align_kept", "Part of the mesh that counts", ""),
    ("f_align_free", "Not held by the shape", ""),
    ("align_free_slide", "it can slide", ""),
    ("align_free_turn", "it can turn", ""),
    ("align_free_both", "it can turn and slide", ""),
    ("prompt_gt_mesh_align_faces", "Click faces of the body to fit on them alone", ""),
    ("prompt_gt_mesh_align_from", "Click a place of the mesh", ""),
    ("prompt_gt_mesh_align_to", "Click the same place of the body", ""),
    ("err_align_not_found", "Press Find the best fit first", ""),
    (
        "err_align_no_fit",
        "The mesh does not come to rest on this body: give three pairs of places, or let more of it count",
        "",
    ),
    (
        "err_align_pairs",
        "Click three pairs or more that do not lie on one line",
        "",
    ),
    ("err_align_pair_mesh", "Click the mesh that is moved", ""),
    ("err_align_pair_body", "Click the body the mesh is laid on", ""),
    ("err_align_pair_view", "Click the place in the view, not in the tree", ""),
    ("err_align_face", "Click a face of the body the mesh is laid on", ""),
    ("f_align_first", "First datum", "First datum"),
    ("f_align_first_to", "Points along", "Points along"),
    ("f_align_second", "Second datum", "Second datum"),
    ("f_align_second_to", "Points along", "Points along"),
    ("f_align_third", "Third datum", "Third datum"),
    (
        "f_align_along",
        "Move the datums beside it too",
        "Move the datums beside it too",
    ),
    ("f_align_turn", "Turned by", "Turned by"),
    ("f_align_shift", "Moved by", "Moved by"),
    ("opt_align_x", "X", "X"),
    ("opt_align_y", "Y", "Y"),
    ("opt_align_z", "Z", "Z"),
    ("opt_align_minus_x", "-X", "-X"),
    ("opt_align_minus_y", "-Y", "-Y"),
    ("opt_align_minus_z", "-Z", "-Z"),
    (
        "err_align_no_mesh",
        "Select an imported mesh",
        "Select an imported mesh",
    ),
    (
        "err_align_made",
        "This mesh is made in the part: align the imported mesh it comes from",
        "This mesh is made in the part: align the imported mesh it comes from",
    ),
    (
        "err_align_missing",
        "Select the first datum: a plane or a line",
        "Select the first datum: a plane or a line",
    ),
    (
        "err_align_direction",
        "The first datum needs a direction: a plane or a line",
        "The first datum needs a direction: a plane or a line",
    ),
    (
        "err_align_datum",
        "Select a plane, a planar face, a line or a point",
        "Select a plane, a planar face, a line or a point",
    ),
    (
        "err_align_parallel",
        "The second datum runs the same way as the first",
        "The second datum runs the same way as the first",
    ),
    (
        "err_align_same_way",
        "The two datums cannot point along the same axis",
        "The two datums cannot point along the same axis",
    ),
    ("gt_mesh_deviation", "Mesh Deviation", "Mesh Deviation"),
    (
        "gt_mesh_deviation_title",
        "Mesh Deviation",
        "Mesh Deviation",
    ),
    (
        "prompt_gt_mesh_deviation",
        "Select the mesh to measure",
        "Select the mesh to measure",
    ),
    (
        "prompt_gt_mesh_deviation_body",
        "Select the body, surface or mesh to measure from",
        "Select the body, surface or mesh to measure from",
    ),
    ("f_dev_mesh", "Mesh", "Mesh"),
    ("f_dev_body", "Measured from", "Measured from"),
    ("f_dev_tolerance", "Tolerance", "Tolerance"),
    (
        "f_dev_most",
        "Leave out points farther than (0: none)",
        "Leave out points farther than (0: none)",
    ),
    (
        "f_dev_show_body",
        "Show the model too",
        "Show the model too",
    ),
    ("f_dev_mean", "Mean deviation", "Mean deviation"),
    ("f_dev_largest", "Largest deviation", "Largest deviation"),
    ("f_dev_at", "Largest at", "Largest at"),
    (
        "f_dev_within",
        "Within the tolerance",
        "Within the tolerance",
    ),
    ("f_dev_left_out", "Left out", "Left out"),
    (
        "err_dev_no_mesh",
        "Select a mesh: an imported one or the result of Convert to Mesh",
        "Select a mesh: an imported one or the result of Convert to Mesh",
    ),
    (
        "err_dev_no_body",
        "Select a body, a surface or another mesh",
        "Select a body, a surface or another mesh",
    ),
    (
        "err_dev_itself",
        "A mesh cannot be measured from itself",
        "A mesh cannot be measured from itself",
    ),
];
