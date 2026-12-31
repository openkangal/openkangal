// SPDX-License-Identifier: AGPL-3.0-or-later
//! Floating study in the window: its commands, words, help and icons.

use super::FloatEngine;
use crate::analysis::FLOATING;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FLOATING,
    engine: Engine::Own(&FloatEngine),
    entries: None,
    create: |_| study(&FLOATING),
    loads: &[
        |_| load(FLOATING.loads[0]),
        |_| load(FLOATING.loads[1]),
        |_| load(FLOATING.loads[2]),
    ],
    group: "tb_ana_floating",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_floating", CASE),
        ("ana_float_body", BODY),
        ("ana_float_opening", OPENING),
        ("ana_float_weight", WEIGHT),
    ],
};

const WATER: Stroke = Stroke::Line(
    Accent,
    &[
        (0.06, 0.56),
        (0.2, 0.5),
        (0.34, 0.56),
        (0.5, 0.5),
        (0.66, 0.56),
        (0.8, 0.5),
        (0.94, 0.56),
    ],
);
const HULL: Stroke = Stroke::Closed(Plain, &[(0.14, 0.4), (0.86, 0.4), (0.7, 0.8), (0.3, 0.8)]);

/// A hull in the water, pushed up.
const CASE: &[Stroke] = &[
    WATER,
    HULL,
    Stroke::Arrow(Accent, (0.5, 0.94), (0.5, 0.64)),
    Stroke::Arrow(Plain, (0.5, 0.08), (0.5, 0.36)),
];

/// A box in the hull.
const BODY: &[Stroke] = &[
    HULL,
    Stroke::Closed(
        Accent,
        &[(0.38, 0.48), (0.62, 0.48), (0.62, 0.7), (0.38, 0.7)],
    ),
];

/// A hatch over the water.
const OPENING: &[Stroke] = &[
    HULL,
    WATER,
    Stroke::Line(
        Accent,
        &[(0.36, 0.4), (0.36, 0.26), (0.62, 0.26), (0.62, 0.4)],
    ),
];

