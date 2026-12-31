// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lighting study in the window: its commands, help and icons.

use super::text::TEXT;
use super::LightingEngine;
use crate::analysis::{LIGHTING, LIGHT_EYE, LIGHT_PLANE, LIGHT_SKY, LIGHT_SOURCE};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &LIGHTING,
    engine: Engine::Own(&LightingEngine),
    entries: None,
    create: |_| study(&LIGHTING),
    // Glass and finish are those of the Light Path study.
    loads: &[
        |_| load(&LIGHT_SOURCE),
        |_| load(&LIGHT_SKY),
        |_| load(&LIGHT_PLANE),
        |_| load(&LIGHT_EYE),
    ],
    group: "tb_ana_lighting",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_lighting", CASE),
        ("ana_light_source", SOURCE),
        ("ana_light_sky", SKY),
        ("ana_light_plane", PLANE),
        ("ana_light_eye", EYE),
    ],
};

/// A lamp over a floor it lights.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.3, 0.3), (0.38, 0.12), (0.62, 0.12), (0.7, 0.3)]),
    Stroke::Line(Accent, &[(0.36, 0.36), (0.16, 0.84)]),
    Stroke::Line(Accent, &[(0.5, 0.36), (0.5, 0.84)]),
    Stroke::Line(Accent, &[(0.64, 0.36), (0.84, 0.84)]),
    Stroke::Line(Plain, &[(0.06, 0.88), (0.94, 0.88)]),
];

/// A small lamp that shines to all sides.
const SOURCE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.17),
    Stroke::Line(Accent, &[(0.5, 0.24), (0.5, 0.06)]),
    Stroke::Line(Accent, &[(0.5, 0.76), (0.5, 0.94)]),
    Stroke::Line(Accent, &[(0.24, 0.5), (0.06, 0.5)]),
    Stroke::Line(Accent, &[(0.76, 0.5), (0.94, 0.5)]),
    Stroke::Line(Accent, &[(0.69, 0.31), (0.81, 0.19)]),
    Stroke::Line(Accent, &[(0.31, 0.69), (0.19, 0.81)]),
    Stroke::Line(Accent, &[(0.69, 0.69), (0.81, 0.81)]),
    Stroke::Line(Accent, &[(0.31, 0.31), (0.19, 0.19)]),
];

/// Light from outside through a window.
const SKY: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.52, 0.14), (0.62, 0.14), (0.62, 0.86), (0.52, 0.86)],
    ),
    Stroke::Circle(Accent, (0.18, 0.2), 0.1),
    Stroke::Arrow(Accent, (0.22, 0.4), (0.9, 0.66)),
    Stroke::Arrow(Accent, (0.32, 0.26), (0.9, 0.48)),
];

/// A plane over a floor.
const PLANE: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[(0.28, 0.34), (0.94, 0.34), (0.72, 0.56), (0.06, 0.56)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.28, 0.64), (0.94, 0.64), (0.72, 0.86), (0.06, 0.86)],
    ),
    Stroke::Line(Plain, &[(0.5, 0.45), (0.5, 0.75)]),
];

/// An eye.
const EYE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.06, 0.5),
            (0.26, 0.3),
            (0.5, 0.23),
            (0.74, 0.3),
            (0.94, 0.5),
            (0.74, 0.7),
            (0.5, 0.77),
            (0.26, 0.7),
        ],
    ),
    Stroke::Circle(Accent, (0.5, 0.5), 0.14),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/light/lighting.rs",
    "crates/kangal-model/src/analysis/forms/light/loads.rs",
    "crates/kangal-cmd-analysis/src/forms/light/lighting/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/light/lighting/scene.rs",
    "crates/kangal-optics/src/lamp/run.rs",
];

