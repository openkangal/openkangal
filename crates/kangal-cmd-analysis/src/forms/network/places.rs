// SPDX-License-Identifier: AGPL-3.0-or-later
//! The points of a network, which its components name by numbers, and the
//! fluid each circuit is full of.

use super::asked::{refuse, Component, CUBIC_MM, MPA, SQUARE_MM};
use super::plant;
use crate::analysis::Settings;
use kangal_analysis::AnalysisError;
use kangal_network::part::TwoPhase;
use kangal_network::{
    Air, Curve, Draw, Gas, Heat, Liquid, Network, Real, RealFluid, Store, Substance, Thinning,
    Vapour,
};
use std::collections::BTreeMap;

/// J/(mol K).
const GAS_CONSTANT: f64 = 8.314_463;

/// Which node stands for a point, and which fluid a circuit has.
#[derive(Default)]
pub(super) struct Places {
    pub nodes: BTreeMap<usize, usize>,
    /// Point to circuit, and circuit to fluid.
    circuits: BTreeMap<usize, usize>,
    fluids: BTreeMap<usize, usize>,
    /// What components take at a point of a room with both phases.
    draws: BTreeMap<usize, Draw>,
    /// How the friction of each fluid is found where it boils.
    laws: Vec<TwoPhase>,
}

fn preset(id: &str) -> Substance {
    match id {
        "air" => Substance::Gas(Gas::AIR),
        "oil" => Substance::Liquid(Liquid::HYDRAULIC_OIL),
        "steam" => Substance::Real(Real::new(RealFluid::Water)),
        "r134a" => Substance::Real(Real::new(RealFluid::R134a)),
        _ => Substance::Liquid(Liquid::WATER),
    }
}

/// A liquid with the bubbles of air asked for.
fn with_air(fluid: Substance, s: &Settings) -> Substance {
    match fluid {
        Substance::Liquid(l) if matches!(s.chosen("fluid"), "oil" | "liquid") => {
            Substance::Liquid(Liquid {
                air: Air {
                    share: s.get("air_share") / 100.0,
                    ..Air::NONE
                },
                ..l
            })
        }
        own => own,
    }
}

/// The fluid of the study.
pub(super) fn of_study(s: &Settings) -> Substance {
    with_air(preset(s.chosen("fluid")), s)
}

fn typed(c: &Component) -> Result<Substance, AnalysisError> {
    let s = c.settings;
    let kind = s.chosen("fluid");
    if !matches!(kind, "gas" | "liquid") {
        return Ok(with_air(preset(kind), s));
    }
    let (cp, viscosity) = (s.get("cp"), s.get("viscosity") / 1000.0);
    if kind == "liquid" {
        let own = Substance::Liquid(Liquid {
            density: s.get("density"),
            cp,
            viscosity: Thinning::Falling {
                viscosity,
                at: 293.15,
                by: 0.0,
            },
            bulk_modulus: s.get("bulk_modulus") * MPA,
            vapour: Vapour::None,
            air: Air::NONE,
        });
        return Ok(with_air(own, s));
    }
    let r = GAS_CONSTANT / (s.get("molar_mass") / 1000.0);
    if cp <= 1.01 * r {
        return Err(c.refuse(format!(
            "a gas of this molar mass has a heat capacity of more than {r:.0} J/(kg K)"
        )));
    }
    Ok(Substance::Gas(Gas {
        r,
        heat: Heat::Constant(cp),
        // As that of air grows with the temperature, from 20 °C on.
        viscosity: [viscosity, 293.15, 110.4],
        air: 0.0,
    }))
}

/// How friction is found where the fluid with these settings boils.
pub(super) fn law(s: &Settings) -> TwoPhase {
    plant::law(s.chosen("both"))
}

/// Is it a tank with liquid and its vapour above it?
pub(super) fn has_both(c: &Component) -> bool {
    c.form == "net_tank" && c.settings.chosen("filled") == "both"
}

/// The points each component joins, pair by pair.
fn joined(c: &Component) -> Vec<[usize; 2]> {
    let s = c.settings;
    match c.form {
        "net_open_end" | "net_tank" | "net_source" | "net_shaft" | "net_motor"
        | "net_controller" | "net_other_fluid" | "net_face" | "net_metal" | "net_heat_path"
        | "net_wheel_flow" | "net_cylinder" => Vec::new(),
        "net_four_way" => {
            let supply = s.count("supply");
            let others = ["tank", "first", "second"];
            others.map(|id| [supply, s.count(id)]).to_vec()
        }
        "net_exchanger" => vec![
            [s.count("from"), s.count("to")],
            [s.count("second_from"), s.count("second_to")],
        ],
        _ => vec![[s.count("from"), s.count("to")]],
    }
}

