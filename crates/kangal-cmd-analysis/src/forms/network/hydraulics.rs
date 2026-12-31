// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cylinders, four-way valves, oil pumps and motors, and valves that keep a flow or a
//! pressure.

use super::asked::{Asked, Component, Shown, CUBIC_MM, MPA};
use super::links::Known;
use kangal_analysis::AnalysisError;
use kangal_network::part::{Edge, Geared, Metered, Pilot, Relief, Restriction};
use kangal_network::{Curve, Mover, Moves, Part, Rod, Rub, Spool, Store, Turn};
use std::f64::consts::PI;

/// m in a mm.
const M: f64 = 1e-3;
/// m³/s in a litre a minute.
const LITRES: f64 = 1.0 / 60_000.0;
/// Leaks are told at this difference of pressure, Pa.
const LEAKS_AT: f64 = 1e7;

fn leak(c: &Component) -> f64 {
    c.settings.get("leak") * LITRES / LEAKS_AT
}

pub(super) fn geared(c: &Component, known: &Known) -> Result<Part, AnalysisError> {
    Ok(Part::Geared(Geared {
        volume: c.settings.get("volume") * CUBIC_MM,
        leak: leak(c),
        drag: c.settings.get("drag"),
        turn: known.turn(c)?,
    }))
}

pub(super) fn flow_valve(c: &Component, known: &Known) -> Result<Part, AnalysisError> {
    let s = c.settings;
    Ok(Part::Metered(Metered {
        flow: s.get("litres") * LITRES,
        opening: c.value("opening", 1.0)?,
        control: known.control(c)?,
        least: s.get("least") * MPA,
    }))
}

/// What opens a valve that listens to pressures. They are typed as differences to the
/// surroundings, `around` Pa.
pub(super) fn listens(out: &mut Asked, c: &Component) -> Option<Relief> {
    let s = c.settings;
    let around = out.net.ambient;
    let (set, band) = (s.get("set") * MPA, s.get("range") * MPA);
    let (weights, third) = match s.chosen("acts") {
        "reducing" => ([0.0, -1.0, 0.0], None),
        "sequence" => ([1.0, 0.0, 0.0], None),
        "counter" => {
            let third = out.places.node(&mut out.net, s.count("pilot"));
            ([1.0, 0.0, s.get("counts")], Some(third))
        }
        _ => return None,
    };
    // A reducing valve is open below its pressure and shut above it.
    let sign = if weights[1] < 0.0 { -1.0 } else { 1.0 };
    let whole: f64 = weights.iter().sum();
    Some(Relief::By(Pilot {
        weights,
        third,
        set: sign * set + around * whole,
        band,
    }))
}

/// The four edges of a valve with a spool.
pub(super) fn four_way(out: &mut Asked, c: &Component, known: &Known) -> Result<(), AnalysisError> {
    let s = c.settings;
    let spool = out.net.movers.len();
    let control = known.control(c)?;
    let order = match control {
        Some(_) => Curve::constant(0.0),
        None => c.value("spool", 1.0)?,
    };
    out.net.movers.push(Mover {
        name: c.name.to_owned(),
        what: Moves::Spool(Spool {
            order,
            control,
            quick: 2.0 * PI * s.get("frequency"),
            damping: s.get("damping"),
        }),
    });
    let ways = [
        (["supply", "first"], 1.0, "supply to A"),
        (["second", "tank"], 1.0, "B to tank"),
        (["supply", "second"], -1.0, "supply to B"),
        (["first", "tank"], -1.0, "A to tank"),
    ];
    for (ends, side, name) in ways {
        let edge = Restriction {
            edge: Some(Edge {
                spool,
                side,
                lap: s.get("lap"),
            }),
            ..Restriction::hole(Restriction::area_of_kv(s.get("kv")))
        };
        out.link(c, ends, Part::Restriction(edge));
        if let Some(shown) = out.shown.last_mut() {
            shown.name = format!("{}, {name}", c.name);
        }
    }
    Ok(())
}

impl Asked {
    /// The room of cylinder `c` at the point `id`; none for 0, which is open to the air.
    fn room(
        &mut self,
        c: &Component,
        id: &str,
        pressure: &str,
    ) -> Result<Option<usize>, AnalysisError> {
        let s = c.settings;
        let point = s.count(id);
        if point == 0 {
            return Ok(None);
        }
        let node = self.places.node(&mut self.net, point);
        let stays = s.get("stays") * CUBIC_MM;
        match &mut self.net.nodes[node].store {
            // A second cylinder at the same point shares its room.
            Store::Filled { volume, .. } => *volume += stays,
            store @ Store::None => {
                *store = Store::Filled {
                    volume: stays,
                    pressure: s.get(pressure) * MPA,
                    temperature: s.get("temperature"),
                };
            }
            _ => {
                return Err(c.refuse(format!(
                    "point {point} is an open end or a tank: put a pipe or a valve between them"
                )));
            }
        }
        Ok(Some(node))
    }

    pub(super) fn cylinder(&mut self, c: &Component) -> Result<(), AnalysisError> {
        let s = c.settings;
        let bore = s.get("bore");
        let area = |rod: &str| PI / 4.0 * (bore * bore - s.get(rod).powi(2)) * M * M;
        let areas = [area("back_rod"), area("rod")];
        if areas.iter().any(|a| *a <= 0.0) {
            return Err(c.refuse("its rod is as thick as its bore"));
        }
        if s.get("starts") > s.get("stroke") {
            return Err(c.refuse("it starts beyond its stroke"));
        }
        let rooms = [
            self.room(c, "point", "pressure")?,
            self.room(c, "second", "second_pressure")?,
        ];
        if rooms[0] == rooms[1] {
            return Err(c.refuse("both its rooms are at one point, or it has none"));
        }
        if let ([Some(a), Some(b)], true) = (rooms, leak(c) > 0.0) {
            // Past the piston: a pump that never turns only leaks.
            let gap = Geared {
                volume: 0.0,
                leak: leak(c),
                drag: 0.0,
                turn: Turn::At(Curve::constant(0.0)),
            };
            let name = format!("{}, past its piston", c.name);
            let link = self.net.link(&name, a, b, Part::Geared(gap));
            self.shown.push(Shown {
                name,
                first: link,
                last: link,
            });
        }
        let load = match s.is_on("over_time") {
            true => c.course(1.0)?,
            false => Curve::constant(s.get("load")),
        };
        self.net.movers.push(Mover {
            name: c.name.to_owned(),
            what: Moves::Rod(Rod {
                rooms,
                areas,
                stroke: s.get("stroke") * M,
                start: s.get("starts") * M,
                mass: s.get("mass"),
                load,
                spring: s.get("spring") / M,
                damping: s.get("damping") / M,
                rub: Rub {
                    moving: s.get("rubs"),
                    resting: s.get("sticks").max(s.get("rubs")),
                    fades: s.get("fades") * M,
                },
            }),
        });
        Ok(())
    }
}
