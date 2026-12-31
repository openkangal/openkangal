// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Fatigue study (docs/design/study-kinds.md, "Fatigue").

use super::analysis::dev;
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/fatigue.rs",
    "crates/kangal-model/src/analysis/kinds/judging.rs",
    "crates/kangal-model/src/analysis/kinds/notch.rs",
    "crates/kangal-model/src/analysis/forms/fatigue_loads.rs",
    "crates/kangal-cmd-analysis/src/commands/notch_rows.rs",
    "crates/kangal-cmd-analysis/src/commands/judging_rows.rs",
    "crates/kangal-cmd-analysis/src/engines/fatigue.rs",
    "crates/kangal-cmd-analysis/src/engines/fatigue_loading.rs",
    "crates/kangal-cmd-analysis/src/engines/fatigue_notch.rs",
    "crates/kangal-cmd-analysis/src/engines/fatigue_places.rs",
    "crates/kangal-cmd-analysis/src/engines/fatigue_rules.rs",
    "crates/kangal-cmd-analysis/src/engines/fatigue_run.rs",
    "crates/kangal-cmd-analysis/src/fatigue_tables.rs",
    "crates/kangal-cmd-analysis/src/engines/fatigue_words.rs",
    "crates/kangal-analysis/src/fatigue.rs",
    "crates/kangal-fatigue/src/lib.rs",
    "crates/kangal-fatigue/src/events.rs",
    "crates/kangal-fatigue/src/notch/mod.rs",
];

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_fatigue",
    summary: en("Adds a case that tells how often the loads of another case can come and go before the part cracks."),
    when: en("When a load repeats: far below its strength a part still cracks after enough repeats."),
    steps: &[
        en("Click Fatigue and choose the static or combined case with the full load."),
        en("Say how the loads go and how many repeats are wanted, and click OK."),
        en("Click Compute, then look at the safety factor, the life and the damage in Results."),
    ],
    inputs: &[
        en("Stresses from: the case with the full load, and how many times it counts."),
        en("The loads go: from nothing to full and back, to the opposite and back, between full and a part of it, as a load spectrum, as a history, to a second case and back, or as load events, each made of up to four cases and coming so many times."),
        en("Load spectrum: a table of pairs, how large the cycles are against the case and how many of them come in one repeat, as 1 10; 0.5 1000. Lowest over highest load says how far each goes back."),
        en("Load history: a table of pairs, the moment and how many times the loads act then. Its cycles are counted by rainflow. Turns smaller than a share of its range can be left out; the remarks then say how many values are left and what damage was lost."),
        en("Between events: in the worst order the highest top of one follows the lowest bottom of another as often as both come; or they never meet, or they come in the order they stand."),
        en("Second, third and fourth case: further states of the part for load events, on the same mesh. Thin parts and frames give their stresses too, not plies."),
        en("Second case: the other state of the part, with loads of its own. Always there: stresses that do not come and go, as those of tightened bolts."),
        en("Surface, size and share of parts: a rough surface, a thick section and the scatter lower what a polished test bar stands. The usual settings are those of the bar."),
        en("At sharp notches counts: the peak, or the stress a little below the skin, as a mean over a way or at a depth. The length it goes by comes from the threshold of crack growth and the S-N curve, for a steel else from its tensile strength, or it is typed. The size then says nothing more and has no row."),
        en("Strengths at the temperatures of: a study of heat on the same mesh. Every place then stands what its material does at its own temperature."),
        en("Own factor on the endurance limit: for a treatment of the surface or for corrosion, from tests or a standard; it fades to nothing at 1000 cycles."),
        en("Stress that counts: by the material, or von Mises, the largest principal stress, one direction, or the plane where pull or shear does the most. Brittle materials go by the pull, ductile ones by von Mises or shear."),
        en("Mean stress: by the data of the material, or by a rule that is chosen. Below the last point of the curve: what the curve says, no damage, the last slope, or a flatter one."),
        en("Safety factor on: the loads as a whole, or the amplitude alone while the mean stays."),
        en("Repeats wanted: the part should stand so many; a million by default."),
        en("By local strains: for few repeats and yielding at notches; else the S-N curve of the material is used."),
    ],
    creates: en("Fatigue.n linked to the other case; one undo step. It has no mesh of its own."),
    shortcuts: NONE,
    tips: en("Results also shows the life over the loads and, for a spectrum or a history, the cycles at the worst place and what each does to the damage. Where a second case or a constant stress turns the direction of the largest pull, a picture shows how far. Alloys of aluminium, copper and magnesium have no endurance limit: let the last slope go on. The material needs an S-N curve, or for local strains its strain life; the message names what is missing. A small error of the stress is a large one of the life: when it decides, Results says so. How the mean stress counts follows from the material: between its S-N curves at several stress ratios, by its mean stress sensitivity, or by its tensile strength (Goodman); the remarks of the result say which. Below the skin a notch needs elements finer than half of the length there: where the mesh is too coarse the peak counts, and the remark says how fine it has to be. Do not use it for welds, nitrided skins, corrosion or grey iron. The factor of the surface needs the tensile strength of the material. A preload that comes with every load is a combined case; one that is there alone too goes into Always there."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Fatigue); engines::fatigue -> kangal_analysis::fatigue", FILES, "Analysis::studies (analysis::Study)"),
},
    ToolHelp {
        id: "ana_load_event",
        summary: en("Says something that happens to the part and how often: its states one after the other, made of up to four cases."),
        when: en("When different things load a part, each so many times: a start, a bump, a full turn of the wheel."),
        steps: &[
            en("Set a Fatigue study to loads that come as load events, and choose its second, third and fourth case where they are needed."),
            en("Click Load Event, type how often it comes in one repeat, and its states as a table of two rows or more, and click OK."),
            en("Add an event for everything else that happens, then click Compute."),
        ],
        inputs: &[
            en("Case: which study it goes into; asked for only when there are several."),
            en("Comes in one repeat, times: 1000 starts and 10 000 bumps, for example."),
            en("States: a row for each, with how many times the first, the second, the third and the fourth case act then. 0 0 0 0; 1 0 0 0 is the first case that comes and goes."),
        ],
        creates: en("Load Event.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("What one event leaves behind can meet another one: a pull of 1000 times and a push of 10 000 times are 1000 swings from one to the other, not two kinds of small ones. The remarks name the two events that do the most together. The inner cycles of an event stay its own. An event that ends where it starts is easiest to read; it is closed in any case."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, LOAD_EVENT)); engines::fatigue_loading -> kangal_fatigue::Loading::Events", FILES, "Study::loads (Load::Form, rows)"),
    },
    ToolHelp {
        id: "ana_judged_faces",
        summary: en("Says by which faces the verdict of a Fatigue study goes, or which it leaves out."),
        when: en("When a place that is not real decides, such as a sharp corner beside a clamp, or when only some faces matter."),
        steps: &[
            en("Click Judged Faces and the faces."),
            en("Choose whether the verdict goes by these faces only or by all but these, and click OK."),
            en("Click Compute and read in the remarks what holds at the places left out."),
        ],
        inputs: &[
            en("Case: which study it goes into; asked for only when there are several."),
            en("Faces, or named groups of them."),
            en("Places this near to them too: also takes what lies around the faces and below them."),
        ],
        creates: en("Judged Faces.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The pictures of life, damage and safety show the whole part as before; only the worst place and the safety factor follow the faces. Faces to leave out win over faces to go by. The lowest safety and life of the places left out always stand in the remarks: read them before you trust the verdict."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, JUDGED_FACES)); engines::fatigue_places", FILES, "Study::loads (Load::Form)"),
    },
];
