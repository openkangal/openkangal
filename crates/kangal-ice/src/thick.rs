// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thickness of a layer on a wall that bends.

/// How thick a layer is that holds `sheet` m³ on each m² of a wall with these two curvatures, 1/m,
/// positive where the body bulges: `B + (k1 + k2) B²/2 + k1 k2 B³/3 = sheet`. In a hollow it grows
/// no farther than to where it closes.
pub fn thick(sheet: f64, [k1, k2]: [f64; 2]) -> f64 {
    if sheet <= 0.0 {
        return 0.0;
    }
    let holds = |b: f64| b * (1.0 + b * (0.5 * (k1 + k2) + b * k1 * k2 / 3.0));
    let least = k1.min(k2);
    let closes = if least < 0.0 {
        -1.0 / least
    } else {
        f64::INFINITY
    };
    let mut high = sheet.min(closes);
    while holds(high) < sheet {
        if high >= closes {
            return closes;
        }
        high = (2.0 * high).min(closes);
    }
    let mut low = 0.0;
    for _ in 0..100 {
        let middle = 0.5 * (low + high);
        match holds(middle) < sheet {
            true => low = middle,
            false => high = middle,
        }
    }
    0.5 * (low + high)
}