impl Places {
    /// The circuits `all` make, with their fluids put into `net`.
    pub fn of(
        all: &[Component],
        net: &mut Network,
        law_of_study: TwoPhase,
    ) -> Result<Places, AnalysisError> {
        let mut out = Places::default();
        // Both points of a room with both phases are one place.
        let drums = all.iter().filter(|c| has_both(c));
        let drums = drums.map(|c| ["point", "vapour_point"].map(|id| c.settings.count(id)));
        for [a, b] in all.iter().flat_map(joined).chain(drums) {
            let (one, two) = (out.circuit(a), out.circuit(b));
            let least = one.min(two);
            for at in out.circuits.values_mut() {
                if *at == one || *at == two {
                    *at = least;
                }
            }
        }
        for c in all.iter().filter(|c| c.form == "net_other_fluid") {
            let point = c.settings.count("point");
            let circuit = out.circuit(point);
            net.fluids.push(typed(c)?);
            let own = net.fluids.len() - 1;
            if out.fluids.insert(circuit, own).is_some() {
                return Err(c.refuse(format!(
                    "the circuit of point {point} has got another fluid already"
                )));
            }
        }
        // The first fluid is that of the study.
        out.laws.push(law_of_study);
        let others = all.iter().filter(|c| c.form == "net_other_fluid");
        out.laws.extend(others.map(|c| law(c.settings)));
        Ok(out)
    }

    /// How friction is found in fluid `fluid` where it boils.
    pub fn law(&self, fluid: usize) -> TwoPhase {
        self.laws.get(fluid).copied().unwrap_or_default()
    }

    /// What a component takes at `point`.
    pub fn draw(&self, point: usize) -> Draw {
        self.draws.get(&point).copied().unwrap_or_default()
    }

    /// Gives the room with both phases at `node` its second point, above the liquid.
    pub fn second(&mut self, c: &Component, node: usize) -> Result<(), AnalysisError> {
        let [low, high] = ["point", "vapour_point"].map(|id| c.settings.count(id));
        if low == high || self.nodes.contains_key(&high) {
            return Err(c.refuse(format!(
                "vapour leaves it at point {high}, which is taken: give it a number of its own"
            )));
        }
        self.nodes.insert(high, node);
        self.draws.insert(low, Draw::Liquid);
        self.draws.insert(high, Draw::Vapour);
        Ok(())
    }

    /// The circuit of a point: the lowest number of its points.
    fn circuit(&mut self, point: usize) -> usize {
        *self.circuits.entry(point).or_insert(point)
    }

    /// The fluid at a point, by its place in the network.
    pub fn fluid(&self, point: usize) -> usize {
        let circuit = self.circuits.get(&point).copied().unwrap_or(point);
        self.fluids.get(&circuit).copied().unwrap_or(0)
    }

    /// The node of a point; made when it is not there.
    pub fn node(&mut self, net: &mut Network, point: usize) -> usize {
        if let Some(n) = self.nodes.get(&point) {
            return *n;
        }
        let n = net.joint(&format!("Point {point}"));
        net.nodes[n].fluid = self.fluid(point);
        self.nodes.insert(point, n);
        n
    }

    /// The node of the point `id` of `c`, which another component made.
    pub fn known(&self, c: &Component, id: &str) -> Result<usize, AnalysisError> {
        let number = c.settings.count(id);
        let node = self.nodes.get(&number).copied();
        node.ok_or_else(|| c.refuse(format!("there is no point {number}")))
    }

    /// Puts an open end or a tank to a point, and says its node.
    pub fn put(
        &mut self,
        net: &mut Network,
        c: &Component,
        store: Store,
    ) -> Result<usize, AnalysisError> {
        let point = c.settings.count("point");
        let n = self.node(net, point);
        if net.nodes[n].store != Store::None {
            let other = &net.nodes[n].name;
            return Err(c.refuse(format!("point {point} has got {other} already")));
        }
        net.nodes[n].store = store;
        net.nodes[n].name = format!("{} (point {point})", c.name);
        Ok(n)
    }
}

pub(super) fn open_end(c: &Component) -> Result<Store, AnalysisError> {
    let s = c.settings;
    let (p, t) = (s.get("pressure") * MPA, s.get("temperature"));
    let mut pressure = Curve::constant(p);
    let mut temperature = Curve::constant(t);
    match s.chosen("changes") {
        "pressure" => pressure = c.course(MPA)?,
        "temperature" => temperature = c.course(1.0)?,
        _ => {}
    }
    Ok(Store::Held {
        pressure,
        temperature,
    })
}

pub(super) fn tank(c: &Component) -> Store {
    let s = c.settings;
    let temperature = s.get("temperature");
    // mm³ to m³.
    let volume = s.get("volume") * CUBIC_MM;
    let pressure = s.get("pressure") * MPA;
    match s.chosen("filled") {
        "open" => Store::Surface {
            area: s.get("surface") * SQUARE_MM,
            level: s.get("level") / 1000.0,
            temperature,
        },
        "cushion" => Store::Cushion {
            volume,
            filled_to: s.get("empty_at") * MPA,
            exponent: s.get("exponent"),
            pressure,
            temperature,
        },
        _ => Store::Filled {
            volume,
            pressure,
            temperature,
        },
    }
}

/// A network in which nothing runs is refused before it is computed.
pub(super) fn some(all: &[Component]) -> Result<(), AnalysisError> {
    match all.iter().any(|c| !joined(c).is_empty()) {
        true => Ok(()),
        false => Err(refuse(
            "nothing joins two points yet: add a pipe, a valve or a machine",
        )),
    }
}
