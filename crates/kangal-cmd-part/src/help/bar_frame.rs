// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `bar_frame`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "bar_frame",
        summary: en("Puts a steel profile on every line of a drawn skeleton and cuts the bars where they meet: a machine stand, a rack or a gate from one sketch. Every bar is a body of its own, so that it can be drilled, weighed and listed alone."),
        when: en("Whenever something is welded or bolted together from profiles. Draw the middle lines first; a change of the skeleton moves every bar, cut and plate with it."),
        steps: &[
            en("Click Frame and select the lines: a sketch, a polyline or another curve in space, reference lines or straight edges."),
            en("Choose the kind and size of the profile, or a sketch with its outline, and which point of it lies on the line."),
            en("Say how bars meet: with a mitre, or one after the other. Click a corner in the list to make it in another way or to let another bar go first."),
            en("Add plates where they are needed: caps, feet with holes, gussets."),
            en("Press OK (Enter) or Cancel (Esc). The first bar is in the body of the frame, every other bar and plate gets a body of its own."),
        ],
        inputs: &[
            en("Bars: click one to give it a profile of its own."),
            en("Turned about the line: the height of a section points up (Z), that of an upright bar along X; from there it is turned."),
            en("Gap for the weld: left free between two bars at a corner."),
            en("Cap on the end and Foot: the bar gets shorter by the plate, so the drawn length stays the whole length."),
            en("More > Flat cuts only: bars end flat also on round ones. Otherwise a bar that ends on a tube is cut to its shape."),
            en("More > A bar for every line: lines that follow each other straight are not joined to one bar."),
        ],
        creates: en("A Frame feature, and a body for every other bar and plate that begins with a Piece. A later change keeps these bodies and what was made in them. Size, turn, offsets, gap and the sizes of plates are parameters a formula can drive."),
        shortcuts: en("Double-click the frame or one of its pieces in the tree to change it."),
        tips: en("Saw List lists the bars with length and angles and lays them on stock lengths. Lines that cross get a corner only where they have a common point. Two bars with a mitre need the same depth; others end one after the other. Curved bars are not made."),
        dev: Dev {
            code: "commands::bar_frame (BarFrameCommand); frame (Frame, layout, every, tool); doc::pieces (settle_frame)",
            files: &[
                "crates/kangal-cmd-part/src/commands/bar_frame/mod.rs",
                "crates/kangal-cmd-part/src/commands/bar_frame/rows.rs",
                "crates/kangal-cmd-part/src/commands/bar_frame/edit.rs",
                "crates/kangal-model/src/frame/mod.rs",
                "crates/kangal-model/src/frame/lines.rs",
                "crates/kangal-model/src/frame/corner.rs",
                "crates/kangal-model/src/frame/make.rs",
            ],
            events: "run; click / click_sub / click_element for f_frame_lines (SelFilter::Wireframe, WireframeElement with f_frame_single), f_frame_sketch (Sketch), f_frame_up (Direction); set_field f_frame_from, f_frame_family, f_frame_size, f_frame_at, f_frame_two, f_frame_more, f_frame_corner_kind, f_frame_plate_kind, f_frame_plate_bar, f_frame_plate_end, f_frame_plate_other (Choice), f_frame_offset_x, f_frame_offset_y, f_frame_gap, f_frame_plate_* (Length), f_frame_turn (Angle), f_frame_mirrored, f_frame_own, f_frame_flat, f_frame_parted (Bool), f_frame_bars, f_frame_corners, f_frame_plates (List: a row); press f_frame_corner_next, f_frame_plate_add, f_frame_plate_remove; ok / cancel",
            data: "FeatureKind::Frame(Frame { lines, section: Section { profile, at, offset, turn, mirrored }, others, up, two, more, corners, gap, flat, parted, plates, own, bodies }); FeatureKind::Piece(Piece { of, behind })",
            kernel: "prism; boolean::split by planes; subtract for a cope",
            tests: &[
                "crates/kangal-commands/tests/part/session_bar_frame_tests.rs::a_square_with_mitres_gives_four_bars",
                "crates/kangal-model/src/frame/tests.rs::a_cube_of_twelve_bars",
            ],
            notes: &["docs/design/frame.md", "docs/adr/0013-several-bodies.md"],
        },
    },
];
