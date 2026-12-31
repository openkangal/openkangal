// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rising series of lengths parts are kept in stock in, and how far each
//! screw goes along them.

use super::stock::Stock;
use crate::family::Lengths;

/// Of screws and studs.
const SCREWS: &[f64] = &[
    2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0,
    55.0, 60.0, 65.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 180.0,
    200.0, 220.0, 240.0, 260.0, 280.0, 300.0, 320.0, 340.0, 360.0, 380.0, 400.0, 420.0, 440.0,
    460.0, 480.0, 500.0,
];

/// Those of `series` within the range of a size.
fn within(series: &[f64], [least, most]: [f64; 2]) -> Lengths {
    let inside = |l: &f64| (least..=most).contains(l);
    let usual: Vec<f64> = series.iter().copied().filter(inside).collect();
    Lengths {
        // The caller of an empty one fills it.
        start: usual.get(usual.len() / 2).copied().unwrap_or(least),
        usual,
        least,
        most,
    }
}

/// `range` is that of the standard; `stock`, by size, what is sold beyond it
/// under the older standard. The length taken first is one of the standard.
pub fn of_screw(range: [f64; 2], stock: &[Stock], size: &str) -> Lengths {
    let sold = stock.iter().find(|(name, _)| *name == size);
    let sold = sold.map_or(range, |(_, sold)| *sold);
    let wide = [range[0].min(sold[0]), range[1].max(sold[1])];
    Lengths {
        start: within(SCREWS, range).start,
        ..within(SCREWS, wide)
    }
}

/// Of stand-offs and sleeves.
const SPACERS: &[f64] = &[
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 18.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0,
    50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0,
];

pub fn of_spacer(range: [f64; 2], start: f64) -> Lengths {
    Lengths {
        start,
        ..within(SPACERS, range)
    }
}

/// Of a part made in these lengths, any between them for the asking.
pub fn listed(usual: &[f64]) -> Lengths {
    let [least, most] = [usual.first(), usual.last()].map(|l| l.copied().unwrap_or(1.0));
    Lengths {
        usual: usual.to_vec(),
        start: usual.get(usual.len() / 2).copied().unwrap_or(least),
        least,
        most,
    }
}

/// Of pins.
const PINS: &[f64] = &[
    3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0,
    32.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0,
    120.0, 140.0, 160.0, 180.0, 200.0,
];

/// Of split pins.
const SPLIT_PINS: &[f64] = &[
    5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 25.0, 28.0, 32.0, 36.0, 40.0, 45.0,
    50.0, 56.0, 63.0, 71.0, 80.0, 90.0, 100.0, 112.0, 125.0, 140.0, 160.0, 180.0, 200.0, 224.0,
    250.0,
];

/// Of keys.
const KEYS: &[f64] = &[
    6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 25.0, 28.0, 32.0, 36.0, 40.0, 45.0, 50.0,
    56.0, 63.0, 70.0, 80.0, 90.0, 100.0, 110.0, 125.0, 140.0, 160.0, 180.0, 200.0, 220.0, 250.0,
    280.0, 315.0, 355.0, 400.0,
];

pub fn of_pin(range: [f64; 2]) -> Lengths {
    within(PINS, range)
}

pub fn of_split_pin(range: [f64; 2]) -> Lengths {
    within(SPLIT_PINS, range)
}

pub fn of_key(range: [f64; 2]) -> Lengths {
    within(KEYS, range)
}

/// Inner diameters of O-rings.
const RINGS: &[f64] = &[
    2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 24.0, 25.0, 28.0,
    30.0, 32.0, 35.0, 38.0, 40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0,
    100.0, 110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 180.0, 200.0, 220.0, 240.0, 250.0, 280.0,
    300.0, 320.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0,
];

/// Of springs, from wound close to wound wide.
const SPRINGS: &[f64] = &[
    5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 120.0, 160.0,
    200.0, 250.0, 300.0, 400.0, 500.0, 600.0, 800.0, 1000.0,
];

/// The middle of the range where it holds none of the series.
pub fn of_spring(range: [f64; 2]) -> Lengths {
    let mut found = within(SPRINGS, range);
    if found.usual.is_empty() {
        found.start = 0.5 * (range[0] + range[1]);
        found.usual.push(found.start);
    }
    found
}

pub fn of_ring(range: [f64; 2]) -> Lengths {
    within(RINGS, range)
}
