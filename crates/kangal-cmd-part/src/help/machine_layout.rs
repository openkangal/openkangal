// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `machine_layout`.

use super::{en, Dev, ToolHelp, NONE};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "machine_layout",
        summary: en("Finds a first layout of a motor or generator with magnets on its rotor from torque, speed, voltage and size, and draws rotor, magnets, stator and windings as ordinary bodies with their materials."),
        when: en("To begin the design of an electric machine. It works by the formulas of the textbooks; an Electric Machine study then computes the field."),
        steps: &[
            en("Click Machine Layout and type torque, speed and the steady voltage of the supply. The machine is shown at once, with its poles, slots, winding, current and expected heat."),
            en("Type an outside diameter or a longest iron when there is only so much room."),
            en("Under More choose the magnets, the gap and how hard the copper works, or say poles and slots yourself."),
            en("Press OK (Enter). Four bodies are drawn, each a sketch and a pad: change them like any part."),
            en("Start an analysis of the part, add an Electric Machine study and type the numbers of the list into it."),
        ],
        inputs: &[
            en("Torque over time: what the machine gives without getting too hot. Speed: up to which it has to give it."),
            en("Outside diameter: of the iron of the stator. 0 finds the smallest one whose iron is no longer than 0.7 of it."),
            en("Current density: about 3 to 5 A/mm² in still air, 5 to 10 with a fan, 10 to 20 with a liquid at the windings."),
            en("Part of the conductors that is metal: about 0.4 to 0.5 for round wire laid by a machine."),
            en("Pairs of poles and slots: 0 lets the machine with the least heat win. Of the slots only numbers with a good winding of three phases are tried."),
        ],
        creates: en("Bodies Rotor, Magnets, Stator and Windings (an empty first body of the part becomes the first) with a sketch and a pad each; one undo step."),
        shortcuts: NONE,
        tips: en("The rotor turns inside, magnets on its surface. Expect the field to give the torque within some 15 %; the length of the pads sets it right. The hole in the rotor is for a shaft that carries the torque. How warm it gets is not computed here: hand the heat of the Electric Machine study to a study of heat."),
        dev: Dev {
            code: "commands::machine_layout (MachineLayoutCommand); kangal_machine::layout::{layout, Layout::drawn}",
            files: &[
                "crates/kangal-cmd-part/src/commands/machine_layout.rs",
                "crates/kangal-machine/src/layout/mod.rs",
                "crates/kangal-machine/src/layout/shape.rs",
            ],
            events: "run; set_field f_ml_torque, f_ml_speed, f_ml_voltage, f_ml_density, f_ml_filled (Number), f_ml_outside, f_ml_longest, f_ml_gap (Length), f_ml_pairs, f_ml_slots (Integer), f_ml_magnet (Choice); list_rows f_ml_table; ok / cancel",
            data: "FeatureKind::Sketch and FeatureKind::Pad in four bodies; DocState::materials",
            kernel: "prism of lines and arcs",
            tests: &[
                "crates/kangal-commands/tests/part/session_machine_layout_tests.rs::a_layout_is_drawn_as_four_ordinary_bodies",
                "crates/kangal-machine/src/layout/tests.rs::the_field_of_a_layout_gives_about_the_torque_that_was_asked_for",
            ],
            notes: &["docs/design/machines.md"],
        },
    },
    ToolHelp {
        id: "core_layout",
        summary: en("Finds core, turns, gap, wire and heat of a choke or a transformer with a ferrite core, and draws core and coils as ordinary bodies with their materials."),
        when: en("To begin the design of the magnetic part of a power supply or a filter. It works by formulas; an Alternating Field study then computes the field."),
        steps: &[
            en("Click Choke or Transformer and choose the kind."),
            en("Choke: type inductance, steady current and ripple. Transformer: type the voltages in and out and the current out."),
            en("Type the frequency and how much warmer than the air it may get. The smallest cores that do it are listed with their heat."),
            en("Choose one of the cores; the picture and the numbers follow."),
            en("Under More type what the data sheet of the core says, or the sizes of a core of your own."),
            en("Press OK (Enter). Each body is a sketch and a pad: change them like any part."),
        ],
        inputs: &[
            en("Ripple: from the lowest to the highest current of a triangle that rises as long as it falls."),
            en("Voltages: of squares that change their sign each half period; the current out is the effective one."),
            en("Highest flux density: 0.3 T for power ferrite at 100 °C. Transformers mostly stay far below, where copper and core share the heat best."),
            en("Its loss, with two powers: read from the data sheet at the warmth of the core. Those typed at first are of a MnZn ferrite at room temperature."),
            en("Part of the window that is copper: about 0.5 for one coil, 0.3 to 0.4 with insulation between two, 0.2 for many thin strands with safe distances."),
            en("Sizes of my own: a core with a rectangular middle leg, two outer legs and yokes half as wide."),
        ],
        creates: en("Bodies Core, First Coil and, of a transformer, Second Coil (an empty first body of the part becomes the first) with a sketch and a pad each; one undo step."),
        shortcuts: NONE,
        tips: en("The row of cores has proportions of our own, not those of a standard: take the next bought core with at least the same section and window, and type its sizes. A steady field on top makes ferrite lose more than its three numbers say. Keep the wire two to three gaps away from the gap. The warmth holds for still air and a core that stands free."),
        dev: Dev {
            code: "commands::core_layout (CoreLayoutCommand); kangal_machine::wound_core::{wound_core, Found::drawn}",
            files: &[
                "crates/kangal-cmd-part/src/commands/core_layout.rs",
                "crates/kangal-machine/src/wound_core/mod.rs",
                "crates/kangal-machine/src/wound_core/size.rs",
                "crates/kangal-machine/src/wound_core/wire.rs",
                "crates/kangal-machine/src/wound_core/shape.rs",
            ],
            events: "run; set_field f_cl_kind (Choice), f_cl_inductance, f_cl_current, f_cl_ripple, f_cl_voltage, f_cl_out, f_cl_load, f_cl_frequency, f_cl_warmer, f_cl_around, f_cl_flux, f_cl_permeability, f_cl_loss, f_cl_of_frequency, f_cl_of_flux, f_cl_filled (Number), f_cl_choice (List), f_cl_own (Bool), f_cl_leg, f_cl_deep, f_cl_high, f_cl_wide (Length); list_rows f_cl_choice, f_cl_table; ok / cancel",
            data: "FeatureKind::Sketch and FeatureKind::Pad in two or three bodies; DocState::materials",
            kernel: "prism of lines and arcs",
            tests: &[
                "crates/kangal-commands/tests/part/session_core_layout_tests.rs::a_choke_is_drawn_with_core_and_coil",
                "crates/kangal-machine/src/wound_core/tests.rs::a_choke_has_its_inductance_and_stays_cool",
            ],
            notes: &["docs/design/chokes.md"],
        },
    },
    ToolHelp {
        id: "antenna_layout",
        summary: en("Finds first sizes of a dipole, a patch, a horn, a row of rods or a small loop from the frequency, and draws the antenna as ordinary bodies with their materials."),
        when: en("To begin the design of an antenna. The sizes come from formulas; an Antenna study then computes what it really does."),
        steps: &[
            en("Click Antenna, choose the kind and type the frequency. The antenna is shown at once with its sizes."),
            en("Patch: choose the board and its thickness, and the resistance it is to be fed at. Horn: type the gain. Rods in a row: choose the length."),
            en("Press OK (Enter). Each body is a sketch and a pad: change them like any part."),
            en("Start an analysis of the part, add an Antenna study, and put a Gap Port on a face of the body Feed, or a Wave Port on the end of the guide."),
        ],
        inputs: &[
            en("Frequency: at which it is to work."),
            en("Board: its permittivity sets the length of the patch. Data sheets give 4.2 to 4.8 for FR-4 at high frequencies, less than the material of the library has: type yours under another."),
            en("Fed where it has: the resistance falls from the edge to the middle; the feed goes through the board there."),
            en("Guide: 0 takes a usual one, 0.76 waves wide and 0.34 high. Only one kind of wave goes through it."),
            en("Its length over that of the wave: a small loop sends hardly anything below 0.1, and above 0.3 the current is not the same all around."),
        ],
        creates: en("Bodies Metal, Feed, Board, Patch and Ground as the kind needs them, or Inside of the Horn (an empty first body of the part becomes the first), with sketches, pads and for a horn a multi-sections solid; one undo step."),
        shortcuts: NONE,
        tips: en("Rods are square and as thick as can still be meshed; a thicker rod has to be a little shorter. The row sends towards X, its rods stand along Z; patch and loop lie flat. A helix is not drawn: its wire is a sweep along a helix."),
        dev: Dev {
            code: "commands::antenna_layout (AntennaLayoutCommand); kangal_waves::first::{Kind::first, First::drawn}",
            files: &[
                "crates/kangal-cmd-part/src/commands/antenna_layout.rs",
                "crates/kangal-waves/src/first/mod.rs",
                "crates/kangal-waves/src/first/outline.rs",
            ],
            events: "run; set_field f_al_kind, f_al_board, f_al_length (Choice), f_al_frequency, f_al_permittivity, f_al_resistance, f_al_gain, f_al_around (Number), f_al_thick, f_al_guide_wide, f_al_guide_high (Length); list_rows f_al_table; ok / cancel",
            data: "FeatureKind::Sketch and FeatureKind::Pad in one to fourteen bodies, FeatureKind::MultiSections of a horn; DocState::materials",
            kernel: "prism of lines and arcs; loft of two rectangles",
            tests: &[
                "crates/kangal-commands/tests/part/session_antenna_layout_tests.rs::each_antenna_is_drawn_as_bodies_with_materials",
                "crates/kangal-waves/src/first/tests.rs::a_patch_has_the_sizes_of_the_book",
            ],
            notes: &["docs/design/waves.md"],
        },
    },
];
