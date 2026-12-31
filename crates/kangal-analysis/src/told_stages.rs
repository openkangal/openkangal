// SPDX-License-Identifier: AGPL-3.0-or-later
//! What computing tells the progress of the operation it is a part of
//! (docs/design/long-operations.md, "What is known and what is not").

use kangal_base::progress::{self, Part, PartKind};
use kangal_volmesh::{MeshStage, Told};

/// The text keys of the stages of a mesh, in the order of [`MeshStage`].
pub const MESH_STAGES: [&str; 6] = [
    "mesh_stage_skin",
    "mesh_stage_inside",
    "mesh_stage_sizes",
    "mesh_stage_shapes",
    "mesh_stage_check",
    "mesh_stage_rough",
];

/// The mesher is at a stage.
pub(crate) fn mesh(told: Told) {
    let name = MESH_STAGES[match told.stage {
        MeshStage::Skin => 0,
        MeshStage::Inside => 1,
        MeshStage::Sizes => 2,
        MeshStage::Shapes => 3,
        MeshStage::Check => 4,
        MeshStage::Rough => 5,
    }];
    progress::inside(Part {
        kind: PartKind::Stage {
            name,
            tried: told.tried,
        },
        at: told.at + 1,
        of: told.of,
    });
}

/// Tells the rounds of a flow that ends when no more than `aim` is out of
/// balance.
pub(crate) fn flow_rounds(aim: f64) -> impl FnMut(&kangal_flow::Round) {
    move |r| progress::round(r.round, r.worst(), aim)
}

/// Tells how far a flow over `runs` seconds has come. The rounds of its steps
/// are too many and too short to be told.
pub(crate) fn flow_over_time(runs: f64) -> impl FnMut(&kangal_flow::Round) {
    move |r| progress::percent(r.time / runs)
}
