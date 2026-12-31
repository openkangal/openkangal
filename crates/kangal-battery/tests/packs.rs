// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells and packs against answers known in closed form.

use kangal_battery::{
    fit, library, run, Cell, Cooling, Curve, Draw, End, Feed, Lag, Load, Map, Outcome, Pack, Start,
    Stream, Unlike, Wiring, HOUR,
};

const ROOM: f64 = 298.15;
const START: Start = Start {
    charge: 1.0,
    kelvin: ROOM,
};

/// 2 Ah, 3 V to 4 V in a straight line, 20 mohm and 10 mohm after 30 s.
fn simple() -> Cell {
    Cell {
        name: "simple".into(),
        capacity: 2.0,
        open: Curve::new(vec![[0.0, 3.0], [1.0, 4.0]]).unwrap(),
        entropy: Curve::constant(0.0),
        series: Map::constant(0.02),
        lags: vec![Lag {
            resistance: Map::constant(0.01),
            time: Map::constant(30.0),
        }],
        heat_capacity: 50.0,
        inside: 0.0,
        lowest: 2.5,
        highest: 4.3,
        most_current: None,
        hottest: 350.0,
        measured: None,
    }
}

fn ran(pack: &Pack, load: &Load, cooling: &Cooling) -> Outcome {
    let out = run(pack, load, cooling, START, 100, &|| false).unwrap();
    assert!(out.balance.abs() < 2e-3, "energy off by {}", out.balance);
    assert!(
        out.heat_balance.abs() < 1e-6,
        "heat off by {}",
        out.heat_balance
    );
    out
}

fn alone(cell: Cell) -> Pack {
    Pack::even(cell, 1, 1, Wiring::default())
}

const NOTHING: fn(usize) -> Cooling = |n| Cooling::even(n, 0.0, ROOM);

#[test]
fn a_pulse_and_the_rest_after_it() {
    let load = Load {
        draw: Draw::Current,
        points: vec![[0.0, 10.0], [60.0, 10.0], [60.0, 0.0], [100.0, 0.0]],
        again: false,
        longest: 100.0,
    };
    let out = ran(&alone(simple()), &load, &NOTHING(1));
    let volt = |t: f64| {
        let own = out.moments.iter().find(|m| (m.time - t).abs() < 1e-9);
        own.unwrap_or_else(|| panic!("no moment at {t}")).voltage
    };
    let gone = 10.0 * 60.0 / (2.0 * HOUR);
    let slow = 0.1 * (1.0 - (-2.0f64).exp());
    assert!((volt(0.0) - (4.0 - 0.2)).abs() < 1e-9);
    assert!((volt(60.0) - (4.0 - gone - 0.2 - slow)).abs() < 1e-9);
    let rest = slow * (-40.0f64 / 30.0).exp();
    assert!((volt(100.0) - (4.0 - gone - rest)).abs() < 1e-9);
    assert_eq!(out.end, End::Time);
}

