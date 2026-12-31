// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells that get too hot, against the oven tests of the open literature.

use kangal_battery::runaway::{heat, stops_at, Contents, Fate, Group, Heating, Path};

const ZERO: f64 = 273.15;

/// An 18650 cell with 18 mm and 65 mm in an oven: 7.17 W/(m² K) and an
/// emissivity of 0.8.
fn oven_cell() -> Group {
    let (d, l) = (0.018f64, 0.065f64);
    let area = std::f64::consts::PI * d * (l + 0.5 * d);
    let volume = std::f64::consts::PI / 4.0 * d * d * l;
    Group {
        count: 1,
        contents: Contents::MEASURED,
        heat_capacity: volume * 2580.0 * 830.0,
        inside: 0.0,
        paths: Vec::new(),
        film: 7.17 * area,
        radiates: 0.8 * area,
    }
}

fn in_oven(celsius: f64) -> Fate {
    let temperatures = [ZERO + 28.0, ZERO + celsius];
    let told = heat(
        &oven_cell(),
        Heating::Oven,
        temperatures,
        7200.0,
        50,
        &|| false,
    )
    .unwrap();
    assert!(told.balance.abs() < 1e-9, "heat off by {}", told.balance);
    let f = told.fates[0];
    println!(
        "{celsius} °C: runs away {:?} min, hottest {:.0} °C at {:.0} min",
        f.ran_away.map(|t| t / 60.0),
        f.hottest - ZERO,
        f.at / 60.0
    );
    f
}

/// Measured (doi 10.1149/1945-7111/acf4c1 and J. Electrochem. Soc. 162 (2015) A2163):
/// at 155 °C it runs away after 51 minutes, at 145 °C it gets a little
/// warmer than the oven and cools again. The model tells the two apart but
/// runs away sooner, after 33 to 34 minutes: it leaves out the electrolyte
/// that boils off before and takes heat with it. That is the careful side,
/// and the study says so.
#[test]
fn the_oven_tests() {
    let hot = in_oven(155.0);
    let at = hot.ran_away.expect("it runs away at 155 °C") / 60.0;
    assert!((30.0..51.0).contains(&at), "after {at} min");
    let mild = in_oven(145.0);
    assert_eq!(mild.ran_away, None);
    assert!((ZERO + 145.0..ZERO + 170.0).contains(&mild.hottest));
}

/// Without reactions in the way: `(T - oven) = (28 °C - oven) e^(-g t / C)`.
#[test]
fn warming_up_without_reactions() {
    let mut g = oven_cell();
    g.contents.heats = 1e-9;
    g.radiates = 0.0;
    let told = heat(&g, Heating::Oven, [300.0, 350.0], 600.0, 10, &|| false).unwrap();
    let end = told.moments.last().unwrap().1[0];
    let own = 350.0 - 50.0 * (-g.film * 600.0 / g.heat_capacity).exp();
    assert!((end - own).abs() < 0.05, "{end} {own}");
}

fn row(count: usize, conducts: f64) -> Group {
    let path = |a: usize| Path {
        cells: [a, a + 1],
        conducts,
        radiates: 0.0,
    };
    Group {
        count,
        paths: (0..count - 1).map(path).collect(),
        ..oven_cell()
    }
}

#[test]
fn it_goes_from_cell_to_cell_unless_little_passes() {
    let one = Heating::One {
        cell: 0,
        power: 30.0,
    };
    let room = [ZERO + 25.0; 2];
    let mut close = row(4, 0.5);
    close.contents = close.contents.with_heat(37_000.0);
    let told = heat(&close, one, room, 7200.0, 50, &|| false).unwrap();
    assert_eq!(told.ran_away(), 4);
    assert!(told.spreads(one) && told.balance.abs() < 1e-9);
    let times: Vec<f64> = told.fates.iter().map(|f| f.ran_away.unwrap()).collect();
    assert!(times.windows(2).all(|w| w[0] < w[1]), "{times:?}");
    // The first cell heats itself fast for a moment long before it runs
    // away; the heater must not stop then.
    assert!(told.fates.iter().all(|f| f.hottest > ZERO + 800.0));
    let far = Group {
        paths: row(4, 0.005).paths,
        ..close.clone()
    };
    let told = heat(&far, one, room, 7200.0, 50, &|| false).unwrap();
    assert_eq!(told.ran_away(), 1);
    assert!(!told.spreads(one));
    // Between the two lies the number that is looked for.
    let times = stops_at(&close, one, room, 7200.0, &|| false)
        .unwrap()
        .unwrap();
    assert!((0.01..1.0).contains(&times), "{times}");
    assert_eq!(
        stops_at(&far, one, room, 7200.0, &|| false).unwrap(),
        Some(1.0)
    );
}

#[test]
fn a_cell_that_is_not_there_is_refused() {
    let one = Heating::One {
        cell: 7,
        power: 30.0,
    };
    assert!(heat(&oven_cell(), one, [300.0; 2], 10.0, 5, &|| false).is_err());
    let mut empty = oven_cell();
    empty.contents.carbon = 0.0;
    assert!(heat(&empty, Heating::Oven, [300.0; 2], 10.0, 5, &|| false).is_err());
}