const ROOMS: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/light/rooms.rs",
    "crates/kangal-cmd-analysis/src/forms/light/lighting/rooms.rs",
    "crates/kangal-cmd-analysis/src/forms/light/lighting/picture.rs",
    "crates/kangal-optics/src/lamp/eye.rs",
    "crates/kangal-optics/src/lamp/sky.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_lighting",
        summary: en("Adds a case that sends many rays from lamps through and past the bodies: how bright it gets on each face, how much comes out, where to and in which colour."),
        when: en("For reflectors, light guides, covers and lit rooms or housings."),
        steps: &[
            en("Click Lighting, look at the number of rays, and click OK."),
            en("Click Light Source and pick the faces that shine."),
            en("Say with Clear Body which bodies light goes into, and with Light Finish what mirrors and matt walls do."),
            en("In a room add Daylight at the windows, a Work Plane over the floor and an Eye where someone sits."),
            en("Click Compute, then look at the light on the faces and the curve of the intensity in Results."),
        ],
        inputs: &[
            en("Rays: four times as many halve the error."),
            en("Go on until: more rays are sent until the light on faces and planes is as sure as you ask, up to the most you allow; 1 is good for sums."),
            en("Size of the places: light is counted at places so far apart; smaller ones show more and are less sure."),
            en("Angles count from: the axis of the curve of the intensity and of the beam angle."),
            en("Faces without a finish reflect: matt; 0 makes them black."),
            en("Row of random numbers: the same row gives the same result; another shows how much is chance."),
        ],
        creates: en("Lighting.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Every result has its likely error beside it. To see how bright it gets in the open, add a Work Plane; to see a screen itself, draw it as a body. The table of each lamp alone tells what dimming one of them does, without a new run. Light that bends around edges and colours that glow are not counted."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, LIGHTING); forms::light::lighting -> kangal_optics::lamp::run", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_light_source",
        summary: en("Makes faces shine, or puts a small lamp before them."),
        when: en("In every Lighting study, once for each lamp."),
        steps: &[en("Pick the faces of the lamp, type its light in lumens, and click OK.")],
        inputs: &[
            en("It comes from: the whole faces, each part alike, or a point before their middle, for a lamp much smaller than all else."),
            en("Directions: as a matt face, the same to all sides, within a cone, or measured: how strong it is at every ten degrees from the axis, in any unit, or by the file its maker gives (LM-63, .ies, or EULUMDAT, .ldt), which sets the light, too."),
            en("Turn of its first half plane: from X towards the right about the direction it shines in; of a lamp along X from Y. If the picture comes out mirrored, turn it by 180 degrees less the angle."),
            en("Colour: a white diode or a glowing body by its colour temperature, one wavelength, or all alike."),
        ],
        creates: en("Light Source.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The lumens are all of its light: strengths by angle only say how it is spread. The curve of a white diode is a usual one, not that of a product."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_light_sky",
        summary: en("Lets the light of the sky and of the sun in at faces, such as the panes of a window."),
        when: en("In a Lighting study of a room or a housing with windows."),
        steps: &[
            en("Pick the outer faces of the panes, or a face that closes the opening."),
            en("Choose the sky and the light it gives on open ground; type the light of the sun when it shines."),
            en("With a sun or a clear sky say when and where it is, and click OK."),
        ],
        inputs: &[
            en("Light of the sky: about 10 000 lx on a grey day, 15 000 of a clear sky without the sun; 100 000 of a high sun square to it."),
            en("Turn of north: seen from above against the clock, from Y, or from Z when Y is up."),
            en("Hour of the clock: with its hours ahead of Greenwich, one more in summer time. The result tells how high the sun stands: compare it."),
        ],
        creates: en("Daylight.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Rays come from far away against the picked faces, so bodies that stand before the window shade it. What the ground outside throws back is not counted. The place of the sun is good to half a degree."),
        dev: dev("forms::light::lighting::rooms -> kangal_optics::lamp::{Sky, sun}", ROOMS, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_light_plane",
        summary: en("Measures the light on a plane in the open over a flat face, which stops none of it."),
        when: en("For the height of tables in a room, or a place where a sensor will stand."),
        steps: &[en("Pick the floor, type the height and the border left out, and click OK.")],
        inputs: &[
            en("Height: 750 mm is usual for tables."),
            en("Border: this much along the walls does not count."),
            en("Cells: 0 takes a size by the length of the plane."),
        ],
        creates: en("Work Plane.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Only light that comes against the face counts, so on a floor that from above. The table gives the mean, the darkest place and the evenness, and the light of each lamp alone."),
        dev: dev("forms::light::lighting::rooms -> kangal_optics::lamp::Sheet", ROOMS, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_light_eye",
        summary: en("Sets an eye in the scene that looks at faces: what it sees as a picture, how much light it gets, and how lamps and windows glare."),
        when: en("To judge a workplace, or to see what a lit thing looks like."),
        steps: &[
            en("Pick the face it looks at, type where it is, and click OK."),
            en("Compute, then save the picture in Results as a file (.svg, for a browser)."),
        ],
        inputs: &[
            en("Eye at: in the coordinates of the part; 1200 mm over the floor is usual for someone who sits."),
            en("Angle of the picture: 60 degrees are about what one looks at; the glare is counted over all that is before the eye."),
        ],
        creates: en("Eye.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Usual limits of the UGR: 16 for drawing, 19 in offices, 22 for fine and 25 for medium work. Matt faces show the light the rays found on them, so a grainy picture needs more rays or larger places. Points without size and the sun itself are not seen. Glass bends all colours alike in the picture."),
        dev: dev("forms::light::lighting::rooms -> kangal_optics::lamp::look", ROOMS, "Study::loads (Load::Form)"),
    },
];
