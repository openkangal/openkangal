// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pumps, fans, compressors and turbines: what they do comes from a table,
//! from the point they are meant for, or from a Bladed Wheel of the analysed
//! document. Maps of wheels: docs/design/machine-maps.md.

use super::asked::{per_second, Asked, Component, MPA};
use super::links::Known;
use super::pumps::{self, Banded};
use crate::analysis_source::Source;
use crate::bladed_wheel::{definition, WheelResult};
use crate::doc::FeatureKind;
use kangal_analysis::AnalysisError;
use kangal_network::map::{
    lines_of, CompressorMap, MadeAt, MapError, Point, SpeedLine, TurbineMap,
};
use kangal_network::part::{CompressorPart, PumpPart, TurbinePart};
use kangal_network::{Part, Substance};
use kangal_turbo::offdesign::{compressor_map, turbine_map, Compressor, MapPoint, Turbine};
use kangal_turbo::sizing::{axial_turbine, compressor, radial_turbine, Gas, SizingError, Total};
use kangal_turbo::WheelSpec;

/// The speeds a map is computed at, as parts of the one it is made for.
const COMPRESSOR_SPEEDS: [f64; 9] = [0.15, 0.3, 0.45, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
const TURBINE_SPEEDS: [f64; 8] = [0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 1.0, 1.15];
/// Assumed for the work of a turbine of which only its point is known.
const AXIAL: f64 = 0.85;
const RADIAL: f64 = 0.82;

/// A machine with what a chart shows of it.
pub(super) struct Drawn {
    pub link: usize,
    pub name: String,
    pub curve: Shape,
}

pub(super) enum Shape {
    Compressor(Vec<SpeedLine>),
    Turbine(Vec<SpeedLine>),
    /// Between which lines the curve lies, when it was computed.
    Pump(Vec<Banded>),
}

/// The wheels of the analysed document and those below it, numbered as they
/// stand in the tree: housings and passages do not count.
pub(super) struct Wheels<'a>(Vec<(&'a str, &'a WheelSpec)>);

impl<'a> Wheels<'a> {
    pub fn of(source: &'a Source) -> Wheels<'a> {
        let mut all = Vec::new();
        for doc in &source.designs {
            for f in doc.state.features.iter().filter(|f| !f.deactivated) {
                let FeatureKind::BladedWheel(w) = &f.kind else {
                    continue;
                };
                if w.result != WheelResult::Wheel {
                    continue;
                }
                if let Ok(spec) = definition(doc, w, Some(f.id)) {
                    all.push((f.name.as_str(), spec));
                }
            }
        }
        Wheels(all)
    }

    pub(super) fn get(
        &self,
        c: &Component,
        id: &str,
    ) -> Result<Option<(&'a str, &'a WheelSpec)>, AnalysisError> {
        let number = c.settings.count(id);
        if number == 0 {
            return Ok(None);
        }
        let found = self.0.get(number - 1).copied();
        found.map(Some).ok_or_else(|| {
            let count = self.0.len();
            c.refuse(format!(
                "there is no Bladed Wheel number {number}: the document has {count}"
            ))
        })
    }

    /// The wheel of `c` and the vanes that stand before or around it.
    fn pair(&self, c: &Component) -> Result<[Option<(&'a str, &'a WheelSpec)>; 2], AnalysisError> {
        Ok([self.get(c, "wheel")?, self.get(c, "vanes")?])
    }
}

pub(super) fn why_no_map(c: &Component, e: MapError) -> AnalysisError {
    c.refuse(match e {
        MapError::TooFew => "its table needs two points for each speed at least",
        MapError::Value => {
            "its table has a value that cannot be: flows and speeds are above 0, pressure ratios \
             1 or more, efficiencies up to 1"
        }
        MapError::Twice => "its table has the same flow or speed twice",
    })
}

pub(super) fn why_no_size(c: &Component, e: SizingError) -> AnalysisError {
    c.refuse(match e {
        SizingError::BadInput(what) => format!("no wheel can be sized for it: {what}"),
        SizingError::Choked => "no wheel of this speed passes so much flow".to_owned(),
        SizingError::NoWork => "one wheel cannot do this much work at this speed".to_owned(),
    })
}

fn points(all: &[MapPoint]) -> Vec<Point> {
    let sound =
        |p: &&MapPoint| p.flow > 0.0 && p.ratio >= 1.0 && p.efficiency > 0.0 && p.efficiency <= 1.0;
    let point = |p: &MapPoint| Point {
        flow: p.flow,
        ratio: p.ratio,
        efficiency: p.efficiency,
    };
    all.iter().filter(sound).map(point).collect()
}

/// The lines a machine really works on.
fn useful<'a>(all: impl Iterator<Item = (f64, &'a [MapPoint])>) -> Vec<SpeedLine> {
    let line = |(speed, own): (f64, &[MapPoint])| SpeedLine {
        speed,
        points: points(own),
    };
    all.map(line).filter(|l| l.points.len() > 1).collect()
}

