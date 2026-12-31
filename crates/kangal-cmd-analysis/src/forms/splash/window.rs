// SPDX-License-Identifier: AGPL-3.0-or-later
//! Splashing study in the window: its commands, words, help and icons. Its
//! outlets, moving walls and gates are those of the Bulk Flow study.

use super::SplashEngine;
use crate::analysis::SPLASHING;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &SPLASHING,
    engine: Engine::Own(&SplashEngine),
    entries: None,
    create: |_| study(&SPLASHING),
    loads: &[|_| load(SPLASHING.loads[0]), |_| load(SPLASHING.loads[1])],
    group: "tb_ana_splashing",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_splashing", CASE),
        ("ana_liquid_inflow", INFLOW),
        ("ana_liquid_fill", FILL),
    ],
};

/// A tank whose liquid runs up one wall.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.12), (0.1, 0.9), (0.9, 0.9), (0.9, 0.12)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.72),
            (0.32, 0.7),
            (0.54, 0.6),
            (0.74, 0.4),
            (0.88, 0.2),
        ],
    ),
    Stroke::Dot(Accent, (0.66, 0.22), 0.05),
    Stroke::Dot(Accent, (0.52, 0.34), 0.04),
];

/// A jet out of an area.
const INFLOW: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.14), (0.86, 0.14)]),
    Stroke::Line(Accent, &[(0.36, 0.2), (0.38, 0.5), (0.34, 0.8)]),
    Stroke::Line(Accent, &[(0.64, 0.2), (0.62, 0.5), (0.66, 0.8)]),
    Stroke::Arrow(Accent, (0.5, 0.22), (0.5, 0.92)),
];

