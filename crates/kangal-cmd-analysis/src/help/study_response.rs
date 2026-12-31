// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the response cases (docs/design/response-cases.md).

use super::analysis::dev;
use super::{en, Text, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/response.rs",
    "crates/kangal-cmd-analysis/src/commands/shaking/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/response/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/response/shaken.rs",
    "crates/kangal-cmd-analysis/src/engines/response/full.rs",
    "crates/kangal-cmd-analysis/src/engines/response/given.rs",
    "crates/kangal-cmd-analysis/src/commands/shaking/more.rs",
    "crates/kangal-cmd-analysis/src/commands/shaking/range_found.rs",
    "crates/kangal-response/src/proposal.rs",
    "crates/kangal-cmd-analysis/src/engines/response/room.rs",
    "crates/kangal-cmd-analysis/src/commands/shaking/swings.rs",
    "crates/kangal-response/src/lib.rs",
];

const BY: Text = en("Shaken by: what holds the part, along X, Y or Z and in g, or its own loads, all together and as times their size. A part that nothing holds can be shaken by its loads.");
const MOVES: Text = en("What moves: all supports together, or one of them while the others stand still. It is offered when the case is edited and has two supports; the one that moves is clamped or held along the axes. The displacements are then those seen from outside.");
const DAMPING: Text = en("Damping: 2 % of the critical one to start with. Parts in one piece lose less, bolted and riveted ones more; a measured value is worth much, since it decides the size at a natural frequency.");
const DAMPING_OWN: Text = en("Damping of the materials: each natural motion loses by the materials it strains, weighted with the strain energy in each body, with the damping given in the material window. The typed value is then that of materials without one. Joints lose more than the materials do.");
const SUMS: Text = en("The motions add up: by nearness is right in all cases; by squares when the frequencies stand well apart; with the products of those within 10 % or all at the same time when a rule asks for it, which gives larger values.");
const MODES: Text =
    en("Natural motions taken: 20 to start with. Results says when they do not reach far enough.");

const WAY: Text = en("Worked out by: its natural motions, each damped by itself, which is fast and right for light damping; or the full equations, with every damper and the loss of every material as they are. Take these for strong dampers, for rubber beside metal, and when the notes say that dampers tie motions to each other. They take longer, and all supports move together.");