/// A weight on the deck.
const WEIGHT: &[Stroke] = &[
    HULL,
    Stroke::Closed(
        Accent,
        &[(0.42, 0.2), (0.58, 0.2), (0.64, 0.4), (0.36, 0.4)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_floating", "Floating", ""),
    (
        "prompt_ana_case_floating",
        "Say how heavy the water is and which way is up, then OK",
        "",
    ),
    (
        "map_ask_floating",
        "How does it lie in the water, and does it turn back when it heels?",
        "",
    ),
    ("tb_ana_floating", "FLOATING", ""),
    ("err_ana_no_floating", "Add a Floating study first", ""),
    ("ana_field_float_depth", "Depth under water", ""),
    ("ana_float_body", "Body Aboard", ""),
    ("ana_float_weight", "Weight Aboard", ""),
    ("ana_float_opening", "Place To Keep Dry", ""),
    ("f_ana_float_is", "It is", ""),
    ("ana_float_cargo", "Cargo: it only weighs", ""),
    ("ana_float_tank", "The room of a tank with liquid", ""),
    ("ana_float_room", "Empty room: it keeps water out", ""),
    ("f_ana_float_filled", "Filled (%)", ""),
    ("f_ana_float_liquid", "Density of the liquid", ""),
    ("f_ana_float_mass", "Mass", ""),
    ("f_ana_float_x", "At X", ""),
    ("f_ana_float_y", "At Y", ""),
    ("f_ana_float_z", "At Z", ""),
    ("f_ana_float_water", "Density of the water", ""),
    ("f_ana_float_up", "Up is", ""),
    ("ana_float_up_z", "Z", ""),
    ("ana_float_up_y", "Y", ""),
    ("ana_float_up_x", "X", ""),
    ("f_ana_float_along", "It lies along", ""),
    ("ana_float_longer", "Its longer side", ""),
    ("ana_float_shorter", "Its shorter side", ""),
    ("f_ana_float_weighs", "Its mass", ""),
    ("ana_float_by_bodies", "By its bodies and materials", ""),
    ("ana_float_by_typed", "Typed, with its middle", ""),
    ("f_ana_float_own_mass", "Mass", ""),
    ("f_ana_float_own_x", "Middle at X", ""),
    ("f_ana_float_own_y", "Middle at Y", ""),
    ("f_ana_float_own_z", "Middle at Z", ""),
    ("f_ana_float_most", "Heel up to", ""),
    ("f_ana_float_step", "In steps of", ""),
    ("f_ana_float_area_to", "Area below the arm up to", ""),
    (
        "f_ana_float_trims",
        "Its ends go up and down as they want",
        "",
    ),
    ("f_ana_float_arms", "Arm That Turns It Back", ""),
    ("f_ana_float_weights", "What Weighs", ""),
    ("f_ana_float_dry", "Places To Keep Dry", ""),
    ("f_ana_float_tanks", "Loose Liquid", ""),
    ("f_ana_float_curve", "Arm that turns it back", ""),
    ("f_ana_float_shear", "Shear in still water", ""),
    ("f_ana_float_moment", "Bending in still water", ""),
    ("ana_col_float_heel", "Heel", ""),
    ("ana_col_float_arm", "Arm", ""),
    ("ana_col_float_trim", "Trim", ""),
    ("ana_col_float_x", "Middle X", ""),
    ("ana_col_float_y", "Middle Y", ""),
    ("ana_col_float_z", "Middle Z", ""),
    ("ana_col_float_over", "Over the water", ""),
    ("ana_col_float_under_at", "Under it from a heel of", ""),
    ("ana_col_float_filled", "Filled (%)", ""),
    (
        "ana_col_float_lost",
        "Takes from the metacentric height",
        "",
    ),
    ("ana_col_float_worst", "Worst when filled (%)", ""),
    ("ana_col_float_then", "Metacentric height then", ""),
    ("ana_axis_float_along", "Along it, from its end", ""),
    ("ana_axis_float_shear", "Shear", ""),
    (
        "ana_axis_float_moment",
        "Moment, above 0: the ends hang",
        "",
    ),
    ("ana_float_draught", "Draught at the deepest place", ""),
    ("ana_float_heel", "Heel", ""),
    ("ana_float_trim", "Trim", ""),
    ("ana_float_holds", "Metacentric height, across", ""),
    ("ana_float_holds_along", "Metacentric height, along", ""),
    ("ana_float_largest", "Largest arm", ""),
    ("ana_float_largest_at", "Heel of the largest arm", ""),
    ("ana_float_gone", "Turns over past a heel of", ""),
    ("ana_float_area", "Area below the arm (m rad)", ""),
    ("ana_float_wet_at", "Water comes in from a heel of", ""),
    ("ana_float_most_shear", "Largest shear", ""),
    ("ana_float_most_moment", "Largest bending moment", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-float/src/craft.rs",
    "crates/kangal-float/src/curve.rs",
    "crates/kangal-model/src/analysis/forms/floating.rs",
    "crates/kangal-cmd-analysis/src/forms/floating/aboard.rs",
    "crates/kangal-cmd-analysis/src/forms/floating/outcome.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_floating",
        summary: en("Adds a case that puts the parts into still water: how deep and how level they lie, the arm that turns them back when they heel, what loose liquid takes from it, and how the hull bends."),
        when: en("For a boat, a pontoon, a buoy, a float or a tank: does it carry its load, does it stand upright, and how far may it lean?"),
        steps: &[
            en("Click Floating, type the density of the water, say which way is up, and click OK."),
            en("Give the parts their materials, or choose Typed and enter the mass and its middle."),
            en("Click Body Aboard for bodies that are cargo, the room of a tank, or empty room in an open hull. Weight Aboard adds a person or an engine that is not drawn."),
            en("Click Place To Keep Dry for a hatch or a rim water must not reach."),
            en("Click Compute. In Results the picture shows the craft as it lies, with the depth of every place."),
        ],
        inputs: &[
            en("Density of the water: about 1025 kg/m³ for the sea, 1000 for fresh water."),
            en("Up is, It lies along: it heels about the line along it, to both sides."),
            en("Its mass: by the bodies and their materials, or one typed mass with the place of its middle. Weights and tanks are added to either."),
            en("Heel up to, In steps of: the angles of the curve."),
            en("Area below the arm up to: rules for craft ask for this number up to an angle of theirs."),
            en("Its ends go up and down as they want: off, it is held level along its length while it heels."),
        ],
        creates: en("Floating.n with a solution of its own; one undo step. The parts do not change."),
        shortcuts: NONE,
        tips: en("All bodies that are not aboard are the hull; a hollow the parts shut in keeps water out by itself. A hull drawn as an open shell needs a body that fills it up to the deck, marked as empty room. The metacentric height alone misleads: always look at the curve. Waves, wind and approval by rules are not part of it."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FLOATING); kangal_float::{Craft::rest, Heeling, bending}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_float_body",
        summary: en("Says that bodies of a Floating study are no part of the hull: cargo, the room of a tank, or empty room."),
        when: en("For all that lies in the hull. Without it a body counts as hull and drives water away."),
        steps: &[en("Click Body Aboard, pick a face of each body, say what it is, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body is enough."),
            en("It is: cargo only weighs, by its material. The room of a tank holds liquid that stays level when the craft leans. Empty room weighs nothing and keeps water out."),
            en("Filled, Density of the liquid: for a tank. The table Loose Liquid also tells at which filling it is worst."),
        ],
        creates: en("Body Aboard.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Draw the inside of a tank as a body of its own. Split along the middle a tank takes a quarter as much."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, FLOAT_BODY)); kangal_float::Tank", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_float_opening",
        summary: en("Marks faces of a Floating study where water would come in."),
        when: en("For the edge of a hatch, a vent, or the rim of an open boat: the study tells how high it stands over the water and at which heel it goes under."),
        steps: &[en("Click Place To Keep Dry, pick the faces, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: their lowest corner counts."),
        ],
        creates: en("Place To Keep Dry.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Past the heel at which it goes under the curve no longer holds: the craft fills."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, FLOAT_OPENING))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_float_weight",
        summary: en("Adds a mass at a place to a Floating study."),
        when: en("For people, engines and gear that are not drawn."),
        steps: &[en("Click Weight Aboard, type the mass and its place, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Mass, At X, At Y, At Z: in the coordinates of the document."),
        ],
        creates: en("Weight Aboard.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Move one weight and compute again to see how far a load may shift."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, FLOAT_WEIGHT))", FILES, "Study::loads (Load::Form)"),
    },
];