/// A vessel with a level surface.
const FILL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.1), (0.14, 0.9), (0.86, 0.9), (0.86, 0.1)]),
    Stroke::Line(Accent, &[(0.14, 0.46), (0.86, 0.46)]),
    Stroke::Line(Accent, &[(0.34, 0.6), (0.66, 0.6)]),
    Stroke::Line(Accent, &[(0.42, 0.72), (0.58, 0.72)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_splashing", "Splashing", ""),
    (
        "prompt_ana_case_splashing",
        "Describe the liquid and say how long it is followed, then OK",
        "",
    ),
    (
        "map_ask_splashing",
        "Where does a liquid with a free surface go, and how hard does it hit the parts?",
        "",
    ),
    ("tb_ana_splashing", "SPLASHING", ""),
    ("ana_liquid_inflow", "Liquid Inflow", ""),
    ("ana_liquid_fill", "Liquid Fill", ""),
    (
        "ana_missing_liquid",
        "a liquid (Liquid Inflow or Liquid Fill)",
        "",
    ),
    ("err_ana_no_splash_case", "Add a Splashing study first", ""),
    ("f_ana_liquid_density", "Density of the liquid", ""),
    (
        "f_ana_liquid_viscosity",
        "Viscosity, mPa\u{b7}s (water: 1)",
        "",
    ),
    ("f_ana_liquid_sticks", "It sticks to the walls", ""),
    ("f_ana_parcel_size", "Size of a parcel", ""),
    (
        "f_ana_liquid_fastest",
        "Fastest flow expected (0: proposed)",
        "",
    ),
    ("f_ana_liquid_calming", "Damping of its sound", ""),
    ("f_ana_parcel_most", "Parcels at most", ""),
    ("f_ana_liquid_inflow_speed", "Speed it comes with", ""),
    ("ana_liquid_speed", "Speed of the liquid", ""),
    ("ana_liquid_pressure", "Pressure in the liquid", ""),
    ("ana_splash_push", "Push on the walls, mean", ""),
    (
        "ana_splash_hardest",
        "Push on the walls, hardest moment",
        "",
    ),
    ("ana_liquid_highest", "Highest place it gets to", ""),
    ("ana_liquid_fastest", "Fastest flow", ""),
    ("ana_largest_push", "Largest force on a part", ""),
    ("ana_liquid_inside", "Mass of liquid left at the end", ""),
    ("ana_liquid_flow", "Mass flow out, kg/s", ""),
    ("ana_liquid_squeezed", "Squeezed by at most, %", ""),
    ("f_ana_liquid_height_chart", "How high it stands", ""),
    ("ana_axis_height", "Height over the lowest part", ""),
    (
        "f_ana_liquid_mass_chart",
        "Mass of liquid over the time",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/splash.rs",
    "crates/kangal-cmd-analysis/src/forms/splash/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/particles/mod.rs",
    "crates/kangal-particles/src/liquid/mod.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_splashing",
        summary: en("Adds a case that follows a liquid with a free surface: how it is poured, sloshes, splashes, and is thrown by parts that move."),
        when: en("For tanks that are moved or filled, liquid that bursts out of a vessel, and oil that a gear throws about: where it goes, how hard it hits and what torque it takes. For a flow that fills a pipe a flow case is better."),
        steps: &[
            en("Click Splashing, type the density and viscosity of the liquid, the size of a parcel and how long it is followed, and click OK."),
            en("Bring the liquid in with Liquid Fill (it stands in a vessel at the start) or Liquid Inflow (it keeps coming)."),
            en("Click Moving Wall for a tank that is shaken or a gear that turns, Gate for a wall that is pulled away, and Outlet for a drain."),
            en("Click Compute. Its list says about how many parcels there will be, how much memory it needs and how long it takes. Stop works at any time."),
            en("In Results play the pictures, choose what the colours show, and read the curves."),
        ],
        inputs: &[
            en("Size of a parcel: the liquid is divided into parcels of this size. A layer or gap needs at least four of them across. Half the size takes about sixteen times as long."),
            en("It sticks to the walls: for thick liquids in thin layers. Leave it off when the layer that is held back by the wall is thinner than a parcel, as for water in a tank: it would brake too much."),
            en("Fastest flow expected: the liquid is made as stiff as this needs, ten times as fast in its sound. 0 takes it from the height it can fall and how fast the parts move. The result warns when it was too low."),
            en("Damping of its sound: 0.01 to 0.1. It calms the pressure; more makes the liquid a little thicker."),
            en("Results measured from, pictures, pieces of the walls: as in a Bulk Flow study."),
        ],
        creates: en("Splashing.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("It needs no mesh; the parts are rigid walls. Weight acts along -Z unless the case has an Acceleration. Surface tension and the air are left out, so films, single drops and foam are not to be trusted. The peak of a hit lasts shorter than the time between two points of the curves: the force of a hit is a mean over that time. A Static study can take the push on the walls as its load, the mean or that of the hardest moment."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, SPLASHING); forms::splash -> kangal_particles::liquid::run", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_liquid_inflow",
        summary: en("Lets liquid come in through flat faces at a speed."),
        when: en("To fill a tank, or for a jet that hits a part."),
        steps: &[en("Click Liquid Inflow, pick the flat face it comes out of, type the speed, and click OK. The face can belong to a body that is there only for this, such as the end of a pipe.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: flat, and looking one way. The flow is their area times the speed; they need a few parcels across."),
            en("Speed, Begins at, Ends at."),
        ],
        creates: en("Liquid Inflow.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The liquid keeps its speed for the first few parcels of its way, whatever is before it: leave that much room in front of the face."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_particles::liquid::Inflow", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_liquid_fill",
        summary: en("Fills a vessel with liquid before the start; it stands at rest."),
        when: en("For sloshing in a tank, a dam that breaks, oil in a gearbox."),
        steps: &[en("Click Liquid Fill, pick all inner faces of the vessel, type how high it stands, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: all inner sides of the vessel. It may be open at the top."),
            en("Filled up to: percent of the height of the picked faces, along the way against the weight."),
        ],
        creates: en("Liquid Fill.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Parts that stand in the liquid stay free of it, so a gear in a sump is filled around. A wall that a Gate takes away counts as one of the inner faces when it holds the liquid."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_particles::hollow", FILES, "Study::loads (Load::Form)"),
    },
];