/// The losses of axial blades fall with this power of the Reynolds number.
const SODERBERG: f64 = 0.25;

/// The state a map is made at and the gas there.
struct Inlet {
    gas: Gas,
    total: Total,
    made: MadeAt,
}

fn inlet(c: &Component, fluid: &Substance) -> Result<Inlet, AnalysisError> {
    if !fluid.is_gas() {
        return Err(c.refuse("it works on a gas, and its circuit has a liquid"));
    }
    let s = c.settings;
    let (p, t) = (s.get("made_p") * MPA, s.get("made_t"));
    let (cp, gamma) = (fluid.cp(t), fluid.gamma(t));
    Ok(Inlet {
        gas: Gas { cp, gamma },
        total: Total { t, p },
        made: MadeAt { p, t, cp, gamma },
    })
}

/// The typed map with its speeds in rad/s.
fn typed(c: &Component) -> Result<Vec<SpeedLine>, AnalysisError> {
    let rows = c.rows.iter().filter(|r| r.len() == 4);
    let rows: Vec<[f64; 4]> = rows.map(|r| [per_second(r[0]), r[1], r[2], r[3]]).collect();
    lines_of(&rows).map_err(|e| why_no_map(c, e))
}

fn of_compressor(
    c: &Component,
    at: &Inlet,
    wheels: &Wheels,
    notes: &mut Vec<String>,
) -> Result<Vec<SpeedLine>, AnalysisError> {
    let s = c.settings;
    let speed = per_second(s.get("speed"));
    let shape = match s.chosen("known") {
        "map" => return typed(c),
        "wheel" => {
            let [wheel, around] = wheels.pair(c)?;
            let (name, spec) = wheel.ok_or_else(|| c.refuse("it needs a wheel"))?;
            let made = Compressor::of_wheel(spec, around.map(|a| a.1));
            notes.push(format!(
                "{}: its map is computed from {name}{} by the mean line",
                c.name,
                around.map_or(String::new(), |a| format!(" and {}", a.0))
            ));
            made.ok_or_else(|| c.refuse(format!("{name} is no radial compressor")))?
        }
        _ => {
            let duty = compressor::Duty {
                gas: at.gas,
                inlet: at.total,
                mass_flow: s.get("flow"),
                pressure_ratio: s.get("pressure_ratio"),
                speed: Some(speed),
                diameter: None,
            };
            let choice = compressor::Choice::default();
            let sized = compressor::design(&duty, &choice).map_err(|e| why_no_size(c, e))?;
            notes.push(format!(
                "{}: its map is that of a radial wheel of {:.1} mm sized for its point",
                c.name,
                1000.0 * sized.diameter
            ));
            Compressor::of_sized(&sized, &choice, &duty)
        }
    };
    let speeds = COMPRESSOR_SPEEDS.map(|part| part * speed);
    let map = compressor_map(&shape, &at.gas, at.total, &speeds, 12);
    Ok(useful(map.iter().map(|l| (l.speed, &l.points[..]))))
}