const BESIDE: Text = en("The supports shake: as one; each by itself, with a part in common between every two; or as a wave passes them, which comes to one after the other. It counts for long parts and for bridges and pipes on several foundations. In a shock also the worst when nothing is known. Then type the largest way of the ground: the supports strain the part by going different ways. A support that does not hold its faces along the shaking does not feel it.");
const STIFF: Text = en("Stiff motions go with the ground: a motion much faster than the shaking follows it, so all such parts come at one time and add up with their signs. By their frequency suits most spectra; by chance is the older rule and can be too low near stiff supports. A spectrum of the same value everywhere has no ground to go with.");
const TWO: Text = en("Damping changes with the frequency: type it at two frequencies; between them it is lower, outside higher.");

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_harmonic",
        summary: en("Adds a case that finds how much a part swings when something shakes it evenly, at one frequency after the other."),
        when: en("For a bracket beside a motor, a pump or a fan: how bad is it when the speed meets a natural frequency?"),
        steps: &[
            en("Click Harmonic Response, say what shakes the part and between which frequencies, and click OK."),
            en("Hold the part; when its loads shake it, add them."),
            en("Click Compute, then look at the largest values and the curve in Results."),
        ],
        inputs: &[
            en("From, To: the frequencies looked at, 10 to 2000 Hz to start with."),
            en("Range from the natural frequencies found: takes them from a Natural Frequencies study computed on the same mesh, from 0 to the highest one found divided by 1.5, which is as far as these motions stand for the part. It begins above 0 when nothing holds the part."),
            en("Hz and g: how strong the shaking is at each frequency; empty: 1 g everywhere, or the loads once."),
            en("Frequencies looked at: 200 even steps to start with, or so many in each octave for a wide range. Round each natural frequency there are always more."),
            en("Runs through, octaves a minute: how fast a test sweeps. The values stay those of a slow run; the cycles are kept for Random Fatigue."),
            BY,
            MOVES,
            en("Loads that swing: offered when the case is edited and has two loads. Choose a load and type how many times its size it swings and how far it runs ahead, such as 90 degrees for the second push of something that turns."),
            DAMPING,
            TWO,
            DAMPING_OWN,
            WAY,
            MODES,
        ],
        creates: en("Harmonic Response.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Every place shows its own largest value of the whole range, so the picture is of no single moment. At a natural frequency the size is that of the damping: half the damping, twice the swing. Room it needs, in Results, is the box round the part with every place at its farthest: use it for the gap to what stands beside it. It is seen from what holds the part, and steady loads are not in it. Loads and stresses that are there all the time come in as a static case."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Harmonic); engines::response -> kangal_analysis::structure::{modal_basis_on, FullWay}, kangal_response", FILES, "Analysis::studies (analysis::Study), Study::curve"),
    },
    ToolHelp {
        id: "ana_case_random",
        summary: en("Adds a case that finds how a part stands shaking without order: a rough road, a rocket, a running engine."),
        when: en("When a test is given as g\u{b2}/Hz over the frequency."),
        steps: &[
            en("Click Random Vibration and type the table of the test, such as 20 0.01; 80 0.04; 350 0.04; 2000 0.007, or paste two columns of a spreadsheet."),
            en("Check the level under the diagram against the one the test names, and click OK."),
            en("Hold the part, click Compute and look at the largest values in Results."),
        ],
        inputs: &[
            en("Hz and g\u{b2}/Hz: the table, straight between its points in a diagram with logarithmic axes."),
            BY,
            MOVES,
            en("The loads know of each other: 1, they rise and fall together; 0, each goes its own way, as two engines do; between them they have a part in common."),
            BESIDE,
            DAMPING,
            TWO,
            DAMPING_OWN,
            MODES,
        ],
        creates: en("Random Vibration.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The values are root mean squares: compare three times the stress with the strength. The test shakes one axis at a time: make a case for each. Loads and stresses that are there all the time come in as a static case."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Random); engines::response -> kangal_analysis::structure::modal_basis_on, kangal_response", FILES, "Analysis::studies (analysis::Study), Study::curve"),
    },
    ToolHelp {
        id: "ana_case_shock",
        summary: en("Adds a case that finds the largest stresses of a shock or an earthquake given as a spectrum."),
        when: en("When a rule gives the largest acceleration over the natural frequency, not the course over time."),
        steps: &[
            en("Click Shock, choose the axis, type the spectrum and click OK."),
            en("Hold the part, click Compute and look at the largest values in Results."),
        ],
        inputs: &[
            SUMS,
            STIFF,
            en("Hz and g: the largest acceleration of a mass on a spring with that natural frequency."),
            BY,
            BESIDE,
            DAMPING,
            TWO,
            DAMPING_OWN,
            MODES,
        ],
        creates: en("Shock.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Each natural motion gives its largest value and they are put together as if they came by chance, near ones together. With the course over time at hand, Motion over Time says more. Loads and stresses that are there all the time come in as a static case."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Shock); engines::response -> kangal_analysis::structure::modal_basis_on, kangal_response", FILES, "Analysis::studies (analysis::Study), Study::curve"),
    },
    ToolHelp {
        id: "ana_case_motion",
        summary: en("Adds a case that follows a part while a shaking comes and goes over time."),
        when: en("For a shock test with a half-sine pulse, a load that comes at once, or a measured course."),
        steps: &[
            en("Click Motion over Time and say how long it is followed and how the shaking comes and goes: a pulse with its size and length, or a table."),
            en("Click OK, hold the part and add the loads when they shake it."),
            en("Click Compute, then look at the largest values and the curve in Results."),
        ],
        inputs: &[
            en("Runs for: how long the part is followed; some swings longer than the pulse, since it can move most after it."),
            en("Comes and goes as: a pulse, or a table of s and g; without a table it is there at once and stays."),
            BY,
            MOVES,
            DAMPING,
            TWO,
            DAMPING_OWN,
            MODES,
        ],
        creates: en("Motion over Time.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("A load that comes at once moves a part up to twice as far as one that comes slowly. Small motions and materials that do not yield. Loads and stresses that are there all the time come in as a static case."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::MotionOverTime); engines::response -> kangal_analysis::structure::modal_basis_on, kangal_response", FILES, "Analysis::studies (analysis::Study), Study::curve"),
    },
];
