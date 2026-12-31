// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boards against closed forms.

use kangal_boards::*;

fn never() -> bool {
    false
}

const LAMINATE: [f64; 2] = [8e-4, 3e-4];

fn sheet(share: f64) -> Sheet {
    let layer = Layer {
        thickness: 0.07,
        share,
        copper: Copper::Plane,
    };
    Sheet::even(vec![layer; 2], 1.6, LAMINATE).unwrap()
}

fn board(size: [f64; 2], cells: usize, share: f64, parts: Vec<Part>) -> Board {
    Board {
        grid: Grid::over(&Outline::rectangle(size[0], size[1]), cells).unwrap(),
        sheet: sheet(share),
        copper: Vec::new(),
        vias: Vec::new(),
        parts,
    }
}

fn part(middle: [f64; 2], size: [f64; 2], power: f64) -> Part {
    Part {
        name: "U1".into(),
        place: Rect {
            middle,
            size,
            turned: 0.0,
        },
        side: Side::Top,
        power,
        to_board: 10.0,
        to_case: 20.0,
        top: Top::Air,
    }
}

fn film(h: f64) -> Surroundings {
    Surroundings {
        air: Air::Film(h * 1e-6),
        around: 300.0,
        emissivity: 0.0,
    }
}

/// A part over the whole board: no heat goes sideways, and all resistances
/// stand in a row and side by side.
#[test]
fn heat_through_the_board() {
    let side = 40.0;
    let area = side * side;
    let one = part([side / 2.0; 2], [side; 2], 2.0);
    let b = board([side; 2], 20, 1.0, vec![one]);
    let r = cool(&b, &film(50.0), &never).unwrap();
    // The cells of the foils stand in their middles.
    let within = 2.0 * 0.035 / COPPER + 1.46 / LAMINATE[1];
    let down = 10.0 + within / area + 1.0 / (50e-6 * area);
    let up = 20.0 + 1.0 / (50e-6 * area);
    let warmer = 2.0 / (1.0 / down + 1.0 / up);
    let got = r.parts[0].junction - 300.0;
    assert!((got / warmer - 1.0).abs() < 1e-6, "{got} for {warmer}");
    assert!((r.parts[0].into_board - warmer / down).abs() < 1e-6);
    assert!(r.balance.abs() < 1e-9, "{}", r.balance);
    assert_eq!(r.from_board[0], 0.0);

    // Vias through it: beside the insulation there is copper now.
    let mut pierced = b.clone();
    pierced.vias.push(Vias {
        place: Rect {
            middle: [side / 2.0; 2],
            size: [side; 2],
            turned: 0.0,
        },
        count: 400,
        diameter: 0.3,
        plating: 0.025,
        filling: 0.0,
    });
    let cooler = cool(&pierced, &film(50.0), &never).unwrap();
    let copper = 400.0 * std::f64::consts::PI * (0.15f64.powi(2) - 0.125f64.powi(2)) / area;
    // Two steps from foil to foil, each half of the insulation long.
    let way = 0.5 * (0.07 + 1.46);
    let half = 0.035 / COPPER + 0.73 / LAMINATE[1];
    let step = 1.0 / ((1.0 - copper) / half + copper * COPPER / way);
    let down = 10.0 + 2.0 * step / area + 1.0 / (50e-6 * area);
    let warmer = 2.0 / (1.0 / down + 1.0 / up);
    let got = cooler.parts[0].junction - 300.0;
    assert!((got / warmer - 1.0).abs() < 1e-6, "{got} for {warmer}");
}

/// A long strip heated at its end is a fin: tanh(m l).
#[test]
fn heat_along_the_board() {
    let (long, wide) = (100.0, 5.0);
    let end = part([0.25, wide / 2.0], [0.5, wide], 0.4);
    let mut b = board([long, wide], 200, 0.6, vec![end]);
    // Nothing leaves through its top.
    b.parts[0].top = Top::Sink {
        filler: 0.0,
        sink: 1e12,
    };
    let h = 20e-6;
    let r = cool(&b, &film(20.0), &never).unwrap();
    let [along, _] = b.sheet.as_one();
    let conducts = along * 1.6 * wide;
    let m = (2.0 * h * wide / conducts).sqrt();
    let warmer = 0.4 / (conducts * m * (m * long).tanh());
    // The mean of both foils: the heat comes into the upper one alone.
    let first = b.grid.number([0, 5]);
    let got = 0.5 * (r.top[first] + r.bottom[first]) - 300.0;
    assert!((got / warmer - 1.0).abs() < 0.025, "{got} for {warmer}");
    assert!(r.balance.abs() < 1e-6);
    // At the far end what the fin says there.
    let last = r.top[b.grid.number([199, 1])] - 300.0;
    let want = warmer / (m * long).cosh();
    assert!((last / want - 1.0).abs() < 0.03, "{last} for {want}");
}

#[test]
fn still_air_and_radiation_settle() {
    let hot = part([50.0, 40.0], [15.0, 15.0], 3.0);
    let mut cool_one = part([80.0, 20.0], [6.0, 6.0], 0.1);
    cool_one.side = Side::Bottom;
    let b = board([100.0, 80.0], 60, 0.5, vec![hot, cool_one]);
    let mut around = Surroundings {
        air: Air::Upright { height: 80.0 },
        around: 298.15,
        emissivity: 0.9,
    };
    let r = cool(&b, &around, &never).unwrap();
    assert!(r.balance.abs() < 1e-3, "{}", r.balance);
    assert!(r.parts[0].junction > r.parts[1].junction);
    // Warmest under the hot part, on both sides.
    let under = b.grid.under(&b.parts[0].place)[0];
    let coolest = r.top[0];
    assert!(r.top[under] > coolest + 5.0 && r.bottom[under] > coolest + 5.0);
    let warm = r.parts[0].junction;
    around.emissivity = 0.0;
    assert!(cool(&b, &around, &never).unwrap().parts[0].junction > warm + 3.0);
    // More copper where the heat is, a lower junction.
    let mut more = b.clone();
    more.copper.push(CopperArea {
        place: Rect {
            middle: [50.0, 40.0],
            size: [60.0, 60.0],
            turned: 0.0,
        },
        layer: 0,
        share: 1.0,
    });
    around.emissivity = 0.9;
    assert!(cool(&more, &around, &never).unwrap().parts[0].junction < warm);
}

#[test]
fn a_cold_wall_and_a_sink_take_the_heat() {
    let mut p = part([20.0, 20.0], [10.0, 10.0], 5.0);
    p.top = Top::Wall {
        filler: 2.0,
        at: 310.0,
    };
    let b = board([40.0, 40.0], 20, 0.5, vec![p]);
    // A board without air: all goes into the wall.
    let r = cool(&b, &film(0.0), &never).unwrap();
    assert!((r.parts[0].junction - (310.0 + 5.0 * 22.0)).abs() < 1e-4);
    let mut sink = b.clone();
    sink.parts[0].top = Top::Sink {
        filler: 1.0,
        sink: 9.0,
    };
    let r = cool(&sink, &film(0.0), &never).unwrap();
    assert!((r.parts[0].junction - (300.0 + 5.0 * 30.0)).abs() < 1e-4);
    // A bare part without air has no way out.
    let mut none = b.clone();
    none.parts[0].top = Top::Air;
    assert_eq!(cool(&none, &film(0.0), &never), Err(BoardError::NoWayOut));
    none.parts[0].place.middle = [90.0, 20.0];
    assert!(matches!(
        cool(&none, &film(5.0), &never),
        Err(BoardError::BadValue(_))
    ));
}
