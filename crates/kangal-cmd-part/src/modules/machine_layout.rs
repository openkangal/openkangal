// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `machine_layout`: the Machine Layout of Part Design
//! (docs/design/machines.md), Choke or Transformer (docs/design/chokes.md) and
//! Antenna (docs/design/waves.md, "Ready antennas").

use crate::commands::{AntennaLayoutCommand, CoreLayoutCommand, MachineLayoutCommand};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("machine_layout")
            .on(PD)
            .create(|_| Box::new(MachineLayoutCommand::default()))
            .order(948),
    );
    r.command(
        Cmd::new("core_layout")
            .on(PD)
            .create(|_| Box::new(CoreLayoutCommand::default()))
            .order(949),
    );
    r.command(
        Cmd::new("antenna_layout")
            .on(PD)
            .create(|_| Box::new(AntennaLayoutCommand::default()))
            .order(947),
    );
    r.item("tb_sketch_based", 99, "machine_layout");
    r.item("tb_sketch_based", 100, "core_layout");
    r.item("tb_sketch_based", 101, "antenna_layout");
    r.strings(TEXT);
    r.icons(&[
        ("machine_layout", ICON),
        ("core_layout", CORE),
        ("antenna_layout", RODS),
    ]);
    r.help(crate::help::machine_layout::ENTRIES);
}

/// A stator with a rotor in it, and the lines that lay it out.
const ICON: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.4),
    Stroke::Circle(Plain, (0.5, 0.5), 0.24),
    Stroke::Circle(Accent, (0.5, 0.5), 0.17),
    Stroke::Line(Accent, &[(0.02, 0.5), (0.98, 0.5)]),
    Stroke::Line(Accent, &[(0.5, 0.02), (0.5, 0.98)]),
];

/// A core with three legs and the wire around the middle one.
const CORE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.12),
            (0.92, 0.12),
            (0.92, 0.88),
            (0.08, 0.88),
            (0.08, 0.12),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.2, 0.28),
            (0.4, 0.28),
            (0.4, 0.72),
            (0.2, 0.72),
            (0.2, 0.28),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.6, 0.28),
            (0.8, 0.28),
            (0.8, 0.72),
            (0.6, 0.72),
            (0.6, 0.28),
        ],
    ),
    Stroke::Line(Accent, &[(0.28, 0.42), (0.72, 0.36)]),
    Stroke::Line(Accent, &[(0.28, 0.53), (0.72, 0.47)]),
    Stroke::Line(Accent, &[(0.28, 0.64), (0.72, 0.58)]),
];

