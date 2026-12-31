// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light Path study in the window: its commands, help and icons.

use super::text::TEXT;
use super::PathEngine;
use crate::analysis::{LIGHT_FINISH, LIGHT_GLASS, LIGHT_IN, LIGHT_PATH, LIGHT_STOP};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{IconPoint, Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &LIGHT_PATH,
    engine: Engine::Own(&PathEngine),
    entries: None,
    create: |_| study(&LIGHT_PATH),
    loads: &[
        |_| load(&LIGHT_IN),
        |_| load(&LIGHT_STOP),
        |_| load(&LIGHT_GLASS),
        |_| load(&LIGHT_FINISH),
    ],
    group: "tb_ana_light_path",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_light_path", CASE),
        ("ana_light_in", IN),
        ("ana_light_stop", STOP),
        ("ana_light_glass", GLASS),
        ("ana_light_finish", FINISH),
    ],
};

/// A lens seen from its side.
const LENS: &[IconPoint] = &[
    (0.42, 0.1),
    (0.34, 0.3),
    (0.31, 0.5),
    (0.34, 0.7),
    (0.42, 0.9),
    (0.5, 0.7),
    (0.53, 0.5),
    (0.5, 0.3),
];

/// Light that a lens brings together.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, LENS),
    Stroke::Line(Accent, &[(0.04, 0.25), (0.42, 0.25), (0.94, 0.5)]),
    Stroke::Line(Accent, &[(0.04, 0.75), (0.42, 0.75), (0.94, 0.5)]),
    Stroke::Line(Accent, &[(0.04, 0.5), (0.94, 0.5)]),
];

/// Light on its way into a face.
const IN: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.86, 0.1),
            (0.72, 0.3),
            (0.68, 0.5),
            (0.72, 0.7),
            (0.86, 0.9),
        ],
    ),
    Stroke::Arrow(Accent, (0.08, 0.28), (0.62, 0.28)),
    Stroke::Arrow(Accent, (0.08, 0.5), (0.58, 0.5)),
    Stroke::Arrow(Accent, (0.08, 0.72), (0.62, 0.72)),
];

/// Two edges with an opening between them.
const STOP: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.5, 0.06), (0.5, 0.36)]),
    Stroke::Line(Plain, &[(0.5, 0.64), (0.5, 0.94)]),
    Stroke::Line(Plain, &[(0.4, 0.36), (0.6, 0.36)]),
    Stroke::Line(Plain, &[(0.4, 0.64), (0.6, 0.64)]),
    Stroke::Arrow(Accent, (0.08, 0.5), (0.92, 0.5)),
];

/// A block that bends a ray.
const GLASS: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.32, 0.12), (0.68, 0.12), (0.68, 0.88), (0.32, 0.88)],
    ),
    Stroke::Line(
        Accent,
        &[(0.04, 0.24), (0.32, 0.42), (0.68, 0.54), (0.96, 0.72)],
    ),
];

