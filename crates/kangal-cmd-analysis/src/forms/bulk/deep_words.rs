// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts, help and icon of what grains do beside pushing and rubbing
//! (docs/design/bulk-grains-in-depth.md).

use crate::help::analysis::dev;
use crate::help::{en, Text, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

/// A plate with warmth that rises into a grain.
pub(super) const WARM_WALL: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.74), (0.9, 0.74), (0.9, 0.92), (0.1, 0.92)]),
    Stroke::Circle(Plain, (0.5, 0.26), 0.16),
    Stroke::Arrow(Accent, (0.3, 0.7), (0.3, 0.44)),
    Stroke::Arrow(Accent, (0.7, 0.7), (0.7, 0.44)),
];

pub(super) const HOLDS: Text = en("They hold together by: a constant pull while they touch is right for small, hard, dry grains. Pressed flat is for large and soft ones, which hold on until they are drawn apart. Bridges of water is for damp ones: every contact takes water from its two grains, which pulls until it is drawn too long and goes back then. Too much water makes mud and is refused.");
pub(super) const COARSER: Text = en("Each stands for so many across: one grain twice as large stands for eight. Density, stiffness, bounce and friction stay, and stickiness and water are taken along. The flow through an opening does not stay the same: the notes say how much wider it has to be. True stiffness: type it when the grains are computed softer, for stickiness and heat need it.");
pub(super) const HEAT: Text = en("Follow the heat: from grain to grain through contacts and the gas beside them, to parts with a Warm Wall, and to the gas around. The heat goes on alone up to the time typed once the grains lie still, which takes seconds for hours of warming. Radiation is left out.");
pub(super) const BREAKS: Text = en("Find which break: a grain breaks when a blow is harder than its strength, which differs from grain to grain, and weaker blows tire it. The values come from drop tests of the stone; those that stand there first are of quartz. Results tell the share that broke and how fine its pieces are; the pieces themselves are not followed.");
pub(super) const HEAP: Text = en("My heap stands at: type the slope of a heap of the real grains, and nine small heaps of balls are computed besides. The results list the pairs of friction and rolling that stand as steep; a second test has to say which of them is right.");

pub(super) const WARM_WALL_HELP: ToolHelp = ToolHelp {
    id: "ana_grain_warm_wall",
    summary: en("Keeps a part at a temperature, so that it warms or cools the grains that touch it."),
    when: en("For dryers, kilns, coolers and warmed screws."),
    steps: &[
        en("In the Bulk Flow study turn on Follow the heat and type what the grains are like."),
        en("Click Warm Wall, pick a face of the part, type its temperature, and click OK."),
    ],
    inputs: &[
        en("Case: which case it goes into; asked for only when there are several."),
        en("Faces: one face of the body is enough; all of the body is as warm."),
        en("Temperature of the part: it stays, however much heat the grains take."),
    ],
    creates: en("Warm Wall.n in the loads of the case; one undo step."),
    shortcuts: NONE,
    tips: en("Parts without a Warm Wall take no heat and give none. The material of the part says how well it leads heat."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); forms::bulk::deep -> kangal_particles::grains::Warm", &["crates/kangal-model/src/analysis/forms/bulk_deep.rs", "crates/kangal-cmd-analysis/src/forms/bulk/deep.rs", "crates/kangal-particles/src/grains/warm.rs"], "Study::loads (Load::Form)"),
};

pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("ana_grain_fibre", "Fibre that bends", ""),
    ("ana_grain_box", "Box with sharp edges", ""),
    ("f_ana_grain_hold", "They hold together by", ""),
    ("ana_grain_pull", "A constant pull", ""),
    ("ana_grain_soft", "Being pressed flat (soft grains)", ""),
    ("ana_grain_damp", "Bridges of water", ""),
    ("f_ana_grain_water", "Water, % of the dry weight", ""),
    ("f_ana_grain_tension", "Surface tension, N/m", ""),
    ("f_ana_grain_wetting", "It wets the grains at, degrees", ""),
    ("f_ana_grain_viscosity", "Viscosity, mPa\u{b7}s", ""),
    (
        "f_ana_grain_true_young",
        "True stiffness (0: as computed)",
        "",
    ),
    ("f_ana_grain_coarser", "Each stands for so many across", ""),
    ("f_ana_bond_young", "Stiffness of the fibre", ""),
    ("f_ana_bond_strength", "The fibre snaps at", ""),
    (
        "f_ana_wear_rounds",
        "The wall goes back in rounds (0: it stays)",
        "",
    ),
    ("f_ana_grain_heat", "Follow the heat", ""),
    (
        "f_ana_grain_conductivity",
        "The grains lead heat, W/(m\u{b7}K)",
        "",
    ),
    (
        "f_ana_grain_holds_heat",
        "They hold heat, J/(kg\u{b7}K)",
        "",
    ),
    ("f_ana_grain_fill_temperature", "Filled in at", ""),
    ("f_ana_grain_inflow_temperature", "Come in at", ""),
    ("f_ana_grain_gas_temperature", "Gas around them", ""),
    (
        "f_ana_grain_gas_exchange",
        "They give to it, W/(m\u{b2}\u{b7}K)",
        "",
    ),
    (
        "f_ana_grain_gas_conductivity",
        "The gas leads heat, W/(m\u{b7}K)",
        "",
    ),
    (
        "f_ana_grain_heat_until",
        "At rest the heat goes on up to (0: no)",
        "",
    ),
    ("f_ana_grain_breaks", "Find which break", ""),
    (
        "f_ana_stone_energy",
        "Half of large ones break at, J/kg",
        "",
    ),
    ("f_ana_stone_size", "Smaller than this they are harder", ""),
    ("f_ana_stone_power", "Harder by the power", ""),
    (
        "f_ana_stone_spread",
        "Strengths differ by (of the logarithm)",
        "",
    ),
    ("f_ana_stone_finest", "Finer than a tenth at most, %", ""),
    ("f_ana_stone_grows", "Finer with harder blows by", ""),
    (
        "f_ana_stone_tires",
        "Tired by weak blows (1.5: soon, 8: late)",
        "",
    ),
    (
        "f_ana_grain_heap",
        "My heap stands at, degrees (0: do not ask)",
        "",
    ),
    ("ana_grain_warm_wall", "Warm Wall", ""),
    (
        "f_ana_grain_wall_temperature",
        "Temperature of the part",
        "",
    ),
    ("ana_grain_warmth", "Temperature of the grains", ""),
    (
        "ana_grain_warmth_end",
        "Temperature of the grains at the end",
        "",
    ),
    ("ana_blow_power", "Power lost in blows and rubbing, W", ""),
    ("ana_work_off", "Work that is not found again, %", ""),
    ("ana_grain_broken", "Grains that broke, % of the mass", ""),
    ("ana_grain_snapped", "Bonds of fibres that snapped", ""),
    ("f_ana_grain_blows", "Blows, by who met whom", ""),
    ("ana_col_blows", "Blows in a second", ""),
    ("ana_col_blow_energy", "Mean energy, J", ""),
    ("ana_col_blow_hardest", "Hardest, J", ""),
    ("ana_col_blow_square", "Lost by pressing, W", ""),
    ("ana_col_blow_along", "Lost by rubbing, W", ""),
    (
        "f_ana_grain_blows_chart",
        "How hard and how often they strike",
        "",
    ),
    ("ana_axis_blow_energy", "Energy of a blow, J", ""),
    ("ana_axis_blows", "Blows in a second", ""),
    ("f_ana_grain_pieces", "Pieces of the broken grains", ""),
    ("ana_col_piece_size", "Size", ""),
    ("ana_col_piece_finer", "Finer than it, %", ""),
    (
        "f_ana_grain_pairs",
        "Friction and rolling as steep as my heap",
        "",
    ),
    ("ana_col_pair_friction", "Friction", ""),
    ("ana_col_pair_rolling", "Resistance to rolling", ""),
    (
        "f_ana_grain_warmth_chart",
        "Temperature of the grains over the time",
        "",
    ),
    ("ana_axis_grain_warmth", "Mean temperature", ""),
    ("f_ana_swings_chart", "Parts that swing", ""),
    ("ana_axis_swung", "Turned by, degrees", ""),
];
