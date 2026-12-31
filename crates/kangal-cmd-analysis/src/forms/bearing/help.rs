// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the bearing cases and their loads.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/bearing/mod.rs",
    "crates/kangal-model/src/analysis/bearing_feeds.rs",
    "crates/kangal-cmd-analysis/src/forms/bearing/mod.rs",
    "crates/kangal-bearing/src/lib.rs",
];

pub(super) const ROLLING: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_rolling",
        summary: en("Adds a case that works out by formulas what every ball, roller or cone roller of a bearing carries at speed, how stiff the bearing is, how long it lives and how much heat it makes."),
        when: en("Before a Rotor Dynamics study or an Unbalance Response study, which can take the stiffness over the speed from it, and before a Steady Heat study, which can take its heat; or on its own, to choose a bearing."),
        steps: &[
            en("Click Rolling Bearing and choose a bearing of the parts library, or type its balls or rollers."),
            en("Type what it carries, its preload and its speed, and click OK, then Compute."),
            en("Look at the curves in Results: stiffness over speed and load, forces, pressures, angles, life and heat."),
            en("In a rotor or unbalance study open a Shaft Bearing and choose this study under Calculated by; in a heat case do the same with a Heat Flow."),
        ],
        inputs: &[
            en("Bearing: one of the parts library fills in balls, circle, number and angle. Makers do not publish these; they are the usual proportions. What is typed counts."),
            en("Groove radius / ball: 0.51 to 0.54; the nearer to 0.5, the stiffer and the hotter."),
            en("Radial clearance: how far the shaft can be moved from side to side; below zero it is pressed in. Bearings with a contact angle have none: they need a load or a preload along the axis."),
            en("Cone rollers: the angles of both races against the axis, and that of the rib they lean on at their thick end against the plane across the axis; diameter and circle in the middle of the roller. They need a load or a preload along the axis."),
            en("Rollers are thinner at their ends by: spares the ends when the ring tilts; makers do not publish it, and 0 is a straight roller."),
            en("Inner ring tilted: how far shaft and housing are out of line at the bearing, in the plane of the load. It loads one end of the rollers and shortens the life."),
            en("Preloaded by: springs keep the force at every speed; a nut keeps the rings in place, so that the force grows with the speed."),
            en("Oil when warm: its kinematic viscosity at the temperature of the bearing."),
            en("Dynamic rating of the maker: makes the life that of the catalogue; 0 estimates it from the balls."),
        ],
        creates: en("Rolling Bearing.n with its numbers, tables and curves; one undo step."),
        shortcuts: NONE,
        tips: en("The table in the direction of the load is x, a quarter turn on is y. Ceramic balls are lighter: they load the outer race less at high speed. For cone rollers what the rib rubs is not in the friction. The analysis needs a part, but the case does not look at it."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ROLLING_BEARING); forms::bearing -> kangal_bearing::Rolling", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_bearing_support",
        summary: en("Puts a calculated bearing into a soft seat: springs around its outer ring, with a film of oil that is squeezed or without."),
        when: en("When a shaft swings too much at a critical speed: rolling bearings hardly damp, a soft seat with a squeezed film does."),
        steps: &[en("Click Bearing Support, type stiffness and film, and click OK, then compute the bearing again.")],
        inputs: &[
            en("Case: which bearing case it goes into; asked for only when there are several."),
            en("Stiffness of the support: of the springs around the ring, such as a cage of thin bars."),
            en("Film: its diameter, length and thickness all round, and the viscosity of its oil as warm as it is."),
            en("Ring goes out by this part of it: how large the swing in the film is, 0 to 0.95. Take it from the Unbalance Response study and compute again until both agree."),
            en("The oil fills: half the way round at usual feed pressures, where the film is stiff too; all the way round under high pressure, where it only damps, twice as much."),
        ],
        creates: en("Bearing Support.n in the loads of the bearing case; one undo step."),
        shortcuts: NONE,
        tips: en("Stiffness and damping are those for a shaft that swings once a turn. The film is open at both ends, of any length; with seals at its ends it damps more. The mass of the ring is left out."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_bearing::Support", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_bearing_life",
        summary: en("Reckons the life of a rolling bearing with its oil, the dirt in it and how sure the life has to be."),
        when: en("When nine bearings of ten are not enough, or when the oil is thin or dirty."),
        steps: &[en("Click Life Factors, choose how clean the oil is and how many bearings have to last, and click OK.")],
        inputs: &[
            en("Case: which rolling bearing case it goes into; asked for only when there are several."),
            en("The oil is: the middle of the usual range for bearings below 100 mm."),
            en("Life reached by: 90 % is the basic life; 99 % is a quarter of it."),
        ],
        creates: en("Life Factors.n in the loads of the bearing case; one undo step."),
        shortcuts: NONE,
        tips: en("The factor for oil and dirt is that of ISO 281. For balls it was compared with a published catalogue; for rollers no open source was found, and the result says so. The basic life does not depend on it."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_bearing::Rolling::modified", FILES, "Study::loads (Load::Form)"),
    },
];

pub(super) const PLAIN: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_plain_bearing",
    summary: en("Adds a case that works out how a shaft floats on the oil film of a plain bearing: the thinnest film, its stiffness and damping, the heat and the oil it takes."),
    when: en("For a shaft in a bush, round or with lobes, and before a Rotor Dynamics study that is to tell from which speed on the film makes the shaft whirl."),
    steps: &[
        en("Click Plain Bearing, type diameter, width, gap, oil and load, say where the oil comes in, and click OK, then Compute."),
        en("Look at the thinnest film, the pressure round the shaft and how much warmer the oil gets; let the oil warm and thin by itself, or type the viscosity of the warmer oil and compute again."),
        en("In a rotor or unbalance study open a Shaft Bearing and choose this study under Calculated by."),
    ],
    inputs: &[
        en("Worked out by: the whole film holds at any width. The closed formulas take no account of the oil the pressure drives round and promise more than the bearing carries, 8 % more at a quarter as wide as thick; above that they are refused."),
        en("Outline: two to four lobes hold a light, fast shaft better in the middle. The preload is the part of the gap of each shell that is gone in its middle; the oil comes in where they meet."),
        en("Oil comes in: where the gap is widest is the best case; say where the hole or groove is when it is known. The line may take only a part of the width."),
        en("Oil that warms: its viscosity at 40 and 100 \u{b0}C from the data sheet, how warm it comes in, and how much of the heat it takes along; the housing takes the rest."),
        en("Gap all round: half the difference between the diameters of bush and shaft."),
        en("Viscosity in the film: the dynamic one of the oil as warm as it is there."),
        en("Load: that of the bearing at rest, such as the weight it carries."),
        en("Computed up to and Speeds computed: the curves and the table for a rotor."),
    ],
    creates: en("Plain Bearing.n with its numbers, table and curves; one undo step."),
    shortcuts: NONE,
    tips: en("Not in it are a tilted shaft, a bush that gives way under the film, rough skins that touch, and pads that tip. x is along the load, y a quarter turn on in the way the shaft turns, so all bearings of a rotor should carry in the same direction."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, PLAIN_BEARING); forms::bearing -> kangal_bearing::{Bush, Plain}", FILES, "Analysis::studies (analysis::Study)"),
}];