/// The voltage falls in a straight line until 2.5 V is not reached: the cell
/// is empty after an hour at 2 A, and at 40 A it stops at the voltage.
#[test]
fn a_constant_current_until_the_end() {
    let hour = Load::constant(Draw::Current, 2.0, 1e5);
    let out = ran(&alone(simple()), &hour, &NOTHING(1));
    assert_eq!(out.end, End::Empty(0));
    assert!((out.time() - HOUR).abs() < 0.05, "{}", out.time());
    // The area under U - I R, with the lagging part of the first minutes.
    let energy = 2.0 * (3.5 - 0.06) * HOUR + 2.0 * 0.02 * 30.0;
    assert!((out.energy / energy - 1.0).abs() < 1e-5, "{}", out.energy);
    // 40 A: 4 - s - 0.8 - 0.4 (1 - e^(-t/30)) = 2.5 at s = t / 180.
    let fast = Load::constant(Draw::Current, 40.0, 1e5);
    let out = ran(&alone(simple()), &fast, &NOTHING(1));
    let off = |t: f64| 0.7 - t / 180.0 - 0.4 * (1.0 - (-t / 30.0f64).exp());
    let (mut low, mut high) = (0.0, 180.0);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if off(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    assert_eq!(out.end, End::Lowest(0));
    assert!((out.time() - low).abs() < 0.05, "{} {low}", out.time());
}

#[test]
fn a_constant_power_and_one_that_is_too_much() {
    let out = ran(
        &alone(simple()),
        &Load::constant(Draw::Power, 20.0, 600.0),
        &NOTHING(1),
    );
    for m in &out.moments[1..] {
        assert!((m.current * m.voltage - 20.0).abs() < 0.02, "{}", m.voltage);
    }
    assert!((out.energy - 20.0 * 600.0).abs() < 12.0, "{}", out.energy);
    // At most U² / 4R = 200 W at once.
    let mut strong = simple();
    strong.lowest = 0.1;
    let out = ran(
        &alone(strong),
        &Load::constant(Draw::Power, 210.0, 600.0),
        &NOTHING(1),
    );
    assert_eq!((out.end, out.time()), (End::TooWeak, 0.0));
}

/// Two cells without lagging parts, one with twice the resistance: at first
/// the currents go by the resistances. Far into the discharge both fall at
/// one speed, so the currents become equal, with a difference of charge that
/// makes up for the resistances.
#[test]
fn unlike_cells_beside_each_other() {
    let cell = Cell {
        lags: Vec::new(),
        ..simple()
    };
    let mut pack = Pack::even(cell, 2, 1, Wiring::default());
    pack.cells[1].resistance = 2.0;
    let out = ran(
        &pack,
        &Load::constant(Draw::Current, 6.0, 1200.0),
        &NOTHING(2),
    );
    let at = |time: f64| {
        // d(i1 - i2)/dt from U1 - 0.02 i1 = U2 - 0.04 i2, slope 1 V per 2 Ah.
        let end = 3.0;
        let rate = 2.0 / (2.0 * HOUR) / 0.06;
        end + (4.0 - end) * (-rate * time).exp()
    };
    for m in &out.moments[1..] {
        let own = m.cells[0][1];
        assert!(
            (own - at(m.time)).abs() < 0.01,
            "{} s: {own} {}",
            m.time,
            at(m.time)
        );
        assert!((own + m.cells[1][1] - 6.0).abs() < 1e-9);
    }
    // Half the capacity takes a third of the current in the end.
    let mut pack = Pack::even(simple(), 2, 1, Wiring::default());
    pack.cells[1].capacity = 0.5;
    let out = ran(
        &pack,
        &Load::constant(Draw::Current, 3.0, 2400.0),
        &NOTHING(2),
    );
    let last = out.moments.last().unwrap();
    assert!((last.cells[0][1] / last.cells[1][1] - 2.0).abs() < 0.02);
}

#[test]
fn joints_rails_and_links_cost_voltage() {
    let wiring = Wiring {
        joint: 1e-3,
        rail: 0.0,
        link: 5e-4,
        feed: Feed::OneEnd,
    };
    let load = Load::constant(Draw::Current, 12.0, 60.0);
    let out = ran(&Pack::even(simple(), 3, 4, wiring), &load, &NOTHING(12));
    let bare = ran(
        &Pack::even(simple(), 3, 4, Wiring::default()),
        &load,
        &NOTHING(12),
    );
    let [a, b] = [&out, &bare].map(|o| o.moments.last().unwrap().voltage);
    // Four rows with a joint at 4 A, three links at 12 A.
    let less = 4.0 * 4.0 * 1e-3 + 3.0 * 12.0 * 5e-4;
    assert!((b - a - less).abs() < 1e-9);
    assert!((out.in_wiring - 60.0 * (12.0 * 16.0 * 1e-3 + 3.0 * 144.0 * 5e-4)).abs() < 1e-6);
    // With rails the cells near the end the current leaves at give more.
    for feed in [Feed::OneEnd, Feed::BothEnds] {
        let wiring = Wiring {
            rail: 5e-4,
            feed,
            ..wiring
        };
        let out = ran(&Pack::even(simple(), 5, 2, wiring), &load, &NOTHING(10));
        let first = &out.moments[0].cells;
        assert!(first[0][1] > first[2][1]);
    }
}

/// One temperature with a film: `Q / g (1 - e^(-g t / C))`.
#[test]
fn a_cell_warms_up_as_one_lump() {
    let mut cell = Cell {
        open: Curve::new(vec![[0.0, 3.7], [1.0, 3.7]]).unwrap(),
        lags: Vec::new(),
        ..simple()
    };
    let load = Load::constant(Draw::Current, 5.0, 1200.0);
    let made = 25.0 * 0.02;
    let rise = |g: f64| made / g * (1.0 - (-g * 1200.0f64 / 50.0).exp());
    let cooling = Cooling::even(1, 0.05, ROOM);
    let out = ran(&alone(cell.clone()), &load, &cooling);
    assert!((out.warmest().1 - ROOM - rise(0.05)).abs() < 0.002);
    // With an inner resistance both stand behind each other.
    cell.inside = 4.0;
    let out = ran(&alone(cell.clone()), &load, &cooling);
    let g = 1.0 / 24.0;
    assert!((out.warmest().1 - ROOM - rise(g)).abs() < 0.002);
    let surface = ROOM + rise(g) * (1.0 - 4.0 * g);
    assert!((out.warmest_surface - surface).abs() < 0.02);
    // The entropy: I T dU/dT more.
    cell.entropy = Curve::constant(-1e-4);
    let out = ran(
        &alone(cell),
        &Load {
            longest: 1.0,
            ..load
        },
        &NOTHING(1),
    );
    assert!((out.cells[0].heat - (made + 5.0 * ROOM * 1e-4)).abs() < 1e-4);
}

/// A stream along the cells in a steady state: each warms it by its heat.
#[test]
fn a_stream_gets_warmer_from_cell_to_cell() {
    let cell = Cell {
        open: Curve::new(vec![[0.0, 3.7], [1.0, 3.7]]).unwrap(),
        lags: Vec::new(),
        heat_capacity: 1.0,
        ..simple()
    };
    let cooling = Cooling {
        streams: vec![Stream {
            cells: vec![2, 1, 0],
            carries: Some(0.5),
        }],
        ..Cooling::even(3, 0.2, ROOM)
    };
    let pack = Pack::even(cell, 1, 3, Wiring::default());
    let out = ran(&pack, &Load::constant(Draw::Current, 5.0, 600.0), &cooling);
    let last = &out.moments.last().unwrap().cells;
    let own = 0.5 / (0.5 * (1.0 - (-0.4f64).exp()));
    for (place, c) in [2, 1, 0].into_iter().enumerate() {
        let wanted = ROOM + place as f64 * 0.5 / 0.5 + own;
        assert!(
            (last[c][3] - wanted).abs() < 1e-3,
            "{} {wanted}",
            last[c][3]
        );
    }
    // Two cells that touch, one of them cooled.
    let cooling = Cooling {
        to_coolant: vec![0.2, 0.0],
        between: vec![(0, 1, 0.1)],
        ..Cooling::even(2, 0.2, ROOM)
    };
    let cell = Cell {
        heat_capacity: 1.0,
        ..pack.cell
    };
    let pair = Pack::even(cell, 1, 2, Wiring::default());
    let out = ran(&pair, &Load::constant(Draw::Current, 5.0, 600.0), &cooling);
    let last = &out.moments.last().unwrap().cells;
    assert!((last[0][3] - ROOM - 1.0 / 0.2).abs() < 1e-3);
    assert!((last[1][3] - last[0][3] - 0.5 / 0.1).abs() < 1e-3);
}

/// Batteries 10 (2024) 248, table 2: what the 18650 cell gave at 25 °C from
/// full to 2.5 V.
#[test]
fn the_18650_cell_gives_what_was_measured() {
    let known = library::known("power_18650").unwrap();
    for (rate, measured) in [(0.5, 2.747), (1.0, 2.685), (3.0, 2.620), (5.0, 2.606)] {
        let load = Load::constant(Draw::Current, rate * 2.8, 1e5);
        // A cell in still air.
        let cooling = Cooling::even(1, 0.15, ROOM);
        let out = ran(&alone(known.cell.clone()), &load, &cooling);
        println!(
            "{rate} C: {:.3} Ah, {measured} measured, {:.1} K warmer",
            out.given,
            out.warmest().1 - ROOM
        );
        // Its open voltage is that of another cell and nothing in it gets
        // slow near the end: it gives some percent too much, and says so.
        let over = out.given / measured - 1.0;
        assert!((0.0..0.08).contains(&over), "{rate} C: {over}");
    }
}

#[test]
fn a_measured_discharge_gives_the_constants_back() {
    let cell = simple();
    let mut points = Vec::new();
    // Ten times 300 s at 2 A and 120 s at rest.
    let mut at = 0.0;
    for _ in 0..10 {
        points.extend([
            [at, 2.0],
            [at + 300.0, 2.0],
            [at + 300.0, 0.0],
            [at + 420.0, 0.0],
        ]);
        at += 420.0;
    }
    let load = Load {
        draw: Draw::Current,
        points,
        again: false,
        longest: at,
    };
    let out = run(
        &alone(cell.clone()),
        &load,
        &NOTHING(1),
        START,
        5000,
        &|| false,
    )
    .unwrap();
    // The current of a step stands at its end; a jump needs both sides.
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut last = 0.0;
    for m in &out.moments {
        if m.current != last && last_time(&points).is_some() {
            let t = last_time(&points).unwrap();
            let jump = points[points.len() - 1][2] - (m.current - last) * 0.02;
            points.push([t, m.current, jump]);
        }
        points.push([m.time, m.current, m.voltage]);
        last = m.current;
    }
    let measured = fit::Discharge {
        points,
        charge: 1.0,
        kelvin: ROOM,
    };
    let found = fit::fit(&cell, &measured).unwrap();
    assert!((found.series / 0.02 - 1.0).abs() < 0.01, "{}", found.series);
    assert!((found.slow / 0.01 - 1.0).abs() < 0.03, "{}", found.slow);
    assert!((found.time / 30.0 - 1.0).abs() < 0.05, "{}", found.time);
    assert!(found.mean_off < 1e-4);
    assert!((found.cell.open.at(0.5) - 3.5).abs() < 1e-3);
    // One current all the time says nothing of the resistance.
    let even = fit::Discharge {
        points: (0..50)
            .map(|k| {
                let t = 60.0 * f64::from(k);
                [t, 2.0, 4.0 - t / HOUR - 0.06]
            })
            .collect(),
        ..measured
    };
    let why = fit::fit(&cell, &even).unwrap_err().to_string();
    assert!(why.contains("pulses"), "{why}");
}

fn last_time(points: &[[f64; 3]]) -> Option<f64> {
    points.last().map(|p| p[0])
}

#[test]
fn what_cannot_be_is_refused() {
    let load = Load::constant(Draw::Current, 1.0, 10.0);
    let tried = |pack: &Pack, load: &Load| {
        run(pack, load, &NOTHING(pack.cells.len()), START, 10, &|| false).map(|_| ())
    };
    let mut odd = Pack::even(simple(), 2, 2, Wiring::default());
    odd.cells.pop();
    assert!(tried(&odd, &load)
        .unwrap_err()
        .to_string()
        .contains("whole rows"));
    let mut dead = alone(simple());
    dead.cells[0] = Unlike {
        capacity: 0.0,
        resistance: 1.0,
    };
    assert!(tried(&dead, &load).is_err());
    let late = Load {
        points: vec![[5.0, 1.0]],
        ..load.clone()
    };
    assert!(tried(&alone(simple()), &late).is_err());
    let lost = Load {
        points: vec![[0.0, f64::NAN]],
        ..load
    };
    assert!(tried(&alone(simple()), &lost).is_err());
}
