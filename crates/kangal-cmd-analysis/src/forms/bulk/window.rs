// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bulk Flow study in the window: its commands, words, help and icons.

use super::{deep_words, BulkEngine};
use crate::analysis::BULK_FLOW;
use crate::engines::Engine;
use crate::forms::particles::words;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &BULK_FLOW,
    engine: Engine::Own(&BulkEngine),
    entries: None,
    create: |_| study(&BULK_FLOW),
    loads: &[
        |_| load(BULK_FLOW.loads[0]),
        |_| load(BULK_FLOW.loads[1]),
        |_| load(BULK_FLOW.loads[2]),
        |_| load(BULK_FLOW.loads[3]),
        |_| load(BULK_FLOW.loads[4]),
        |_| load(BULK_FLOW.loads[5]),
    ],
    group: "tb_ana_bulk_flow",
    texts: &ALL_TEXT,
    help: HELP,
    icons: &[
        ("ana_case_bulk_flow", CASE),
        ("ana_grain_inflow", INFLOW),
        ("ana_grain_fill", FILL),
        ("ana_particle_outlet", words::OUTLET),
        ("ana_wall_motion", words::MOVING),
        ("ana_gate", words::GATE),
        ("ana_grain_warm_wall", deep_words::WARM_WALL),
    ],
};

/// A hopper with grains and a heap below.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.08), (0.42, 0.44), (0.42, 0.54)]),
    Stroke::Line(Plain, &[(0.88, 0.08), (0.58, 0.44), (0.58, 0.54)]),
    Stroke::Dot(Accent, (0.38, 0.16), 0.06),
    Stroke::Dot(Accent, (0.52, 0.13), 0.06),
    Stroke::Dot(Accent, (0.64, 0.2), 0.06),
    Stroke::Dot(Accent, (0.48, 0.28), 0.06),
    Stroke::Dot(Accent, (0.5, 0.62), 0.05),
    Stroke::Line(Accent, &[(0.14, 0.92), (0.5, 0.72), (0.86, 0.92)]),
    Stroke::Line(Plain, &[(0.06, 0.92), (0.94, 0.92)]),
];

/// Grains that come out of an area.
const INFLOW: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.14), (0.86, 0.14)]),
    Stroke::Dot(Accent, (0.3, 0.32), 0.07),
    Stroke::Dot(Accent, (0.68, 0.36), 0.07),
    Stroke::Dot(Accent, (0.34, 0.6), 0.07),
    Stroke::Arrow(Accent, (0.5, 0.26), (0.5, 0.92)),
];

/// A vessel half full of grains.
const FILL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.1), (0.14, 0.9), (0.86, 0.9), (0.86, 0.1)]),
    Stroke::Dot(Accent, (0.28, 0.78), 0.08),
    Stroke::Dot(Accent, (0.5, 0.78), 0.08),
    Stroke::Dot(Accent, (0.72, 0.78), 0.08),
    Stroke::Dot(Accent, (0.39, 0.6), 0.08),
    Stroke::Dot(Accent, (0.61, 0.6), 0.08),
];