/// Rods in a row, one of them fed in its middle.
const RODS: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.1), (0.14, 0.9)]),
    Stroke::Line(Accent, &[(0.36, 0.14), (0.36, 0.44)]),
    Stroke::Line(Accent, &[(0.36, 0.56), (0.36, 0.86)]),
    Stroke::Line(Plain, &[(0.6, 0.18), (0.6, 0.82)]),
    Stroke::Line(Plain, &[(0.84, 0.2), (0.84, 0.8)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("machine_layout", "Machine Layout", ""),
    ("machine_layout_title", "Machine Layout Definition", ""),
    ("prompt_machine_layout", "Type torque, speed and voltage; OK draws the machine", ""),
    ("f_ml_torque", "Torque over time, N m", ""),
    ("f_ml_speed", "Speed, 1/min", ""),
    ("f_ml_voltage", "Steady voltage of the supply, V", ""),
    ("f_ml_outside", "Outside diameter (0: found)", ""),
    ("f_ml_longest", "Longest iron (0: no limit)", ""),
    ("f_ml_magnet", "Magnets", ""),
    ("ml_n35", "NdFeB N35", ""),
    ("ml_n42", "NdFeB N42", ""),
    ("ml_n42sh", "NdFeB N42SH", ""),
    ("ml_n52", "NdFeB N52", ""),
    ("ml_smco", "Sm2Co17", ""),
    ("ml_ferrite", "Hard ferrite Y30BH", ""),
    ("f_ml_gap", "Gap", ""),
    ("f_ml_density", "Current density in the metal, A/mm²", ""),
    ("f_ml_filled", "Part of the conductors that is metal", ""),
    ("f_ml_pairs", "Pairs of poles (0: found)", ""),
    ("f_ml_slots", "Slots (0: found)", ""),
    ("f_ml_table", "Layout", ""),
    ("f_ml_note", "Note", ""),
    ("ml_note", "A first layout by formulas. An Electric Machine study with these numbers, its magnets magnetised away from the axis, computes what it really does.", ""),
    ("f_ml_state", "Note", ""),
    ("core_layout", "Choke or Transformer", ""),
    ("core_layout_title", "Choke or Transformer Definition", ""),
    ("prompt_core_layout", "Type what it has to do; OK draws core and coils", ""),
    ("f_cl_kind", "Kind", ""),
    ("cl_choke", "Choke", ""),
    ("cl_transformer", "Transformer", ""),
    ("f_cl_inductance", "Inductance", ""),
    ("f_cl_current", "Steady current", ""),
    ("f_cl_ripple", "Ripple on it, lowest to highest", ""),
    ("f_cl_voltage", "Voltage in, height of the square", ""),
    ("f_cl_out", "Voltage out, height of the square", ""),
    ("f_cl_load", "Current out, effective", ""),
    ("f_cl_frequency", "Frequency", ""),
    ("f_cl_warmer", "It may get warmer than the air by, K", ""),
    ("f_cl_choice", "Cores that do it, the smallest first", ""),
    ("f_cl_table", "The chosen one", ""),
    ("f_cl_note", "Note", ""),
    ("cl_note", "Worked out by formulas. An Alternating Field study of the drawn bodies computes the field, and what the gap adds to the heat of the wire.", ""),
    ("f_cl_state", "Note", ""),
    ("f_cl_around", "Air around, °C", ""),
    ("f_cl_flux", "Highest flux density of the core", ""),
    ("f_cl_permeability", "Relative permeability of the core", ""),
    ("f_cl_loss", "Its loss at 100 kHz and a peak of 200 mT", ""),
    ("f_cl_of_frequency", "It grows with the frequency to the power of", ""),
    ("f_cl_of_flux", "It grows with the flux density to the power of", ""),
    ("f_cl_filled", "Part of the window that is copper", ""),
    ("f_cl_own", "A core with sizes of my own", ""),
    ("f_cl_leg", "Middle leg, width", ""),
    ("f_cl_deep", "Middle leg, depth", ""),
    ("f_cl_high", "Window, height", ""),
    ("f_cl_wide", "Window, width", ""),
    ("antenna_layout", "Antenna", ""),
    ("antenna_layout_title", "Antenna Definition", ""),
    ("prompt_antenna_layout", "Choose the antenna and type its frequency; OK draws it", ""),
    ("f_al_kind", "Kind", ""),
    ("al_dipole", "Two rods of half a wave (dipole)", ""),
    ("al_patch", "A patch on a board", ""),
    ("al_horn", "A horn on a guide", ""),
    ("al_row", "Rods in a row, one fed (Yagi)", ""),
    ("al_loop", "A small loop", ""),
    ("f_al_frequency", "Frequency", ""),
    ("f_al_board", "Board", ""),
    ("al_fr4", "FR-4", ""),
    ("al_ptfe", "PTFE", ""),
    ("al_other_board", "another", ""),
    ("f_al_permittivity", "Its permittivity", ""),
    ("f_al_thick", "Thickness of the board", ""),
    ("f_al_resistance", "Fed where it has", ""),
    ("f_al_gain", "Gain, dBi", ""),
    ("f_al_guide_wide", "Guide, width (0: found)", ""),
    ("f_al_guide_high", "Guide, height (0: found)", ""),
    ("f_al_length", "Length", ""),
    ("al_row_three", "0.4 waves, 3 rods", ""),
    ("al_row_five", "0.8 waves, 5 rods", ""),
    ("al_row_six", "1.2 waves, 6 rods", ""),
    ("al_row_twelve", "2.2 waves, 12 rods", ""),
    ("f_al_around", "Its length over that of the wave", ""),
    ("f_al_table", "First sizes", ""),
    ("f_al_note", "Note", ""),
    ("al_note_wire", "First sizes. An Antenna study with a Gap Port on a face of the feed, between the two ends of metal, computes what it does.", ""),
    ("al_note_patch", "First sizes: the frequency is 2 to 5 % off, the resistance at the edge 10 to 30 %. An Antenna study with a Gap Port on a side of the feed sets the length right. Another board needs a material.", ""),
    ("al_note_horn", "The inside of the horn, as air: in an Antenna study its sides are a Wave Wall of metal, the end of the guide is a Wave Port, and the opening stays free. The gain is right to about 0.5 dB.", ""),
    ("err_al_none", "There is no such antenna: look at the frequency; the guide must let one wave through; a patch is fed with no more than the resistance at its edge; a small loop is at most 0.3 waves long", ""),
    ("err_cl_none", "No core does what is asked: the note says why", ""),
    ("err_ml_none", "There is no layout for these wishes: the note says why", ""),
];
