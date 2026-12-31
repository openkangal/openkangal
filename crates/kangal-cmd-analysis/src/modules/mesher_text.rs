// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts of what the mesher is told beside the sizes: turned boxes and
//! other bodies as regions, a mesh that suits the study, more measures and
//! limits that stay, and a mesh in any case (docs/design/mesh-sizing.md,
//! docs/design/mesh-quality.md, docs/design/mesh-in-any-case.md).

/// `(key, English, Turkish)`; English only for now.
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("f_ana_region_turn_x", "Turned about X", ""),
    ("f_ana_region_turn_y", "Then about Y", ""),
    ("f_ana_region_turn_z", "Then about Z", ""),
    ("ana_region_body", "Another body", ""),
    ("f_ana_region_body", "Body that says where", ""),
    ("f_ana_region_beyond", "Reaches beyond it by", ""),
    (
        "err_ana_region_no_body",
        "Click the body in which the size holds",
        "",
    ),
    (
        "ana_missing_size_body",
        "the body in which {} holds is no longer there: pick another one or delete the size",
        "",
    ),
    ("f_ana_by_study", "For this kind of study", ""),
    (
        "err_ana_no_study_to_suit",
        "There is no study yet whose kind says what the mesh needs",
        "",
    ),
    (
        "ana_suits_bending",
        "bending and stress peaks: parabolic elements, two across the walls",
        "",
    ),
    (
        "ana_suits_blow",
        "a blow: linear elements of even size, for the steps go with the shortest edge",
        "",
    ),
    (
        "ana_suits_waves",
        "the shortest wave is {} long at {} Hz: six parabolic elements along it",
        "",
    ),
    (
        "ana_suits_waves_unknown",
        "parabolic elements; how long the waves are is not known without a material",
        "",
    ),
    (
        "ana_suits_smooth",
        "temperatures and flows change slowly inside: the usual mesh",
        "",
    ),
    ("ana_colour_condition", "Condition number", ""),
    ("ana_colour_edge_volume", "Edges to volume", ""),
    ("ana_colour_corner", "Corner Jacobian", ""),
    ("ana_colour_jump_size", "Size jump to a neighbour", ""),
    ("ana_colour_middle", "Middle node offset", ""),
    (
        "ana_note_only_told",
        "Told only: it counts for the verdict once you give it a limit",
        "",
    ),
    ("ana_mesh_own_limits", "by limits of this document", ""),
    ("f_ana_in_any_case", "A mesh in any case, if need be a rough one", ""),
    ("f_ana_close_gaps", "Fill gaps narrower than", ""),
    ("f_ana_any_case_now", "Make a rough mesh in any case", ""),
    ("ana_mesh_rough", "Not exact, see the notes", ""),
    (
        "ana_find_rough",
        "The mesh follows the part only nearly, for it could not be meshed as it is: edges are partly cut off and the sides of the elements are flat",
        "",
    ),
    (
        "ana_next_rough",
        "Give the faces where the exact mesh fails smaller elements or join them; until then trust displacements more than stresses",
        "",
    ),
];