const OWN: &[(&str, &str, &str)] = &[
    ("ana_case_bulk_flow", "Bulk Flow", ""),
    (
        "prompt_ana_case_bulk_flow",
        "Describe a grain and say how long it is followed, then OK",
        "",
    ),
    (
        "map_ask_bulk_flow",
        "How do grains flow, pile up and mix, and what do they do to the parts?",
        "",
    ),
    ("tb_ana_bulk_flow", "BULK FLOW", ""),
    ("ana_grain_inflow", "Grain Inflow", ""),
    ("ana_grain_fill", "Grain Fill", ""),
    (
        "ana_missing_grains",
        "grains (Grain Inflow or Grain Fill)",
        "",
    ),
    ("err_ana_no_bulk_case", "Add a Bulk Flow study first", ""),
    ("f_ana_grain_shape", "Shape of a grain", ""),
    ("ana_grain_ball", "Ball", ""),
    ("ana_grain_rod", "Rod with round ends", ""),
    ("ana_grain_block", "Block with round edges", ""),
    ("ana_grain_stone", "Broken stone", ""),
    ("f_ana_grain_size", "Size across", ""),
    ("f_ana_grain_length", "Length", ""),
    ("f_ana_grain_spread", "Sizes differ to each side by, %", ""),
    ("f_ana_bulk_density", "Density of a grain", ""),
    ("f_ana_grain_young", "Stiffness of a grain", ""),
    ("f_ana_grain_poisson", "Poisson's ratio of a grain", ""),
    ("f_ana_grain_bounce", "Bounce (1: as fast as before)", ""),
    ("f_ana_grain_friction", "Friction between grains", ""),
    ("f_ana_grain_wall_friction", "Friction on the walls", ""),
    ("f_ana_grain_rolling", "Resistance to rolling", ""),
    (
        "f_ana_grain_sticky",
        "Stickiness, J/m\u{b2} (0: dry and loose)",
        "",
    ),
    (
        "f_ana_wear_rate",
        "Wear rate, mm\u{b3}/(N\u{b7}m) (0: no wear)",
        "",
    ),
    ("f_ana_wear_hours", "Depth worn off after, h", ""),
    ("f_ana_grain_most", "Grains at most", ""),
    ("f_ana_grain_rate", "Mass flow, kg/s", ""),
    ("f_ana_grain_speed", "Speed they come with", ""),
    ("f_ana_grain_times", "Size, times that of the case", ""),
    ("f_ana_grain_group", "Group for mixing", ""),
    ("ana_grain_first", "First", ""),
    ("ana_grain_second", "Second", ""),
    ("f_ana_grain_given", "Filled by", ""),
    ("ana_grain_by_height", "Height", ""),
    ("ana_grain_by_mass", "Mass", ""),
    ("f_ana_grain_mass", "Mass of the grains", ""),
    ("ana_grain_speed", "Speed of the grains", ""),
    ("ana_grain_force", "Force on each grain", ""),
    ("ana_grain_group", "Group of the grains", ""),
    ("ana_bulk_push", "Push on the walls, mean", ""),
    ("ana_bulk_hardest", "Push on the walls, hardest moment", ""),
    ("ana_wear_depth", "Depth worn off", ""),
    ("ana_grain_flow", "Mass flow out, kg/s", ""),
    ("ana_grain_inside", "Mass of grains left at the end", ""),
    (
        "ana_grain_mixing",
        "Mixing at the end (0: apart, 1: mixed)",
        "",
    ),
    (
        "ana_grain_overlap",
        "Deepest dent, % of a grain's radius",
        "",
    ),
    ("f_ana_grain_mass_chart", "Mass of grains over the time", ""),
    ("f_ana_mixing_chart", "Mixing over the time", ""),
    ("ana_axis_mixing", "Mixing", ""),
];

const COUNT: usize = OWN.len() + words::TEXT.len() + deep_words::TEXT.len();

