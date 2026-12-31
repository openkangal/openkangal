// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the links between studies (docs/design/study-kinds.md).

use super::analysis::{dev, FINER};
use super::{en, ToolHelp, NONE};

const LINK_FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/commands/study_from.rs",
    "crates/kangal-cmd-analysis/src/commands/study_feeds.rs",
    "crates/kangal-model/src/analysis/graph.rs",
];
const BUCKLING_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/buckling.rs",
    "crates/kangal-cmd-analysis/src/engines/loaded.rs",
    "crates/kangal-analysis/src/structure/buckling.rs",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_study_from",
        summary: en("Makes a new case that takes over the result of the current one."),
        when: en("When one analysis goes on from another: a static case into a buckling case that asks how far its loads can grow, into a frequency case of the loaded part, or into a sum of cases."),
        steps: &[
            en("Click the case in the tree whose result is to go on, then Study from This Result."),
            en("Choose what it goes into and click OK. The dialog of the new case opens with the link already made; click OK there too."),
            en("Hold and load the new case as usual, then Compute. Compute runs the first case too when it has changed."),
        ],
        inputs: &[
            en("Case: the one whose result goes on; asked for only when several have one that can."),
            en("New study: the kinds of case that can take it, with what they take."),
        ],
        creates: en("The dialog of the new case makes it. The tree shows the link as a row below the new case, and the first case says where its result goes when the cursor rests on it."),
        shortcuts: NONE,
        tips: en("The link can also be made or changed later: double-click the case and choose the other one in its list. A case whose result goes into another cannot be deleted. Links that would run in a circle are not offered."),
        dev: dev("commands::study_from::StudyFrom -> commands::analysis_studies::StudySetup", LINK_FILES, "Study::inputs (analysis::Input)"),
    },
    ToolHelp {
        id: "ana_case_buckling",
        summary: en("Adds a case that says how many times the loads can grow until the part gives way sideways."),
        when: en("For slender parts and thin walls that are pressed: columns, struts, ribs, covers. They can give way long before the material yields."),
        steps: &[
            en("Hold and load the part in a static case first."),
            en("Click Buckling. The static case is already chosen when there is only one; click OK."),
            en("Click Compute, then choose a factor in Results to see how the part gives way."),
        ],
        inputs: &[
            en("Under the loads of: the static case whose restraints and loads count, with the temperatures that go into it; all of it grows with the factor. A pressure turns with its face when the wall leans, as a gas or a liquid does, and what turns about an axis is pulled further out where it moves out."),
            en("Number of factors: 3 by default; the first is the one that matters, close ones after it are a warning."),
            en("Also with the loads turned round: adds factors below zero, for loads that can pull as well as push."),
            FINER,
        ],
        creates: en("Buckling.n on the mesh of the static case; one undo step. It has no restraints and loads of its own."),
        shortcuts: NONE,
        tips: en("The size of the shape means nothing, only its form. Real parts are never quite straight, so ask for a factor of 3 or more. Results also says at which factor the material yields."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Buckling); engines::loaded::BucklingEngine -> kangal_analysis::structure::compute_buckling_on", BUCKLING_FILES, "Study::kind (StudyKind::Buckling), Study::inputs"),
    },
];
