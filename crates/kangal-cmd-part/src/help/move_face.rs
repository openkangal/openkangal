// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `move_face`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "move_face",
        summary: en("Moves or turns faces of a solid, or gives bores, pins and rounds another radius, whatever made them. The neighbours are run on or cut back to meet them."),
        when: en("For a solid read from a file, which has no features to change, and for a quick change late in a part of your own. Where the feature with the measure is at hand, change that instead."),
        steps: &[
            en("Click Move Face and select the faces."),
            en("Choose Move, Turn or Resize and type the value, or pull the arrow at the first face."),
            en("The preview shows the changed body. Press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("Faces: of any feature or of a read solid. All faces of a boss or a bore together move it to another place. The other half of a bore comes along by itself."),
            en("Add tangent faces and Add the Faces of the Same Size: the second offers the bores, pins or rounds of the same radius; the row Others of the Same Size says how many. They are never taken without the click."),
            en("Move: by Distance along Direction, or square to the first face when that box is empty. Of a flat face only the part of the way square to it counts. A distance below 0 goes the other way."),
            en("Turn: by Angle about Axis; with that box empty about the line through the middle of the first face along its longest edge."),
            en("Resize: New Radius of the bores, pins or rounds. Recesses, cones and other radii on the same axis stay."),
            en("More: Take Smooth Neighbours Along. Off, a face that runs smoothly on from a moved one is refused. Rounds beside a moved face always keep their radius and are laid anew."),
        ],
        creates: en("A feature named MoveFace.N under the body. All faces keep their names, so later features stay on them. Its value is a parameter: Distance, Angle or Radius. One undo step."),
        shortcuts: en("Double-click it in the tree, or Definition... in its context menu, to change it."),
        tips: en("A flat face may pass a chamfer or a step on its way; that is used up. Moving it back afterwards does not bring it back, since its face is gone: change or delete the feature instead. When something does not fit, the message says how far it goes. Free-form neighbours cannot always be run on. A thread on a resized bore keeps its size: check it."),
        dev: Dev {
            code: "commands::move_face (MoveFaceCommand); move_face::{move_face_noted, motion, alike}; kernel move_faces::{move_faces, alike}",
            files: &[
                "crates/kangal-cmd-part/src/commands/move_face.rs",
                "crates/kangal-model/src/move_face.rs",
                "crates/kangal-model/src/doc/move_face.rs",
                "crates/kangal-kernel/src/move_faces/mod.rs",
                "crates/kangal-kernel/src/move_faces/rebuild.rs",
                "crates/kangal-kernel/src/move_faces/round.rs",
            ],
            events: "run; click_sub (fills the active box); set_field f_move_face_faces, f_move_face_direction, f_move_face_axis (Slot), f_move_face_way (Choice), f_move_face_distance, f_move_face_radius (Length), f_move_face_angle (Angle), f_move_face_with_smooth (Bool); press f_tangent_faces, f_move_face_alike; ok / cancel; activate to redefine",
            data: "FeatureKind::MoveFace(MoveFace { faces, way: MoveWay::{Shift, Turn, Size}, smooth })",
            kernel: "kangal_kernel::move_faces::move_faces: the same build of faces on the new surfaces, tried along the whole way; defeature::replace_faces where the build changes",
            tests: &[
                "crates/kangal-kernel/src/move_faces/tests.rs::a_flat_face_goes_out_and_back",
                "crates/kangal-kernel/src/move_faces/tests.rs::a_chamfer_is_used_up_on_the_way",
                "crates/kangal-commands/tests/part/session_move_face_tests.rs::an_end_moves_and_the_bore_beside_it_takes_another_size",
            ],
            notes: &["docs/design/move-face.md"],
        },
    },
];
