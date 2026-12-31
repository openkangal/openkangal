// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Mirrored Layup (docs/design/composites.md).

use super::{en, Dev, ToolHelp};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "cmp_layup_mirror",
    summary: en("Lays the plies of a layup again on the other side of a plane, and keeps both alike."),
    when: en("For the left and the right half of a part: change the first one, and the other follows with its solid, its ply book and its patterns."),
    steps: &[
        en("Open the COMPOSITES tab, open the menu of the LAYUP group and click Mirrored Layup. The only layup of the part, or the selected one, is taken already."),
        en("Mirror plane: click a plane or a flat face."),
        en("Press OK (Enter) or Cancel (Esc). Core Sample, Thickness Map and Ply Book read it like any layup."),
    ],
    inputs: &[
        en("Layup: one with plies of its own in the tree. A mirrored layup or one that makes a core cannot be mirrored."),
        en("Make the solid: off, it is only plies. To keep the two halves apart, insert a body first."),
    ],
    creates: en("A Layup.n feature in the body in work. One undo step."),
    shortcuts: en("Double-click it in the tree to change the layup or the plane."),
    tips: en("The surface need not be there: it is the mirrored one. 0 degrees is mirrored too, so a ply at +45 becomes one at -45. The first ply still lies on the surface. To change plies, contours, materials or the border to trim off, change the first layup."),
    dev: Dev {
        code: "commands::mirrored_layup (MirroredLayup); layup::Mirrored",
        files: &[
            "crates/kangal-cmd-composite/src/commands/mirrored_layup.rs",
            "crates/kangal-cmd-composite/src/commands/with_body.rs",
            "crates/kangal-model/src/layup/mirrored.rs",
            "crates/kangal-layup/src/mirrored.rs",
        ],
        events: "run; pick; set_field f_lmir_layup / f_lmir_plane (Slot), f_layup_solid (Bool); ok / cancel",
        data: "FeatureKind::Layup(Layup { mirrored: Some(Mirrored { layup, plane }), solid })",
        kernel: "kangal_layup::{Rosette, Area, LaidPly}::mirrored, Solid::transformed",
        tests: &[
            "crates/kangal-commands/tests/surface/session_mirrored_layup_tests.rs::the_other_half_follows_the_first",
            "crates/kangal-layup/src/mirrored.rs::angles_change_their_sign",
        ],
        notes: &["docs/design/composites.md"],
    },
}];
