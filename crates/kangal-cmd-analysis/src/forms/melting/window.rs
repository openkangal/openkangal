// SPDX-License-Identifier: AGPL-3.0-or-later
//! Melting and Sintering in the window: its command, words, help and icon.

use super::MeltingEngine;
use crate::analysis::MELTING;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MELTING,
    engine: Engine::Own(&MeltingEngine),
    entries: None,
    create: |_| study(&MELTING),
    loads: &[],
    group: "tb_ana_melting",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_melting", CASE)],
};

/// A beam that melts a pool into a plate.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.56), (0.92, 0.56), (0.92, 0.88), (0.08, 0.88)],
    ),
    Stroke::Arrow(Accent, (0.64, 0.1), (0.64, 0.52)),
    Stroke::Line(
        Accent,
        &[
            (0.24, 0.56),
            (0.42, 0.66),
            (0.6, 0.72),
            (0.72, 0.68),
            (0.76, 0.56),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("tb_ana_melting", "MELTING AND SINTERING", ""),
    ("ana_case_melting", "Melting and Sintering", ""),
    (
        "prompt_ana_case_melting",
        "Choose what to work out, type its values, then OK",
        "",
    ),
    (
        "map_ask_melting",
        "What does a beam melt, and how does a part of powder shrink in the oven?",
        "",
    ),
    ("f_ana_melting_what", "Work out", ""),
    ("ana_melting_pool", "What a beam or arc melts", ""),
    ("ana_melting_bed", "A layer that cools in a vacuum", ""),
    ("ana_melting_strip", "Two metals that cool together", ""),
    ("ana_melting_oven", "A part of powder in the oven", ""),
    ("f_ana_melting_power", "Power of the beam or arc", ""),
    (
        "f_ana_melting_stays",
        "So much of it stays in the metal, %",
        "",
    ),
    ("f_ana_melting_speed", "It moves with", ""),
    ("f_ana_melting_spot", "Width of the spot (0: a point)", ""),
    ("f_ana_melting_plate", "Plate before the beam comes", ""),
    ("f_ana_melting_melts_by", "It melts at", ""),
    ("ana_melting_by_material", "What the material says", ""),
    ("ana_melting_by_typed", "Typed", ""),
    ("f_ana_melting_melts", "All molten at", ""),
    ("f_ana_melting_apart", "From track to track", ""),
    ("f_ana_melting_layer", "Height of a layer", ""),
    ("f_ana_melting_thick", "Thickness of the layer", ""),
    ("f_ana_melting_area", "Its area", ""),
    ("f_ana_melting_from", "It is at first", ""),
    ("f_ana_melting_room", "It sees walls of", ""),
    ("f_ana_melting_shines", "Emissivity, 0 to 1", ""),
    ("f_ana_melting_time", "It cools for", ""),
    ("f_ana_melting_below", "Lower metal: thickness", ""),
    ("f_ana_melting_above", "Upper metal: thickness", ""),
    ("f_ana_melting_young", "Upper metal: stiffness E", ""),
    ("f_ana_melting_grows", "Upper metal: expansion, 1e-6/K", ""),
    ("f_ana_melting_cools", "Both cool by", ""),
    ("f_ana_melting_length", "Length of the strip", ""),
    ("f_ana_melting_solid", "Solid before the oven, %", ""),
    ("f_ana_melting_course", "Oven", ""),
    ("ana_melting_held", "One temperature", ""),
    ("ana_melting_table", "Table", ""),
    ("f_ana_melting_warmth", "Held at", ""),
    ("f_ana_melting_hold", "Held for", ""),
    (
        "f_ana_melting_viscosity",
        "Viscosity of the solid, MPa\u{b7}s",
        "",
    ),
    ("f_ana_melting_measured_at", "Measured at", ""),
    (
        "f_ana_melting_energy",
        "Its activation energy, kJ/mol (0: not known)",
        "",
    ),
    ("f_ana_melting_surface", "Surface energy, N/m", ""),
    ("f_ana_melting_grain", "Size of the grains, \u{b5}m", ""),
    (
        "f_ana_melting_coarsens",
        "Their third power grows by, \u{b5}m\u{b3}/s (0: it stays)",
        "",
    ),
    (
        "f_ana_melting_coarsens_energy",
        "Activation energy of that, kJ/mol",
        "",
    ),
    (
        "f_ana_melting_pull",
        "Pulled along one direction (0: free)",
        "",
    ),
    (
        "f_ana_melting_span",
        "Lies free over a span of (0: nowhere)",
        "",
    ),
    ("f_ana_melting_height", "Height of that span", ""),
    ("f_ana_course_sinter", "Oven, h and \u{b0}C", ""),
    ("f_ana_course_sinter_chart", "Temperature of the oven", ""),
    (
        "f_ana_course_sinter_from",
        "Temperature of the oven from",
        "",
    ),
    (
        "f_ana_melting_stays_table",
        "Pool by how much power stays",
        "",
    ),
    ("ana_col_melting_stays", "Stays, %", ""),
    ("ana_col_melting_width", "Width", ""),
    ("ana_col_melting_depth", "Depth", ""),
    ("ana_col_melting_behind", "Tail", ""),
    ("ana_col_melting_filled", "Track rule (1 at most)", ""),
    ("ana_col_melting_apart", "Tracks apart at most", ""),
    ("f_ana_melting_stress_table", "Stress along the strip", ""),
    ("ana_col_melting_stress", "Stress", ""),
    ("f_ana_melting_pool_chart", "Edge of the pool", ""),
    ("ana_axis_melting_along", "Along the track, beam at 0", ""),
    ("ana_axis_melting_across", "To the side, and down", ""),
    ("f_ana_melting_sets_chart", "Cooling where it sets", ""),
    ("ana_axis_melting_depth", "Depth", ""),
    ("ana_axis_melting_cooling", "Cooling, K/s", ""),
    (
        "f_ana_melting_warmth_chart",
        "Temperature over the time",
        "",
    ),
    ("ana_axis_melting_time", "Time", ""),
    ("ana_axis_melting_warmth", "Temperature", ""),
    ("f_ana_melting_solid_chart", "How dense it gets", ""),
    ("ana_axis_melting_share", "Solid, %", ""),
    ("f_ana_melting_sag_chart", "Sag of the span", ""),
    ("ana_axis_melting_sag", "Sag", ""),
    ("ana_melting_width", "Width of the pool", ""),
    ("ana_melting_depth", "Depth of the pool", ""),
    ("ana_melting_behind", "Tail behind the beam", ""),
    (
        "ana_melting_gradient",
        "Slope of the temperature at its tail, K/mm",
        "",
    ),
    ("ana_melting_cooling", "Cooling at its tail, K/s", ""),
    ("ana_melting_filled", "Track rule (1 at most)", ""),
    ("ana_melting_after", "Layer afterwards", ""),
    ("ana_melting_holding", "Power that holds it warm", ""),
    ("ana_melting_rise", "Bow of the strip", ""),
    ("ana_melting_stress", "Largest stress", ""),
    ("ana_melting_solid", "Solid after the oven, %", ""),
    ("ana_melting_shrinks", "Shorter by, %", ""),
    ("ana_melting_oversize", "Size to print, % of the wanted", ""),
    ("ana_melting_sag", "Sag of the span", ""),
    (
        "ana_melting_held_stress",
        "Stress if it is held at its length",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/melting.rs",
    "crates/kangal-cmd-analysis/src/forms/melting/mod.rs",
    "crates/kangal-additive/src/formula/mod.rs",
    "docs/design/melting-and-sintering.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_melting",
    summary: en("Adds a case that works out by formula how wide and deep a beam melts, how a layer cools by radiation, how two metals bow as they cool, or how a part of powder shrinks and sags in the oven."),
    when: en("Before parameters of a metal printer are tried, before two metals are printed on each other, and to know how much larger a part for the oven has to be printed."),
    steps: &[
        en("Analyse a part whose material is the metal. Its shape does not count."),
        en("Click Melting and Sintering, choose what to work out, type its values and click OK."),
        en("Click Compute, then read numbers, table and curves in Results."),
    ],
    inputs: &[
        en("What a beam or arc melts: its power, how much of that stays, speed, width of the spot, the plate before it comes, and the distance and height of the tracks. The width of the spot is four standard deviations, as makers give it."),
        en("So much stays: the least known value. For light on bare metal it may be a third, for an arc far more. Set it by the measured width of one track."),
        en("A layer that cools in a vacuum: thickness, temperature at first, what it sees, its emissivity and the time. The power that holds it warm goes with its area."),
        en("Two metals: the material of the part is the lower one; type stiffness and expansion of the upper one and by how much both cool."),
        en("A part of powder: how much of it is solid before, the oven as one temperature or a table of hours and degrees, and the viscosity of the solid at a temperature with its activation energy, from a rod measured in the oven."),
        en("Size of the grains and how fast they grow: larger grains pull less and slow it down."),
        en("Lies free over a span: a bar on two ends that sinks by its own weight while it is soft."),
    ],
    creates: en("Melting and Sintering.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The track rule adds the square of distance over width and that of layer over depth: up to 1 no powder stays between the tracks. Pores by gas, the kind of grain, how a layer sticks to the plate and the shape of a real bead are not told: no open measurement with all its numbers was found to prove them. The warping of a whole part is in Printing, which can also let its free sides radiate."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, MELTING); forms::melting -> kangal_additive::formula::{Pool, Radiating, Strip, Green}", FILES, "Analysis::studies (analysis::Study), Study::courses"),
}];