/// The lines, and whether their losses are known to follow the Reynolds number.
fn of_turbine(
    c: &Component,
    at: &Inlet,
    wheels: &Wheels,
    notes: &mut Vec<String>,
) -> Result<(Vec<SpeedLine>, bool), AnalysisError> {
    let s = c.settings;
    let speed = per_second(s.get("speed"));
    let (flow, ratio) = (s.get("flow"), s.get("pressure_ratio"));
    let ideal = at.gas.cp * at.total.t * (1.0 - ratio.powf(-at.gas.exponent()));
    let mut most = 3.5f64;
    let shape = match (s.chosen("known"), s.chosen("through")) {
        ("map", _) => return Ok((typed(c)?, false)),
        ("wheel", _) => {
            let [wheel, before] = wheels.pair(c)?;
            let (name, spec) = wheel.ok_or_else(|| c.refuse("it needs a wheel"))?;
            notes.push(format!(
                "{}: its map is computed from {name}{} by the mean line",
                c.name,
                before.map_or(" with vanes that suit it".to_owned(), |a| format!(
                    " and {}",
                    a.0
                ))
            ));
            let made = Turbine::of_wheel(spec, before.map(|b| b.1));
            made.ok_or_else(|| c.refuse(format!("{name} is no turbine")))?
        }
        (_, through) => {
            most = most.max(1.6 * ratio);
            let none = || c.refuse("no turbine passes this flow at this point");
            notes.push(format!(
                "{}: its map is that of {} wheel sized for its point",
                c.name,
                if through == "radial" {
                    "a radial"
                } else {
                    "an axial"
                }
            ));
            if through == "radial" {
                let duty = radial_turbine::Duty {
                    gas: at.gas,
                    inlet: at.total,
                    mass_flow: flow,
                    work: RADIAL * ideal,
                    speed: Some(speed),
                    diameter: None,
                };
                let choice = radial_turbine::Choice::default();
                let stage =
                    radial_turbine::design(&duty, &choice).map_err(|e| why_no_size(c, e))?;
                Turbine::of_radial(&stage, &at.gas, at.total, flow).ok_or_else(none)?
            } else {
                let duty = axial_turbine::Duty {
                    gas: at.gas,
                    inlet: at.total,
                    mass_flow: flow,
                    work: AXIAL * ideal,
                    speed,
                    tip_diameter: None,
                };
                let choice = axial_turbine::Choice::default();
                let stage = axial_turbine::design(&duty, &choice).map_err(|e| why_no_size(c, e))?;
                Turbine::of_axial(&stage, choice.clearance, &at.gas, at.total, flow)
                    .ok_or_else(none)?
            }
        }
    };
    let speeds = TURBINE_SPEEDS.map(|part| part * speed);
    let map = turbine_map(&shape, &at.gas, at.total, &speeds, most, 25);
    let lines = useful(map.iter().map(|l| (l.speed, &l.points[..])));
    Ok((lines, shape.chord.is_some()))
}

/// Adds the machine `c`.
pub(super) fn add(out: &mut Asked, c: &Component, known: &Known) -> Result<(), AnalysisError> {
    let turn = known.turn(c)?;
    let fluid = out.places.fluid(c.settings.count("from"));
    let fluid = out.net.fluids[fluid];
    let (part, curve) = match c.form {
        "net_pump" => {
            let (curve, band) = pumps::curve(c, &fluid, known.wheels, &mut out.notes)?;
            (Part::Pump(PumpPart { curve, turn }), Shape::Pump(band))
        }
        "net_compressor" => {
            let at = inlet(c, &fluid)?;
            let lines = of_compressor(c, &at, known.wheels, &mut out.notes)?;
            let map = CompressorMap::new(lines.clone(), at.made).map_err(|e| why_no_map(c, e))?;
            let part = Part::Compressor(CompressorPart { map, turn });
            (part, Shape::Compressor(lines))
        }
        _ => {
            let at = inlet(c, &fluid)?;
            let (lines, thins) = of_turbine(c, &at, known.wheels, &mut out.notes)?;
            let mut map = TurbineMap::new(lines.clone(), at.made).map_err(|e| why_no_map(c, e))?;
            // A typed map mostly says standard air whatever it was measured in.
            if thins {
                map = map.thinner_loses(SODERBERG);
            }
            let part = Part::Turbine(TurbinePart { map, turn });
            (part, Shape::Turbine(lines))
        }
    };
    let link = out.link(c, ["from", "to"], part);
    out.drawn.push(Drawn {
        link,
        name: c.name.to_owned(),
        curve,
    });
    Ok(())
}
