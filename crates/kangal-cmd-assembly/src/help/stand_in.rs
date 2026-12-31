// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of Stand-In (docs/design/large-products.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "asm_stand_in",
    summary: en("Makes one light part of a product: what can be seen of it from outside, without its insides."),
    when: en("A gearbox that only stands in a larger machine, a unit you give to somebody who may not see how it works, or a study of the air around it."),
    steps: &[
        en("Hide what is not to be in it."),
        en("Choose the kind, and shut small holes if the inside is to be left out behind them."),
        en("OK opens a new part with the mesh. Save it and insert it where the product stood."),
    ],
    inputs: &[
        en("Outer faces: the triangles that can be seen, as they are. A picture, not a body: it has no volume."),
        en("Closed body: filled inside, in steps of the cubes that are smoothed by half a cube. Takes up the space of the product."),
        en("Fineness: the side of the cubes the outside is found with. Finer takes more memory and time; a gap narrower than a cube is no way in."),
        en("Holes narrower than: count as shut, so that what lies behind them is inside."),
    ],
    creates: en("A new part with a mesh. Its properties say what it stands for, when that was saved, and its mass: the mesh is not weighed. The product is not changed."),
    shortcuts: NONE,
    tips: en("It does not follow the product: make it again after a change. Components that are not loaded are not in it and are named in the window."),
    dev: Dev {
        code: "commands::stand_in::MakeStandIn; stand_in::made; kangal_voxel::skin::Skin; Workspace::apply_stand_in",
        files: &[
            "crates/kangal-cmd-assembly/src/commands/stand_in.rs",
            "crates/kangal-model/src/stand_in.rs",
            "crates/kangal-voxel/src/skin.rs",
            "crates/kangal-core/src/workspace_stand_in.rs",
        ],
        events: "run; set_field (f_stand_in_kind Choice; f_stand_in_cell, f_stand_in_shut Lengths); ok",
        data: "FeatureKind::Mesh; Properties::custom of a new part",
        kernel: "",
        tests: &["crates/kangal-commands/tests/assembly/session_loading_tests.rs::a_stand_in_is_a_part_of_its_own"],
        notes: &["docs/design/large-products.md"],
    },
}];
