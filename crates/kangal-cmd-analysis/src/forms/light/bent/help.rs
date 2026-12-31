// SPDX-License-Identifier: AGPL-3.0-or-later
//! Help and icons of the Bent Light Path study.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Icon, Ink::*, Stroke};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/light/bent.rs",
    "crates/kangal-cmd-analysis/src/forms/light/bent/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/light/bent/found.rs",
    "crates/kangal-cmd-analysis/src/forms/light/bent/face.rs",
    "crates/kangal-cmd-analysis/src/forms/light/bent/outcome.rs",
    "crates/kangal-optics/src/path/mod.rs",
    "crates/kangal-optics/src/path/near.rs",
];

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_light_bent",
        summary: en("Adds a case that follows light over mirrors, through prisms and off ruled gratings, wherever the bodies stand."),
        when: en("For spectrometers, periscopes, telescopes with mirrors, scanners and prisms. A lens on one straight axis is better looked at with Light Path, which knows waves, contrast and errors of making."),
        steps: &[
            en("Click Bent Light Path, say how the light leans against the first face, and click OK."),
            en("Click Light In and pick the face the light goes into or falls on first."),
            en("Say with Light Finish which faces are mirrors, with Clear Body what the prisms are made of, and with Ruled Lines where a grating is."),
            en("Click Compute, then look at the faces the light meets, the spots and the rays."),
        ],
        inputs: &[
            en("The light leans: against the line square to the first face through its middle, up in the part and to the right as one looks along the light."),
            en("Looked at in: the plane square to the middle ray where the spot is smallest, or one so far behind the last face."),
            en("Rings, rays: how finely the spots are looked at and how many rays are drawn."),
            en("Ghosts shown at most: light thrown back twice, the strongest first; 0 leaves them out."),
        ],
        creates: en("Bent Light Path.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The middle ray finds the faces, and beyond the critical angle it stays in the glass; all other rays go over the same faces, and the part that would go another way is told. Faces have to be flat, pieces of a ball, or pieces of something turned about an axis. The beam is as wide as Light In says at the first face; it is not aimed at the stop."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, LIGHT_BENT); forms::light::bent -> kangal_optics::path", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_ruled_lines",
        summary: en("Rules fine lines on faces, which send light into orders."),
        when: en("In a Bent Light Path study, for gratings; on a mirror the light goes back, on a clear face through."),
        steps: &[en("Pick the faces, type the lines in a mm and the order, and click OK.")],
        inputs: &[
            en("Order: the one that is followed; above 0 it leans to the right as one looks at the face from outside, with up in the part upwards. 0 is the plain mirror."),
            en("Lines turned: from upright, against the clock as one looks at the face."),
        ],
        creates: en("Ruled Lines.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Only the direction comes from the lines. How much light goes into the order depends on their outline: the Grating Orders study tells it. On a curved face the lines are cuts of planes equally far apart."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_turning_mirror",
        summary: en("Turns a mirror through a range of angles and tells where the beam goes at each."),
        when: en("In a Bent Light Path study, for scanners and mirrors that are aimed."),
        steps: &[en("Pick the face of the mirror, type the angles, and click OK.")],
        inputs: &[
            en("Angles: against the place it is drawn in."),
            en("It turns about: a line along X, Y or Z of the part through the place where the middle ray meets it, or so far behind the face."),
            en("Spot wished to move: so many mm for each radian the beam is turned, as a scanner lens should do; the table says how far the spot is beside that place."),
        ],
        creates: en("Turning Mirror.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The beam turns by twice the angle of the mirror when it turns about a line square to the light."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];

pub(super) const ICONS: &[Icon] = &[
    ("ana_case_light_bent", CASE),
    ("ana_ruled_lines", LINES),
    ("ana_turning_mirror", TURNING),
];

/// Light through a prism.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.5, 0.14), (0.88, 0.8), (0.12, 0.8)]),
    Stroke::Line(Accent, &[(0.03, 0.62), (0.32, 0.46), (0.68, 0.46)]),
    Stroke::Arrow(Accent, (0.68, 0.46), (0.97, 0.62)),
];

/// A face with fine lines.
const LINES: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.2), (0.9, 0.2), (0.9, 0.8), (0.1, 0.8)]),
    Stroke::Line(Accent, &[(0.26, 0.2), (0.26, 0.8)]),
    Stroke::Line(Accent, &[(0.42, 0.2), (0.42, 0.8)]),
    Stroke::Line(Accent, &[(0.58, 0.2), (0.58, 0.8)]),
    Stroke::Line(Accent, &[(0.74, 0.2), (0.74, 0.8)]),
];

/// A mirror in two places and its beams.
const TURNING: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.2, 0.84), (0.6, 0.6)]),
    Stroke::Line(Plain, &[(0.24, 0.62), (0.56, 0.82)]),
    Stroke::Line(Accent, &[(0.05, 0.3), (0.4, 0.72)]),
    Stroke::Arrow(Accent, (0.4, 0.72), (0.56, 0.1)),
    Stroke::Arrow(Accent, (0.4, 0.72), (0.94, 0.4)),
];