/// Its own texts, those it shares, and those of what grains do beside.
static ALL_TEXT: [(&str, &str, &str); COUNT] = {
    let mut out = [("", "", ""); COUNT];
    let mut i = 0;
    while i < out.len() {
        out[i] = if i < OWN.len() {
            OWN[i]
        } else if i < OWN.len() + words::TEXT.len() {
            words::TEXT[i - OWN.len()]
        } else {
            deep_words::TEXT[i - OWN.len() - words::TEXT.len()]
        };
        i += 1;
    }
    out
};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/bulk.rs",
    "crates/kangal-cmd-analysis/src/forms/bulk/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/particles/mod.rs",
    "crates/kangal-model/src/analysis/forms/bulk_deep.rs",
    "crates/kangal-particles/src/grains/mod.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_bulk_flow",
        summary: en("Adds a case that follows grains one by one as they fall, slide, roll, pile up and are carried by the parts."),
        when: en("For hoppers, chutes, conveyors, drums, mixers and screws: how much flows out, whether it stops, how well it mixes, how hard the grains push on the walls and where they wear them."),
        steps: &[
            en("Click Bulk Flow, choose the shape and size of a grain, type its friction and how long it is followed, and click OK."),
            en("Bring grains in with Grain Fill (a vessel that is full at the start) or Grain Inflow (they keep coming)."),
            en("Click Outlet for the faces where they leave, Moving Wall for a belt, drum or mixer, and Gate for a slide that opens."),
            en("Click Compute. Its list says about how many grains there will be, how much memory it needs and how long it takes. Stop works at any time."),
            en("In Results play the pictures, choose what the colours show, and read the curves."),
        ],
        inputs: &[
            en("Shape of a grain: a ball is by far the fastest. Rod, block and stone are balls that hold together, so their edges are round. A fibre is a row of balls that bends and snaps. A box has flat faces and sharp edges: it slides and tips instead of rolling."),
            en("Size across, Sizes differ by: the size is the thickness of a rod and the width of a block or stone."),
            en("Stiffness of a grain: grains may be taken much softer than they are, which makes the steps longer. The result says how deep the largest dent was: up to a few percent of the radius the flow stays the same."),
            en("Bounce, friction, resistance to rolling, stickiness: the angle of a heap depends most on friction and rolling. Measure a heap of the real grains and adjust them until the computed one is as steep."),
            en("Results measured from: forces, pressures, wear and the mass flow are means from then on. Let the flow become steady before."),
            en("Walls told in pieces of: pressure and wear are shown in triangles of this size; 0 proposes one from the size of the parts and the grains."),
            deep_words::HOLDS,
            deep_words::COARSER,
            deep_words::HEAT,
            deep_words::BREAKS,
            deep_words::HEAP,
            en("Wear rate: the volume rubbed off for each newton and metre, measured for the two materials. The depth grows with the pressure and the way rubbed, and is told for the hours typed. With The wall goes back in rounds the grains are followed again after each part of the hours, on a wall that has worn by then."),
            en("Grains at most: it is refused rather than filling the memory."),
        ],
        creates: en("Bulk Flow.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("It needs no mesh; the parts are rigid walls. Weight acts along -Z unless the case has an Acceleration. Start with larger grains than the real ones to see what happens in minutes. A Static study can take the push on the walls as its load, the mean or that of the hardest moment. The air between the grains is left out, so it is not for powder that floats."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BULK_FLOW); forms::bulk -> kangal_particles::grains::run", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_grain_inflow",
        summary: en("Lets grains come in through faces, so many kilograms a second."),
        when: en("For a feed that goes on: onto a belt, into a chute or a hopper."),
        steps: &[en("Click Grain Inflow, pick the faces they come out of, type the mass flow, and click OK. The faces can belong to a body that is there only for this, such as a plate above the hopper.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: grains start on them and go out of the body, square to the faces."),
            en("Mass flow and Speed: when the area is too small for so much at this speed fewer grains come in, and the result says so."),
            en("Begins at, Ends at: the time they come in."),
            en("Size, times that of the case: for coarse and fine grains together, with one inflow each."),
            en("Group for mixing: mixing is judged between the two groups; the pictures can show them in two colours."),
        ],
        creates: en("Grain Inflow.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Where they come in and how large they are looks like chance, but is the same every time."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_particles::grains::Inflow", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_grain_fill",
        summary: en("Fills a vessel with grains before the start."),
        when: en("For a hopper that empties, a drum or mixer that turns, a heap that slides when a gate opens."),
        steps: &[en("Click Grain Fill, pick all inner faces of the vessel, type how high or how much, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: all inner sides of the vessel. It may be open at the top; what lies between them is filled."),
            en("Filled by: a height in percent of the height of the picked faces, or a mass."),
            en("Size, times that of the case, and Group for mixing: as for Grain Inflow. A second fill of the same vessel lies on the first one."),
        ],
        creates: en("Grain Fill.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The grains start loose, a little apart, and settle in the first moments: a filled height ends lower. Type a mass when the amount matters, and measure the results from later on."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_particles::hollow, kangal_particles::grains::filled", FILES, "Study::loads (Load::Form)"),
    },
    words::OUTLET_HELP,
    words::MOVING_HELP,
    words::GATE_HELP,
    deep_words::WARM_WALL_HELP,
];