/// A face with light that comes back from it.
const FINISH: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.82), (0.92, 0.82)]),
    Stroke::Line(Accent, &[(0.14, 0.2), (0.5, 0.78)]),
    Stroke::Arrow(Accent, (0.5, 0.78), (0.86, 0.2)),
    Stroke::Line(Plain, &[(0.5, 0.78), (0.5, 0.46)]),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/light/path.rs",
    "crates/kangal-model/src/analysis/forms/light/loads.rs",
    "crates/kangal-cmd-analysis/src/forms/light/path/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/light/path/found.rs",
    "crates/kangal-cmd-analysis/src/forms/light/path/mounts.rs",
    "crates/kangal-cmd-analysis/src/forms/light/path/over_field.rs",
    "crates/kangal-optics/src/lens/mod.rs",
    "crates/kangal-optics/src/lens/mounts.rs",
    "crates/kangal-optics/src/lens/field.rs",
    "crates/kangal-optics/src/lens/point.rs",
    "crates/kangal-optics/src/lens/laser.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_light_path",
        summary: en("Adds a case that sends light through the lenses and mirrors of the bodies: where it comes together, how sharp it is, and what errors of making cost."),
        when: en("To judge a lens that was drawn or imported, one that got warm or was bent, or one made with Lens Row."),
        steps: &[
            en("Click Light Path, look at the wavelengths, and click OK."),
            en("Click Light In and pick the face the light goes into first; type the angle to the edge of the picture."),
            en("Say with Clear Body what each body is made of, unless its material is one of the glasses of the list."),
            en("Click Compute, then look at the spots, the curves and the rays in Results."),
        ],
        inputs: &[
            en("Temperatures from, Displacements from: a heat case and a static case of the same bodies; the lens is then looked at as they leave it."),
            en("Main wavelength, two more colours: everything is worked out for the main one; spots and contrast count each of them as much as you say. For the eye by day let both others count half."),
            en("Looked at in: the plane where the spots are smallest together, the focus of rays near the axis, or a plane so far behind the last surface."),
            en("Contrast at so many lines: a pattern of black and white lines in the image; the curves go to twice as many."),
            en("Places in the picture, rings of rays: how finely it is looked at."),
            en("The picture is meant to follow: the rule distortion is measured against; other rules than f times tan are for scanners and views to all sides."),
            en("Errors of making: each alone on every surface, to both sides, then all by chance in so many lenses. Each lens is focused anew unless the plane is given. With a spot radius allowed, the limits for each surface are looked for, and proved with as many lenses by chance."),
            en("Laser beam: the radius of its waist (where the light has fallen to 1/e² of the middle), where that waist is, and the quality M² of its data sheet; the lens then says where the next waist is and how small."),
        ],
        creates: en("Light Path.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Rays use the exact faces, not the display triangles. Tubes, holders and hoods of the same bodies cut light off: draw them, and the table of what stops the light names them. Bodies that stand on the axis before the first face are not counted. The lens has to be round about one axis: for prisms, mirrors that lean and gratings there is Bent Light Path. Show the result without a value to see the rays inside the glass."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, LIGHT_PATH); forms::light::path -> kangal_optics::lens", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_light_in",
        summary: en("Says where light goes into a lens, and from which object it comes."),
        when: en("Once in every Light Path and Bent Light Path study."),
        steps: &[en("Pick the first face of the lens, type the angle to the edge of the picture, and click OK.")],
        inputs: &[
            en("Faces: the first face; the axis goes through the middle of its rim, square to it."),
            en("Diameter of the beam: at the entrance pupil; 0 fills the stop."),
            en("F-number: instead of the diameter; for a near object it is that of the light at the picture."),
            en("The object is: far away, so that its light comes in parallel, or so far before the face."),
            en("Angle to the edge of the picture: from the axis, upright; 0 looks at the axis only."),
        ],
        creates: en("Light In.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("What stands before this face does not count."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_light_stop",
        summary: en("Names the rim that limits the beam of a lens."),
        when: en("When it is not the narrowest of the lenses, which counts without this."),
        steps: &[en("Pick a face of a lens, or the ring around a hole, and click OK.")],
        inputs: &[
            en("Faces: a face on the axis limits the beam at its own rim; a flat ring in air at its hole."),
            en("Diameter: another opening than that; 0 leaves it."),
        ],
        creates: en("Aperture Stop.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The place of the stop decides coma, astigmatism and distortion: moving it is the cheapest change of a lens."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_light_glass",
        summary: en("Says what bodies are made of, as light meets it: a glass of the list, or its numbers."),
        when: en("In studies of light, for each body light goes into whose material is not a glass of the list."),
        steps: &[en("Pick a face of each body, choose the glass, and click OK.")],
        inputs: &[
            en("Faces: any face of the bodies meant; none: all bodies."),
            en("Glass: from published formulas, or index and Abbe number as a data sheet gives them."),
            en("Change of the index: with the temperature, in millionths for each kelvin; it counts when the case has temperatures."),
            en("Light kept over 10 mm: in the glass alone, without what its faces reflect."),
            en("Milky: opal glass and plastics that throw light about, by the mean way between two throws and how far they go forward. Only the Lighting study counts it."),
        ],
        creates: en("Clear Body.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The strength, weight and expansion of the body still come from its material."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_light_finish",
        summary: en("Says what faces do with light: mirror, matt, coated, rough or black."),
        when: en("In studies of light, for mirrors, reflectors, coated lenses and painted walls."),
        steps: &[en("Pick the faces, choose what they are, and click OK.")],
        inputs: &[
            en("Light reflected: of a mirror or a matt face; polished aluminium has about 90 %, white paint about 85 %."),
            en("Its colour: a table of what is reflected at each wavelength. The Light Path study takes the mean."),
            en("Light the coating reflects: of a clear face; the rest passes, but for what the coating swallows."),
            en("Thin layers: index, absorption and thickness of an outer and an inner layer, laid on one another so many times; a quarter of the wavelength is the wavelength over four times the index. The outer one faces the air, or the glass with the smaller index."),
            en("Scatter: how far the usual ray leaves its exact direction; 0 is polished. The Light Path study takes every face as polished."),
        ],
        creates: en("Light Finish.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A clear face without a coating reflects what the two indices say, about 4 % for glass in air."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
