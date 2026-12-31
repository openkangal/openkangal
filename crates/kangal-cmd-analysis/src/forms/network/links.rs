// SPDX-License-Identifier: AGPL-3.0-or-later
//! The components between two points.

use super::asked::{find, per_second, Asked, Component, Numbers, Shown, MPA, SQUARE_MM};
use super::machines::{self, Wheels};
use super::{hydraulics, metal, mixtures, plant};
use kangal_analysis::AnalysisError;
use kangal_network::part::{
    Cavity, Heater, Holes, Labyrinth, Leak, Passage, Relief, Restriction, Wall, Warmth,
};
use kangal_network::{Arrangement, Curve, Exchanger, Films, Part, Source, Turn};
use std::f64::consts::PI;

/// m in a mm.
const M: f64 = 1e-3;
/// J/kg in a MJ/kg.
const MEGA: f64 = 1e6;

/// What components name by numbers.
pub(super) struct Known<'a> {
    pub shafts: &'a Numbers,
    pub controls: &'a Numbers,
    pub metals: &'a Numbers,
    pub wheels: &'a Wheels<'a>,
}

impl Known<'_> {
    pub fn control(&self, c: &Component) -> Result<Option<usize>, AnalysisError> {
        let number = c.settings.count("controller");
        find(self.controls, number, c, "controller")
    }

    /// What turns the machine `c`.
    pub fn turn(&self, c: &Component) -> Result<Turn, AnalysisError> {
        let s = c.settings;
        let shaft = find(self.shafts, s.count("shaft"), c, "shaft")?;
        Ok(match shaft {
            Some(shaft) => Turn::Shaft {
                shaft,
                ratio: s.get("ratio"),
            },
            None => Turn::At(Curve::constant(per_second(s.get("running")))),
        })
    }
}

const ENDS: [&str; 2] = ["from", "to"];

/// Loss coefficients by the dynamic pressure in the narrower pipe: F. M.
/// White, *Fluid Mechanics*, section 6.9.
fn fitting(c: &Component) -> Result<f64, AnalysisError> {
    let s = c.settings;
    let shape = s.chosen("shape");
    let narrow = (s.get("diameter") / s.get("wide")).powi(2);
    if matches!(shape, "widening" | "narrowing") && narrow > 1.0 {
        return Err(c.refuse("the wide diameter is smaller than the other one"));
    }
    let widening = (1.0 - narrow) * (1.0 - narrow);
    Ok(match shape {
        "inlet" => 0.5,
        "outlet" => 1.0,
        "widening" => widening,
        "narrowing" if narrow < 0.76 * 0.76 => 0.42 * (1.0 - narrow),
        "narrowing" => widening,
        _ => s.get("coefficient"),
    })
}

fn pipe(c: &Component) -> Passage {
    let s = c.settings;
    let mut p = Passage::tube(s.get("length") * M, s.get("diameter") * M);
    p.area *= s.get("beside");
    p.roughness = s.get("roughness") * M;
    p.loss = s.get("loss");
    p.rise = s.get("rise") * M;
    p.wall = s.is_on("wall").then(|| Wall {
        transfer: s.get("transfer"),
        outside: s.get("outside"),
    });
    p
}

fn valve(out: &mut Asked, c: &Component, known: &Known) -> Result<Restriction, AnalysisError> {
    let s = c.settings;
    let listens = hydraulics::listens(out, c);
    Ok(Restriction {
        opening: c.value("opening", 1.0)?,
        control: known.control(c)?,
        relief: match s.chosen("acts") {
            "one_way" => Relief::OneWay,
            "relief" => Relief::Between(s.get("opens_at") * MPA, s.get("open_at") * MPA),
            _ => listens.unwrap_or(Relief::None),
        },
        quick: s.is_on("quick"),
        ..Restriction::hole(Restriction::area_of_kv(s.get("kv")))
    })
}

fn nozzle(c: &Component) -> Restriction {
    let s = c.settings;
    let hole = PI / 4.0 * s.get("diameter").powi(2) * SQUARE_MM;
    Restriction {
        jet: s.get("jet"),
        quick: s.is_on("quick"),
        ..Restriction::hole(hole * s.get("beside") * s.get("discharge"))
    }
}

fn seal(c: &Component, known: &Known) -> Result<Part, AnalysisError> {
    let s = c.settings;
    let (clearance, diameter) = (s.get("clearance") * M, s.get("diameter") * M);
    if s.chosen("form") == "gap" {
        let gap = Passage::gap(s.get("length") * M, diameter, clearance);
        return Ok(Part::Passage(gap));
    }
    Ok(Part::Labyrinth(Labyrinth {
        teeth: s.count("teeth") as u32,
        clearance,
        diameter,
        pitch: s.get("pitch") * M,
        discharge: s.get("discharge"),
        stepped: s.chosen("form") == "stepped",
        law: match s.chosen("law") {
            "stodola" => Leak::Stodola,
            _ => Leak::Martin,
        },
        follows: metal::follows(c, known.shafts, known.metals)?,
    }))
}

