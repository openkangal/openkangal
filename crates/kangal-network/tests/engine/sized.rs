// SPDX-License-Identifier: AGPL-3.0-or-later
//! An engine made from what is known of its largest point, with wheels sized
//! for it.

use kangal_network::map::{CompressorMap, MadeAt, Point, SpeedLine, TurbineMap};
use kangal_network::part::{CompressorPart, Heater, Passage, Restriction, TurbinePart, Warmth};
use kangal_network::{Curve, Gas, Network, Part, Shaft, Substance, Turn};
use kangal_turbo::offdesign::{compressor_map, turbine_map, Compressor, MapPoint, Turbine};
use kangal_turbo::sizing::{axial_turbine, compressor, Gas as Even, Total};
use std::f64::consts::PI;

/// The standard air makers and the article count with.
pub const ROOM: Total = Total {
    t: 288.15,
    p: 101_325.0,
};

/// The part of the pressure the burner leaves at the largest point.
pub const BURNER: f64 = 0.96;
/// The part of the power of the turbine its bearings take there.
const BEARINGS: f64 = 0.03;

/// Where a temperature was measured, °C.
#[derive(Clone, Copy, Debug)]
pub enum Hot {
    Before(f64),
    Behind(f64),
}

/// The largest point of an engine.
#[derive(Clone, Copy, Debug)]
pub struct Rated {
    /// Turns a minute.
    pub rpm: f64,
    /// kg/s.
    pub air: f64,
    /// Of the compressor.
    pub ratio: f64,
    pub hot: Hot,
}

impl Rated {
    /// Before the turbine that works `work`, J/kg, in °C.
    fn before(&self, work: f64) -> f64 {
        match self.hot {
            Hot::Before(t) => t,
            Hot::Behind(t) => t + work / Even::COMBUSTION.cp,
        }
    }

    /// About the fuel it burns, kg/s.
    pub fn fuel(&self) -> f64 {
        // Pressed with 0.8.
        let work = 1005.0 * ROOM.t * (self.ratio.powf(2.0 / 7.0) - 1.0) / 0.8;
        let warmer = self.before(work) + 273.15 - ROOM.t - work / 1005.0;
        self.air * 1120.0 * warmer / (43e6 * 0.95)
    }
}

fn lines<'a>(all: impl Iterator<Item = (f64, &'a [MapPoint])>) -> Vec<SpeedLine> {
    let point = |p: &MapPoint| Point {
        flow: p.flow,
        ratio: p.ratio,
        efficiency: p.efficiency,
    };
    all.map(|(speed, points)| SpeedLine {
        speed,
        points: points.iter().map(point).collect(),
    })
    .collect()
}

fn made(gas: &Even, at: Total) -> MadeAt {
    MadeAt {
        p: at.p,
        t: at.t,
        cp: gas.cp,
        gamma: gas.gamma,
    }
}

/// The engine sized for its largest point. The shaft is its first one; the
/// links are compressor, burner, turbine and nozzle.
pub fn engine(rated: &Rated) -> Network {
    let (air, hot) = (Even::AIR, Even::COMBUSTION);
    let wanted = compressor::Duty {
        gas: air,
        inlet: ROOM,
        mass_flow: rated.air,
        pressure_ratio: rated.ratio,
        speed: Some(rated.rpm * PI / 30.0),
        diameter: None,
    };
    let choice = compressor::Choice::default();
    let wheel = compressor::design(&wanted, &choice).unwrap();
    let shape = Compressor::of_sized(&wheel, &choice, &wanted);
    // What its map says of its point; the sizing is an estimate next to it.
    let point = shape.at(&air, ROOM, rated.air, wheel.speed).unwrap();
    let gained = air.cp * ROOM.t * (point.ratio.powf(air.exponent()) - 1.0);
    let taken = gained / point.efficiency;
    let speeds = |parts: &[f64]| -> Vec<f64> { parts.iter().map(|p| p * wheel.speed).collect() };
    let slow_to_fast = [0.15, 0.3, 0.45, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
    let map = compressor_map(&shape, &air, ROOM, &speeds(&slow_to_fast), 12);
    let map = lines(map.iter().map(|l| (l.speed, &l.points[..])));
    let map = CompressorMap::new(map, made(&air, ROOM)).unwrap();

    // The turbine drives the compressor and the bearings.
    let burnt = rated.fuel();
    let flow = rated.air + burnt;
    let work = taken * rated.air / (1.0 - BEARINGS) / flow;
    let pressed = point.ratio * ROOM.p;
    let before = Total {
        t: rated.before(work) + 273.15,
        p: BURNER * pressed,
    };
    let duty = axial_turbine::Duty {
        gas: hot,
        inlet: before,
        mass_flow: flow,
        work,
        speed: wheel.speed,
        tip_diameter: None,
    };
    let choice = axial_turbine::Choice::default();
    let stage = axial_turbine::design(&duty, &choice).unwrap();
    let shape = Turbine::of_axial(&stage, choice.clearance, &hot, before, flow).unwrap();
    let parts = [0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 1.0, 1.15];
    let turbine = turbine_map(&shape, &hot, before, &speeds(&parts), 3.5, 25);
    let turbine = lines(turbine.iter().map(|l| (l.speed, &l.points[..])));
    let turbine = TurbineMap::new(turbine, made(&hot, before))
        .unwrap()
        .thinner_loses(0.25);

    let mut net = Network::new(Substance::Gas(Gas::AIR));
    net.ambient = ROOM.p;
    let inlet = net.open_end("inlet", ROOM.p, ROOM.t);
    let [behind, fire, spent] = ["pressed", "fire", "spent"].map(|n| net.joint(n));
    let open = net.open_end("open", ROOM.p, ROOM.t);
    let on = || Turn::Shaft {
        shaft: 0,
        ratio: 1.0,
    };
    net.shafts.push(Shaft {
        name: "shaft".into(),
        inertia: 1e-5,
        start: wheel.speed,
        held: None,
        // The drag of oiled bearings grows with the speed, the power of the
        // wheels much faster: at less speed they take a larger part.
        friction: [0.0, BEARINGS * flow * work / wheel.speed.powi(2)],
        passed: 1.0,
    });
    let part = Part::Compressor(CompressorPart { map, turn: on() });
    net.link("compressor", inlet, behind, part);
    let mut liner = Passage::fitting(0.06, 1.0);
    let warm = ROOM.t + taken / air.cp;
    let dynamic = 0.5 * (rated.air / liner.area).powi(2) * 287.05 * warm / pressed;
    liner.loss = (1.0 - BURNER) * pressed / dynamic;
    let burner = Heater {
        passage: liner,
        warmth: Warmth::Fuel {
            flow: Curve::constant(burnt),
            value: 43e6,
            burnt: 0.95,
            leaves: None,
        },
        control: None,
    };
    net.link("burner", behind, fire, Part::Heater(burner));
    let part = TurbinePart {
        map: turbine,
        turn: on(),
    };
    net.link("turbine", fire, spent, Part::Turbine(part));
    // The nozzle that lets the largest point through.
    let end = stage.outlet_total;
    let ratio = ROOM.p / end.p;
    let c = (2.0 * hot.cp * end.t * (1.0 - ratio.powf(hot.exponent()))).sqrt();
    let rho = ROOM.p / (hot.r() * (end.t - c * c / (2.0 * hot.cp)));
    let nozzle = Restriction {
        jet: 0.94,
        ..Restriction::hole(flow / (rho * c))
    };
    net.link("nozzle", spent, open, Part::Restriction(nozzle));
    net
}
