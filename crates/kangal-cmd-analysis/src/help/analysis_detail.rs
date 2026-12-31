// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of Small Detail in an analysis (module `analysis`).

use super::{en, Dev, ToolHelp};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "ana_small_detail",
    summary: en("Computes a body without its small holes, rounds, chamfers, letters and slivers, or as a plain box or bar of the same mass. The part keeps its shape."),
    when: en("When small detail far from the stresses you ask for makes the mesh large or refuses it, or when a bought part (a motor, a pump) only matters by its weight."),
    steps: &[
        en("Click Small Detail. The first body, or the one selected, is looked at; with several bodies click another in the list or in the view."),
        en("Type the size up to which detail goes. The list shows what there is; what is marked goes. Click a row, or a face in the view, to mark it or to take the mark off; All go marks everything. Only slivers are marked at first."),
        en("Show what is left computes the body without it and tells the change of its volume. Click OK."),
    ],
    inputs: &[
        en("Computed: Without small detail, As a plain box or As a plain round bar. The plain body lies around the real one along its own main directions."),
        en("Not larger than: the diameter of a hole, the radius of a round, the width of a chamfer, the middle side of anything else. Proposed: a sixteenth of the longest side."),
        en("Holes, Pockets, Bosses, Rounds, Chamfers, Slivers: off leaves a kind out of the list, and it stays."),
        en("Zoom to it: the view goes to the row clicked last."),
    ],
    creates: en("A row Simpler shapes in the tree, one undo step. It holds for every study of the analysis: they share the bodies and their meshes. Each solution notes how the body was computed."),
    shortcuts: en("Double-click Simpler shapes in the tree to change it. With nothing marked and Without small detail the body is computed as drawn."),
    tips: en("Detail on which a restraint, a load, a connection or a local size stands is kept and says so. What cannot be healed over is marked with the reason and stays; OK again takes the rest. A round or a hole raises the stress beside it: do not take away the one you want to judge. When the part changes, the same detail is taken away again by its names, and a solution tells when that was not wholly possible. A plain body keeps the mass, not the stiffness, nor exactly the place of the centre of mass."),
    dev: Dev {
        code: "commands::analysis_detail::DetailAway; analysis_detail (Source::made_simpler); kangal_model::detail",
        files: &[
            "crates/kangal-cmd-analysis/src/commands/analysis_detail.rs",
            "crates/kangal-cmd-base/src/commands/small_detail.rs",
            "crates/kangal-core/src/analysis_detail.rs",
            "crates/kangal-model/src/detail.rs",
            "crates/kangal-model/src/analysis/simpler.rs",
        ],
        events: "run; select_row f_ana_detail_bodies / f_detail_list; click_sub; set_field f_ana_detail_shape / f_detail_below / f_detail_holes ...; press f_detail_all / f_detail_show / f_detail_try; ok",
        data: "Analysis::simpler (analysis::Simpler)",
        kernel: "kangal_kernel::detail (find, stand_in); kangal_kernel::defeature::remove_faces",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_small_detail_tests.rs::a_hole_goes_for_the_analysis_alone",
            "crates/kangal-commands/tests/analysis/session_small_detail_tests.rs::a_plain_box_weighs_what_the_body_does",
            "crates/kangal-commands/tests/analysis/session_small_detail_tests.rs::detail_a_clamp_stands_on_stays",
        ],
        notes: &["docs/design/small-detail.md", "docs/format/kanalysis.md"],
    },
}];
