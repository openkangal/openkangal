// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Form Finding (docs/design/form-finding.md).

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-cmd-surface/src/commands/gsd_surface/balance.rs",
    "crates/kangal-cmd-surface/src/modules/form_finding.rs",
    "crates/kangal-model/src/form_finding/mod.rs",
    "crates/kangal-model/src/form_finding/laying.rs",
    "crates/kangal-kernel/src/gsd_surface/netted.rs",
    "crates/kangal-kernel/src/gsd_surface/paced.rs",
    "crates/kangal-form/src/film.rs",
    "crates/kangal-form/src/hang.rs",
];

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "gsd_form_finding",
    summary: en("Finds the surface that forces give between curves: a film under even tension, a membrane pulled differently along and across, a hanging net, or a shell that stands in pure pressure."),
    when: en("For a tent, a sail, an inflated cushion, a lamp shade between two rings, a transition piece, a thin roof or a vault: shapes that carry their load without bending."),
    steps: &[
        en("Choose Surface Design and click Form Finding in SURFACES. The Form Finding Definition dialog opens with its boxes; choose under Shape from what gives the shape."),
        en("Click the curves of one closed Boundary. Or click one curve there, then the Opposite curve box and the other curve. The preview shows the surface; change the values and watch it. Press OK."),
    ],
    inputs: &[
        en("Boundary: curves, edges or sketches that meet end to end into one closed curve; with an Opposite curve it may be open, and both are then open."),
        en("Shape from: Even tension is a soap film, the smallest surface when there is no pressure. Tension along and across takes a Direction and a tension each way. Hanging weight sags by the Rise; Standing shell is the same turned upwards."),
        en("Direction: along which the first tension acts; for a hanging net or a standing shell what is up, the part's Z axis when left empty."),
        en("Pressure on one side (MPa): blows a film or a membrane up; a negative value pushes the other way. Only its ratio to the tension counts."),
        en("Held at the four corners only: the edges between the corners are free. Force in the free edges (N): the cable along them; an edge becomes an arc with the radius force over tension where the surface is flat."),
        en("Net steps (8 to 64): how fine the net under the surface is along its longest side."),
    ],
    creates: en("A Form Finding feature (Form Finding.1, ...) whose result is a sheet, in the geometrical set in work, else the last set, else a new one. One undo step."),
    shortcuts: en("Double-click Form Finding.1 to redefine it. Tension, CrossTension, Pressure, Cable, Rise and Cells are parameters."),
    tips: en("A film between two equal rings holds up to a distance of 1.33 times their radius; farther apart it tears and is refused. Under pressure a film over a ring is part of a ball of radius 2 times tension over pressure. Between two open curves the two other edges are always free. The surface ends on its held curves within a thousandth of a millimetre. A boundary without corners is cut into four sides, so the surface has four places on it where its sides run on straight; for a surface that must be smooth to its neighbours there use Fill. Opposite curves with corners need as many each, or one of them none. The free edge of a hanging net keeps its outline seen from above and needs a beam. Thick Surface makes a body of the result."),
    dev: Dev {
        code: "commands::gsd_surface::SurfaceCommand (SurfaceTool::FormFinding); form_finding::form_finding",
        files: FILES,
        events: "run, pick, set_field, ok",
        data: "FeatureKind::FormFinding(FormFinding { kind, boundary, second, corners_only, direction, tension, across, pressure, cable, rise, cells })",
        kernel: "kangal_form::{film, hang}; gsd_surface::{matched, paired, sides_of, netted}",
        tests: &[
            "crates/kangal-commands/tests/surface/session_form_finding_tests.rs::a_film_between_the_rims_of_a_tube_is_a_catenoid",
            "crates/kangal-commands/tests/surface/session_form_finding_tests.rs::pressure_makes_a_dome_of_a_film_over_a_ring",
            "crates/kangal-commands/tests/surface/session_form_finding_tests.rs::a_vault_stands_over_a_rectangle_and_becomes_a_sail",
            "crates/kangal-commands/tests/surface/session_form_finding_tests.rs::a_strip_between_two_lines_hangs_as_a_chain",
            "crates/kangal-commands/tests/surface/session_form_finding_tests.rs::what_gives_no_shape_is_refused",
            "crates/kangal-kernel/src/gsd_surface/tests_netted.rs::a_net_between_rings_becomes_one_round_sheet",
            "crates/kangal-kernel/src/gsd_surface/tests_netted.rs::a_square_and_a_ring_share_the_places_of_the_corners",
            "crates/kangal-form/tests/shapes.rs::a_film_between_two_rings_is_a_catenoid",
        ],
        notes: &["docs/design/form-finding.md"],
    },
}];
