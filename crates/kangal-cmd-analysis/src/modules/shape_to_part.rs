// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape into Part (docs/design/optimise-shape.md).

use crate::commands::shape_to_part::ShapeToPart;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const ID: &str = "ana_shape_to_part";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(ANA)
            .create(|_| Box::new(ShapeToPart::default())),
    );
    r.item("tb_ana_solution", 70, ID);
    r.strings(TEXT);
    r.help(HELP);
    r.icons(&[(ID, ICON)]);
}

/// A shape that goes into a part.
const ICON: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[
            (0.08, 0.2),
            (0.3, 0.12),
            (0.42, 0.3),
            (0.2, 0.42),
            (0.08, 0.2),
        ],
    ),
    Stroke::Arrow(Plain, (0.36, 0.36), (0.6, 0.6)),
    Stroke::Closed(
        Plain,
        &[(0.48, 0.48), (0.92, 0.48), (0.92, 0.92), (0.48, 0.92)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Shape into Part", ""),
    (
        "prompt_ana_shape_to_part",
        "OK puts the shape that was worked out into the part as a new feature",
        "",
    ),
    (
        "err_ana_shape_none",
        "Compute an Optimise Shape, Even Out Stress or Improve Shape case first",
        "",
    ),
    (
        "err_ana_shape_old",
        "The case has changed since it was computed: compute it again",
        "",
    ),
    (
        "err_ana_shape_part_only",
        "A shape goes into a part only: analyse the part by itself",
        "",
    ),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: ID,
    summary: en("Puts the body an Optimise Shape, Even Out Stress or Improve Shape case worked out into its part."),
    when: en("When the shape looks right: to give it threads and faces, to mesh or export it, or to check it in a static case."),
    steps: &[
        en("Compute the case, then click Shape into Part."),
        en("Choose the case when there are several, and click OK. The part has a new feature."),
    ],
    inputs: &[en("Case: asked for only when several have a shape.")],
    creates: en("Optimised Shape.n or Evened Shape.n in the part, a body of the Generative Texture workbench: one undo step, undone together with one of the analysis."),
    shortcuts: NONE,
    tips: en("Faces that nothing moved stay exact: they are those of the body the case started from, which must stay in the part. Convert to Mesh or Convert to Solid goes on from it. The part has changed then, so the case counts as out of date; the feature stays as it was made and says which case it came from."),
    dev: dev("commands::shape_to_part::ShapeToPart -> Workspace::add_given_features", &["crates/kangal-cmd-analysis/src/commands/shape_to_part.rs", "crates/kangal-core/src/workspace_given_feature.rs"], "FeatureKind::Implicit(ImplicitBody { generator: Graph, grids, origin })"),
}];
