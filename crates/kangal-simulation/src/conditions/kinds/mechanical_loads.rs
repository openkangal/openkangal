// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table of the mechanical loads and masses.
//! Design note: docs/design/analysis-conditions.md.

use super::{KindSpec, LOAD, PLACE, TIME, TIME_PLACE};
use crate::conditions::{
    ChoiceSpec, DirectionNeed, PointNeed, Quantity, Role, SupportNeed, Symbol, ValueSpec, Zero,
};
use crate::selection::{EntityKind::*, SurfaceShape};

const ALONG: &str = "Positive along the direction.";
const ON_BODIES: KindSpec = KindSpec {
    supports: &[Body],
    support_need: SupportNeed::WholeOrSome,
    symbol: Symbol::BodyArrow,
    ..LOAD
};
const MASS: KindSpec = KindSpec {
    role: Role::Mass,
    ..LOAD
};

const fn on_axis(i: usize) -> ValueSpec {
    let mut v = PLACE[i].optional();
    v.help = "A point of the axis. Not given: that of the element that gives the direction, else the origin.";
    v
}

const fn acceleration(help: &'static str) -> ValueSpec {
    ValueSpec::new("acceleration", "Acceleration", Quantity::Acceleration, help).over(TIME)
}

pub(super) static KINDS: &[KindSpec] = &[
    KindSpec {
        id: "pressure",
        name: "Pressure",
        supports: &[Face],
        values: &[ValueSpec::new("pressure", "Pressure", Quantity::Pressure, "Positive presses on the material.")
            .over(TIME_PLACE)],
        axis_system: true,
        symbol: Symbol::ArrowField,
        help: "Presses on faces, square to them everywhere.",
        ..LOAD
    },
    KindSpec {
        id: "force",
        name: "Distributed Force",
        supports: &[Face, Edge, Vertex],
        values: &[ValueSpec::new("force", "Force", Quantity::Force, ALONG).over(TIME)],
        direction: DirectionNeed::Fixed,
        axis_system: true,
        help: "Spreads a total force evenly over all its supports together.",
        ..LOAD
    },
    KindSpec {
        id: "surface_force",
        name: "Surface Force Density",
        supports: &[Face],
        values: &[ValueSpec::new("density", "Force per area", Quantity::Pressure, ALONG).over(TIME_PLACE)],
        direction: DirectionNeed::FixedOrNormal,
        axis_system: true,
        symbol: Symbol::ArrowField,
        help: "Pulls on every piece of a face with the same force per area in one direction.",
        ..LOAD
    },
    KindSpec {
        id: "line_force",
        name: "Line Force Density",
        supports: &[Edge],
        values: &[ValueSpec::new("density", "Force per length", Quantity::ForcePerLength, ALONG).over(TIME_PLACE)],
        direction: DirectionNeed::Fixed,
        axis_system: true,
        symbol: Symbol::ArrowField,
        help: "Loads an edge with a force per length in one direction.",
        ..LOAD
    },
    KindSpec {
        id: "moment",
        name: "Moment",
        supports: &[Face, Edge],
        values: &[ValueSpec::new("moment", "Moment", Quantity::Moment, "Positive turns right-handed around the axis.")
            .over(TIME)],
        direction: DirectionNeed::Fixed,
        axis_system: true,
        symbol: Symbol::CurvedArrow,
        help: "Turns the support around an axis without pushing it.",
        ..LOAD
    },
    KindSpec {
        id: "bearing_load",
        name: "Bearing Load",
        supports: &[Face],
        shapes: &[SurfaceShape::Cylinder],
        values: &[ValueSpec::new("force", "Force", Quantity::Force, "Positive along the direction, pushing the material.")
            .over(TIME)],
        choices: &[ChoiceSpec {
            key: "profile",
            label: "Pressure over the angle",
            options: &[("cosine", "Cosine"), ("parabolic", "Parabolic")],
        }],
        direction: DirectionNeed::Fixed,
        axis_system: true,
        symbol: Symbol::ArrowField,
        help: "Presses a pin against the half of a cylinder face that lies in the direction of the force.",
        ..LOAD
    },
    KindSpec {
        id: "hydrostatic_pressure",
        name: "Hydrostatic Pressure",
        supports: &[Face],
        values: &[
            ValueSpec::new("density", "Fluid density", Quantity::Density, "Density of the fluid.")
                .not_negative()
                .zero(Zero::Refused),
            ValueSpec::new("acceleration", "Gravity", Quantity::Acceleration, "Pull on the fluid.")
                .default(9806.65, "mm/s²")
                .not_negative()
                .over(TIME),
            ValueSpec::new(
                "level",
                "Fluid level",
                Quantity::Length,
                "Height of the surface over the origin of the axis system, against the direction of gravity.",
            )
            .zero(Zero::Fine)
            .over(TIME),
        ],
        direction: DirectionNeed::Fixed,
        axis_system: true,
        symbol: Symbol::ArrowRamp,
        help: "Presses with a resting fluid: more with the depth, nothing above its level. The direction is that of gravity.",
        ..LOAD
    },
    KindSpec {
        id: "gravity",
        name: "Gravity",
        values: &[acceleration("Positive pulls along the direction.").default(9806.65, "mm/s²")],
        direction: DirectionNeed::Fixed,
        axis_system: true,
        help: "Loads bodies with their own weight.",
        ..ON_BODIES
    },
    KindSpec {
        id: "acceleration",
        name: "Acceleration",
        values: &[acceleration("Positive speeds the body up along the direction; its inertia acts against it.")],
        direction: DirectionNeed::Fixed,
        axis_system: true,
        help: "Loads bodies with the inertia of a motion that speeds up or slows down.",
        ..ON_BODIES
    },
    KindSpec {
        id: "rotation",
        name: "Rotation",
        values: &[
            ValueSpec::new("speed", "Speed", Quantity::AngularVelocity, "Its sign does not change the force.")
                .over(TIME),
            ValueSpec::new(
                "angular_acceleration",
                "Angular acceleration",
                Quantity::AngularAcceleration,
                "Positive speeds up right-handed around the axis; the inertia acts against it.",
            )
            .optional()
            .over(TIME),
            on_axis(0),
            on_axis(1),
            on_axis(2),
        ],
        direction: DirectionNeed::Fixed,
        point: PointNeed::OnAxis,
        axis_system: true,
        symbol: Symbol::CurvedArrow,
        help: "Loads bodies with the centrifugal force of a rotation around an axis.",
        ..ON_BODIES
    },
    KindSpec {
        id: "temperature_load",
        name: "Temperature Load",
        values: &[
            ValueSpec::new("temperature", "Temperature", Quantity::Temperature, "Temperature of the body.")
                .zero(Zero::Fine)
                .over(TIME_PLACE),
            ValueSpec::new(
                "reference",
                "Stress-free temperature",
                Quantity::Temperature,
                "Temperature at which the body has its drawn size.",
            )
            .default(20.0, "°C")
            .zero(Zero::Fine),
        ],
        axis_system: true,
        adds: false,
        symbol: Symbol::Thermometer,
        help: "Lets bodies expand by a temperature given here. The result of a thermal study is linked to the study instead.",
        ..ON_BODIES
    },
    KindSpec {
        id: "remote_force",
        name: "Remote Force",
        supports: &[Face, Edge],
        values: &[
            ValueSpec::new("force", "Force", Quantity::Force, ALONG).over(TIME),
            PLACE[0],
            PLACE[1],
            PLACE[2],
        ],
        direction: DirectionNeed::Fixed,
        point: PointNeed::Place,
        axis_system: true,
        symbol: Symbol::LinkedArrow,
        help: "Carries a force acting at a far point to the support, with its moment, without stiffening the support.",
        ..LOAD
    },
    KindSpec {
        id: "bolt_pretension",
        name: "Bolt Pretension",
        supports: &[Face],
        shapes: &[SurfaceShape::Cylinder],
        values: &[
            ValueSpec::new("force", "Preload", Quantity::Force, "Tension in the shank of each bolt.")
                .not_negative()
                .over(TIME)
                .when("given", "force"),
            ValueSpec::new("shortening", "Shortening", Quantity::Length, "Length taken out of each shank.")
                .not_negative()
                .over(TIME)
                .when("given", "shortening"),
        ],
        choices: &[ChoiceSpec {
            key: "given",
            label: "Given by",
            options: &[("force", "Preload"), ("shortening", "Shortening")],
        }],
        symbol: Symbol::Preload,
        help: "Tightens bolts, each along the axis of its shank, before the other loads act.",
        ..LOAD
    },
    KindSpec {
        id: "point_mass",
        name: "Point Mass",
        supports: &[Face, Edge, Vertex],
        values: &[
            ValueSpec::new("mass", "Mass", Quantity::Mass, "Total mass.").not_negative(),
            PLACE[0],
            PLACE[1],
            PLACE[2],
        ],
        point: PointNeed::Place,
        axis_system: true,
        symbol: Symbol::MassPoint,
        help: "Hangs the mass of a part that is not modelled, at its centre of gravity, on the support.",
        ..MASS
    },
    KindSpec {
        id: "distributed_mass",
        name: "Distributed Mass",
        supports: &[Face, Edge],
        values: &[ValueSpec::new("mass", "Mass", Quantity::Mass, "Total mass, over all supports together.").not_negative()],
        symbol: Symbol::MassField,
        help: "Spreads a mass evenly over the support, such as a coating or a load that moves with the part.",
        ..MASS
    },
];
