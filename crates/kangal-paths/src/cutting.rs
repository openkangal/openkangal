// SPDX-License-Identifier: AGPL-3.0-or-later
//! Speeds, forces and tool life (docs/design/tool-paths.md, "Speeds and
//! forces").

use std::f64::consts::PI;

/// How a metal resists: `k = k1 h^-m`, h the thickness of the chip in mm, k in
/// N/mm2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resistance {
    pub k1: f64,
    pub m: f64,
}

/// What is cut: the name of its text, and how it resists. From an open table;
/// that of aluminium is told there for almost pure metal, alloys are higher.
pub const RESISTANCES: [(&str, Resistance); 8] = {
    const fn of(k1: f64, m: f64) -> Resistance {
        Resistance { k1, m }
    }
    [
        ("steel_soft", of(1500.0, 0.25)),
        ("steel_hard", of(1700.0, 0.25)),
        ("steel_low_alloy", of(1700.0, 0.25)),
        ("steel_tool", of(2900.0, 0.25)),
        ("stainless", of(2800.0, 0.21)),
        ("iron_grey", of(1100.0, 0.28)),
        ("aluminium", of(350.0, 0.25)),
        ("titanium", of(1300.0, 0.23)),
    ]
};

/// A cutter at work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub diameter: f64,
    pub teeth: u32,
    /// At the edge, m/min.
    pub speed: f64,
    /// mm.
    pub feed_per_tooth: f64,
    /// How wide and how deep it is in the metal, mm.
    pub wide: f64,
    pub deep: f64,
}

/// What that takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    /// mm3/min.
    pub volume: f64,
    /// The mean thickness of the chip, mm.
    pub chip: f64,
    /// N/mm2.
    pub resistance: f64,
    /// kW.
    pub power: f64,
    /// N m.
    pub moment: f64,
}

/// Turns a minute at the cutting speed `speed`, m/min.
pub fn turns(diameter: f64, speed: f64) -> f64 {
    1000.0 * speed / (PI * diameter)
}

impl Cut {
    pub fn turns(&self) -> f64 {
        turns(self.diameter, self.speed)
    }

    /// mm/min.
    pub fn feed(&self) -> f64 {
        self.turns() * f64::from(self.teeth) * self.feed_per_tooth
    }

    /// `worn`: how much more a worn edge takes, 1 of a sharp one.
    pub fn load(&self, metal: Resistance, worn: f64) -> Load {
        let wide = self.wide.clamp(0.0, self.diameter);
        let volume = wide * self.deep * self.feed();
        let angle = (1.0 - 2.0 * wide / self.diameter).clamp(-1.0, 1.0).acos();
        let chip = match angle > 0.0 {
            true => 2.0 * wide * self.feed_per_tooth / (self.diameter * angle),
            false => 0.0,
        };
        let resistance = match chip > 0.0 {
            true => metal.k1 * chip.powf(-metal.m) * worn,
            false => 0.0,
        };
        let power = volume * resistance / 6e7;
        Load {
            volume,
            chip,
            resistance,
            power,
            moment: 9549.0 * power / self.turns(),
        }
    }
}

/// Minutes an edge lasts at `speed` by `speed * T^n = c`. The shop knows `c` and
/// `n` of its tools; there is no table for them here.
pub fn life(speed: f64, c: f64, n: f64) -> Option<f64> {
    let good = [speed, c, n].iter().all(|v| v.is_finite() && *v > 0.0);
    good.then(|| (c / speed).powf(1.0 / n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cutter_of_10_in_steel_as_worked_out_by_hand() {
        let cut = Cut {
            diameter: 10.0,
            teeth: 3,
            speed: 200.0,
            feed_per_tooth: 0.05,
            wide: 4.0,
            deep: 5.0,
        };
        let close = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 5e-5, "{a} {b}");
        close(cut.turns(), 6366.2);
        close(cut.feed(), 954.93);
        let load = cut.load(RESISTANCES[0].1, 1.0);
        close(load.volume, 19_098.6);
        close(load.chip, 0.029_209);
        close(load.resistance, 3628.37);
        close(load.power, 1.1549);
        close(load.moment, 1.7324);
        close(cut.load(RESISTANCES[0].1, 1.3).power, 1.3 * load.power);
    }

    #[test]
    fn an_edge_lasts_longer_at_a_lower_speed() {
        // 200 = v T^0.25: 16 minutes at 100, one at 200.
        assert!((life(100.0, 200.0, 0.25).unwrap() - 16.0).abs() < 1e-9);
        assert!((life(200.0, 200.0, 0.25).unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(life(100.0, 0.0, 0.25), None);
    }
}
