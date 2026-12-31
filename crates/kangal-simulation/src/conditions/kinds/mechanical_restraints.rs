// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table of the mechanical restraints.
//! Design note: docs/design/analysis-conditions.md.

use super::{KindSpec, LOAD, TIME, TIME_PLACE};
use crate::conditions::{
    ChoiceSpec, Holds, Quantity, Role, SupportNeed, Symbol, ValueSpec, Zero, FREE, HELD,
};
use crate::selection::{EntityKind::*, SurfaceShape};

const RESTRAINT: KindSpec = KindSpec {
    role: Role::Restraint,
    ..LOAD
};
const ON_CYLINDER: KindSpec = KindSpec {
    supports: &[Face],
    shapes: &[SurfaceShape::Cylinder],
    symbol: Symbol::Hinge,
    ..RESTRAINT
};

const fn motion(key: &'static str, label: &'static str) -> ChoiceSpec {
    ChoiceSpec {
        key,
        label,
        options: &[(FREE, "Free"), (HELD, "Held")],
    }
}

const fn displacement(key: &'static str, label: &'static str) -> ValueSpec {
    ValueSpec::new(
        key,
        label,
        Quantity::Length,
        "Positive along the axis. Not given: free to move along it.",
    )
    .optional()
    .zero(Zero::Fine)
    .over(TIME_PLACE)
}

const fn spring(
    key: &'static str,
    label: &'static str,
    quantity: Quantity,
    help: &'static str,
) -> ValueSpec {
    ValueSpec::new(key, label, quantity, help)
        .optional()
        .zero(Zero::Fine)
        .not_negative()
        .over(TIME)
}

const TOTAL_SPRING: &str = "Total stiffness of the support along the axis, shared over it.";

pub(super) static KINDS: &[KindSpec] = &[
    KindSpec {
        id: "clamp",
        name: "Clamp",
        supports: &[Face, Edge, Vertex],
        holds: Holds::All,
        symbol: Symbol::Clamp,
        help: "Holds the support in every direction, as if welded to a rigid wall.",
        ..RESTRAINT
    },
    KindSpec {
        id: "surface_slider",
        name: "Surface Slider",
        supports: &[Face],
        holds: Holds::Normal,
        symbol: Symbol::Rollers,
        help: "Lets the face slide on itself and holds it square to itself. Also the condition of a symmetry plane.",
        ..RESTRAINT
    },
    KindSpec {
        id: "held_directions",
        name: "Held Directions",
        supports: &[Face, Edge, Vertex],
        choices: &[motion("x", "X"), motion("y", "Y"), motion("z", "Z")],
        axis_system: true,
        holds: Holds::Chosen(["x", "y", "z"]),
        symbol: Symbol::Wedges,
        help: "Holds the support along the chosen axes of an axis system and leaves the others free.",
        ..RESTRAINT
    },
    KindSpec {
        id: "enforced_displacement",
        name: "Enforced Displacement",
        supports: &[Face, Edge, Vertex],
        values: &[displacement("x", "X"), displacement("y", "Y"), displacement("z", "Z")],
        axis_system: true,
        holds: Holds::Given(["x", "y", "z"]),
        symbol: Symbol::FlaggedArrow,
        help: "Moves the support by the given amounts along the axes. An axis without a value stays free.",
        ..RESTRAINT
    },
    KindSpec {
        id: "cylinder_slider",
        name: "Slider",
        holds: Holds::Cylinder { along: false, around: true },
        help: "Lets a cylinder face move only along its axis, as a keyed shaft in a bore.",
        ..ON_CYLINDER
    },
    KindSpec {
        id: "cylinder_pivot",
        name: "Pivot",
        holds: Holds::Cylinder { along: true, around: false },
        help: "Lets a cylinder face only turn around its axis, as a hinge pin with collars.",
        ..ON_CYLINDER
    },
    KindSpec {
        id: "cylinder_sliding_pivot",
        name: "Sliding Pivot",
        holds: Holds::Cylinder { along: false, around: false },
        help: "Lets a cylinder face turn around its axis and move along it, as a plain bearing.",
        ..ON_CYLINDER
    },
    KindSpec {
        id: "ball_joint",
        name: "Ball Joint",
        supports: &[Face, Edge, Vertex],
        holds: Holds::Centre,
        symbol: Symbol::Ball,
        help: "Holds the centre of the support and lets it turn freely around it.",
        ..RESTRAINT
    },
    KindSpec {
        id: "isostatic",
        name: "Isostatic Restraint",
        supports: &[Body],
        support_need: SupportNeed::WholeOrSome,
        holds: Holds::RigidMotions,
        adds: false,
        alone: true,
        symbol: Symbol::ThreePoints,
        help: "Stops the body from drifting without stressing it, for loads that balance each other.",
        ..RESTRAINT
    },
    KindSpec {
        id: "elastic_support",
        name: "Elastic Support",
        supports: &[Face],
        values: &[
            spring(
                "normal",
                "Normal stiffness",
                Quantity::StiffnessPerArea,
                "Pressure per displacement square to the face; it pushes and pulls.",
            ),
            spring(
                "tangential",
                "Tangential stiffness",
                Quantity::StiffnessPerArea,
                "Shear stress per displacement along the face.",
            ),
        ],
        holds: Holds::Springs(&["normal", "tangential"]),
        symbol: Symbol::Spring,
        help: "Rests the face on an elastic bed, such as rubber, soil or a neighbour that is not modelled.",
        ..RESTRAINT
    },
    KindSpec {
        id: "spring_support",
        name: "Spring Support",
        supports: &[Face, Edge, Vertex],
        values: &[
            spring("x", "X", Quantity::Stiffness, TOTAL_SPRING),
            spring("y", "Y", Quantity::Stiffness, TOTAL_SPRING),
            spring("z", "Z", Quantity::Stiffness, TOTAL_SPRING),
        ],
        axis_system: true,
        holds: Holds::Springs(&["x", "y", "z"]),
        symbol: Symbol::Spring,
        help: "Ties the support to the ground by springs along the axes.",
        ..RESTRAINT
    },
];
