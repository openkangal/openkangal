// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table of the thermal conditions.
//! Design note: docs/design/analysis-conditions.md.

use super::{KindSpec, LOAD, TIME, TIME_PLACE};
use crate::conditions::{
    Holds, Physics, Quantity, Role, SupportNeed, Symbol, ValueSpec, Variable, Zero,
};
use crate::selection::EntityKind::*;

const HEAT: KindSpec = KindSpec {
    physics: Physics::Thermal,
    symbol: Symbol::HeatArrows,
    ..LOAD
};
const INTO: &str = "Positive heats the body, negative cools it.";

const fn temperature(key: &'static str, label: &'static str, help: &'static str) -> ValueSpec {
    ValueSpec::new(key, label, Quantity::Temperature, help).zero(Zero::Fine)
}

pub(super) static KINDS: &[KindSpec] = &[
    KindSpec {
        id: "fixed_temperature",
        name: "Fixed Temperature",
        role: Role::Restraint,
        supports: &[Face, Edge, Vertex, Body],
        values: &[temperature("temperature", "Temperature", "Temperature the support is kept at.").over(TIME_PLACE)],
        axis_system: true,
        holds: Holds::Field("temperature"),
        symbol: Symbol::Thermometer,
        help: "Keeps the support at a temperature, whatever heat that takes.",
        ..HEAT
    },
    KindSpec {
        id: "heat_flow",
        name: "Heat Flow",
        supports: &[Face, Edge, Vertex, Body],
        values: &[ValueSpec::new("power", "Power", Quantity::Power, INTO).over(TIME)],
        help: "Feeds a total power into its supports, spread evenly over all of them together.",
        ..HEAT
    },
    KindSpec {
        id: "heat_flux",
        name: "Heat Flux",
        supports: &[Face],
        values: &[ValueSpec::new("flux", "Heat flux", Quantity::HeatFlux, INTO).over(TIME_PLACE)],
        axis_system: true,
        help: "Feeds the same power into every piece of area of a face.",
        ..HEAT
    },
    KindSpec {
        id: "convection",
        name: "Convection",
        supports: &[Face],
        values: &[
            ValueSpec::new(
                "coefficient",
                "Heat transfer coefficient",
                Quantity::HeatTransfer,
                "Power per area and degree between the face and the fluid. A table over temperature takes that of the face.",
            )
            .not_negative()
            .over(&[Variable::Time, Variable::X, Variable::Y, Variable::Z, Variable::Temperature]),
            temperature("ambient", "Ambient temperature", "Temperature of the fluid away from the face.")
                .over(TIME_PLACE),
        ],
        axis_system: true,
        symbol: Symbol::Fluid,
        help: "Exchanges heat between a face and a fluid passing it.",
        ..HEAT
    },
    KindSpec {
        id: "heat_source",
        name: "Heat Source",
        supports: &[Body],
        support_need: SupportNeed::WholeOrSome,
        values: &[ValueSpec::new("density", "Power per volume", Quantity::HeatSource, INTO).over(TIME_PLACE)],
        axis_system: true,
        symbol: Symbol::Flame,
        help: "Makes heat everywhere inside bodies, as an electric current or a reaction does.",
        ..HEAT
    },
    KindSpec {
        id: "initial_temperature",
        name: "Initial Temperature",
        role: Role::Start,
        supports: &[Body],
        support_need: SupportNeed::WholeOrSome,
        values: &[temperature("temperature", "Temperature", "Temperature of the body at the start.").over(&[
            Variable::X,
            Variable::Y,
            Variable::Z,
        ])],
        axis_system: true,
        adds: false,
        symbol: Symbol::Thermometer,
        help: "Gives the temperature a computation over time starts from.",
        ..HEAT
    },
];