fn heater(out: &mut Asked, c: &Component, known: &Known) -> Result<Heater, AnalysisError> {
    let s = c.settings;
    let fuel = mixtures::fuel(s.chosen("of"));
    let warmth = match s.chosen("by") {
        "fuel" => Warmth::Fuel {
            flow: c.value("fuel", 1.0)?,
            value: fuel.map_or(s.get("heating_value") * MEGA, |f| f.lower_heat()),
            burnt: s.get("burnt"),
            leaves: fuel.map(|f| out.leaves(c, f)).transpose()?,
        },
        _ => Warmth::Power(c.value("power", 1.0)?),
    };
    Ok(Heater {
        passage: Passage::fitting(s.get("diameter") * M, s.get("loss")),
        warmth,
        control: known.control(c)?,
    })
}

fn exchanger(out: &mut Asked, c: &Component, known: &Known) -> Result<(), AnalysisError> {
    let s = c.settings;
    let side = |diameter: &str, loss: &str| {
        Part::Passage(Passage::fitting(s.get(diameter) * M, s.get(loss)))
    };
    let first = out.link(c, ENDS, side("diameter", "loss"));
    let ends = ["second_from", "second_to"];
    let second = out.link(c, ends, side("second_diameter", "second_loss"));
    let n = out.shown.len();
    for (shown, name) in out.shown[n - 2..].iter_mut().zip(["first", "second"]) {
        shown.name = format!("{}, {name} side", c.name);
    }
    out.net.exchangers.push(Exchanger {
        name: c.name.to_owned(),
        links: [first, second],
        conductance: s.get("conductance"),
        films: (s.chosen("passes") == "films").then(|| Films {
            conductance: ["film", "second_film"].map(|id| s.get(id)),
            flows: ["film_flow", "second_film_flow"].map(|id| s.get(id)),
            powers: ["film_power", "second_film_power"].map(|id| s.get(id)),
            between: s.get("between"),
        }),
        arrangement: match s.chosen("arrangement") {
            "parallel" => Arrangement::Parallel,
            "cross" => Arrangement::Cross,
            "first_mixed" => Arrangement::CrossMixed(0),
            "second_mixed" => Arrangement::CrossMixed(1),
            "shell" => Arrangement::Shell,
            _ => Arrangement::Counter,
        },
        body: metal::named(c, "metal", known.metals)?,
    });
    Ok(())
}

/// 1 along the axis, -1 against it.
pub(super) fn side(c: &Component) -> f64 {
    match c.settings.chosen("side") {
        "against" => -1.0,
        _ => 1.0,
    }
}

fn room(c: &Component, known: &Known) -> Result<Cavity, AnalysisError> {
    let s = c.settings;
    Ok(Cavity {
        inner: s.get("inner") * M,
        outer: s.get("outer") * M,
        gap: s.get("gap") * M,
        entering: s.get("entering"),
        turn: known.turn(c)?,
        side: side(c),
        both: s.is_on("both"),
    })
}

fn holes(c: &Component, known: &Known) -> Result<Holes, AnalysisError> {
    let s = c.settings;
    Ok(Holes {
        count: s.count("beside") as u32,
        diameter: s.get("diameter") * M,
        length: s.get("length") * M,
        rounding: s.get("rounding") * M,
        radii: ["inner", "outer"].map(|id| s.get(id) * M),
        entering: s.get("entering"),
        turn: known.turn(c)?,
    })
}

/// Adds `c` when it is one of these.
pub(super) fn add(out: &mut Asked, c: &Component, known: &Known) -> Result<(), AnalysisError> {
    let s = c.settings;
    let part = match c.form {
        "net_pipe" => {
            let [from, to] = out.ends(c, ENDS);
            let pieces = s.count("pieces");
            let first = out.net.passage(c.name, from, to, &pipe(c), pieces);
            out.draws(c, ENDS, [first, first + pieces - 1]);
            out.shown.push(Shown {
                name: c.name.to_owned(),
                first,
                last: first + pieces - 1,
            });
            return Ok(());
        }
        "net_exchanger" => {
            return exchanger(out, c, known);
        }
        "net_source" => {
            let node = out.places.node(&mut out.net, s.count("point"));
            let guest = out.brings(c)?;
            out.net.sources.push(Source {
                name: c.name.to_owned(),
                node,
                flow: c.value("flow", 1.0)?,
                temperature: s.get("temperature"),
                guest,
            });
            return Ok(());
        }
        "net_pump" | "net_compressor" | "net_turbine" => return machines::add(out, c, known),
        "net_fitting" => Part::Passage(Passage::fitting(s.get("diameter") * M, fitting(c)?)),
        "net_valve" => Part::Restriction(valve(out, c, known)?),
        "net_nozzle" => Part::Restriction(nozzle(c)),
        "net_seal" => seal(c, known)?,
        "net_heater" => Part::Heater(heater(out, c, known)?),
        "net_holes" => Part::Holes(holes(c, known)?),
        "net_disc_room" => Part::Cavity(room(c, known)?),
        "net_displacer" => plant::displacer(c, known)?,
        "net_expander" => plant::expander(c, known)?,
        "net_oil_pump" => hydraulics::geared(c, known)?,
        "net_flow_valve" => hydraulics::flow_valve(c, known)?,
        "net_four_way" => return hydraulics::four_way(out, c, known),
        "net_cylinder" => return out.cylinder(c),
        _ => return Ok(()),
    };
    out.link(c, ENDS, part);
    Ok(())
}
