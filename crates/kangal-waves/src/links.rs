// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much weaker a radio wave arrives, by simple laws. Losses in dB between
//! two antennas that send evenly everywhere; Hz and metres. Design:
//! `docs/design/waves.md`, "Links".

use crate::vector::{J, NOTHING};
use faer::c64;
use std::f64::consts::{PI, TAU};

/// m/s.
const LIGHT: f64 = 2.997_924_58e8;

/// Where the wave goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Path {
    /// Nothing is in its way (H. T. Friis, 1946).
    Free,
    /// Over flat ground that throws all of it back: straight, and by the
    /// ground. Heights of both antennas, m.
    Ground { heights: [f64; 2] },
    /// The mean over many towns (M. Hata, IEEE Trans. Veh. Technol. 29 (1980)
    /// 317): 150 to 1500 MHz, 1 to 10 km. The antenna of the station 30 to
    /// 200 m high, the other 1 to 10 m.
    Town {
        station: f64,
        other: f64,
        around: Around,
    },
    /// Inside a building, a mean (Recommendation ITU-R P.1238-10): how the
    /// loss grows, dB each time the way gets ten times longer, and that of the
    /// floors between, dB. From 1 m on.
    Inside { grows: f64, floors: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Around {
    LargeTown,
    SmallTown,
    Suburb,
    Open,
}

fn free(frequency: f64, way: f64) -> f64 {
    20.0 * (2.0 * TAU * way * frequency / LIGHT).log10()
}

impl Around {
    fn loss(self, mhz: f64, station: f64, other: f64, km: f64) -> f64 {
        let f = mhz.log10();
        let small = 0.8 + (1.1 * f - 0.7) * other - 1.56 * f;
        let height = match self {
            Around::LargeTown if mhz > 200.0 => 3.2 * (11.75 * other).log10().powi(2) - 4.97,
            Around::LargeTown => 8.29 * (1.54 * other).log10().powi(2) - 1.1,
            _ => small,
        };
        let less = match self {
            Around::LargeTown | Around::SmallTown => 0.0,
            Around::Suburb => 2.0 * (mhz / 28.0).log10().powi(2) + 5.4,
            Around::Open => 4.78 * f * f - 18.33 * f + 40.94,
        };
        let s = station.log10();
        69.55 + 26.16 * f - 13.82 * s - height + (44.9 - 6.55 * s) * km.log10() - less
    }
}

impl Path {
    /// The loss at a frequency over a way, m; `None` where the law was not
    /// made for it.
    pub fn loss(&self, frequency: f64, way: f64) -> Option<f64> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        if !(good(frequency) && good(way)) {
            return None;
        }
        let within = |v: f64, [from, to]: [f64; 2]| v >= from && v <= to;
        match *self {
            Path::Free => (way > LIGHT / frequency).then(|| free(frequency, way)),
            Path::Ground {
                heights: [one, other],
            } => {
                if !(good(one) && good(other)) {
                    return None;
                }
                let k = TAU * frequency / LIGHT;
                let sum: c64 = [(one - other, 1.0), (one + other, -1.0)]
                    .into_iter()
                    .map(|(up, sign)| {
                        let r = way.hypot(up);
                        (J * (-k * r)).exp() * (sign / r)
                    })
                    .fold(NOTHING, |s, v| s + v);
                Some(-20.0 * (LIGHT / frequency / (4.0 * PI) * sum.norm()).log10())
            }
            Path::Town {
                station,
                other,
                around,
            } => {
                let (mhz, km) = (1e-6 * frequency, 1e-3 * way);
                let fits = within(mhz, [150.0, 1500.0])
                    && within(km, [1.0, 10.0])
                    && within(station, [30.0, 200.0])
                    && within(other, [1.0, 10.0]);
                fits.then(|| around.loss(mhz, station, other, km))
            }
            Path::Inside { grows, floors } => {
                let fits = way >= 1.0 && good(grows) && floors >= 0.0;
                let mhz = 1e-6 * frequency;
                fits.then(|| 20.0 * mhz.log10() + grows * way.log10() - 28.0 + floors)
            }
        }
    }

    /// Where two ways over the ground no longer take turns in adding up and
    /// taking away, m: from there on the loss grows by 40 dB for ten times
    /// the way.
    pub fn bend(&self, frequency: f64) -> Option<f64> {
        match *self {
            Path::Ground { heights: [a, b] } => Some(4.0 * a * b * frequency / LIGHT),
            _ => None,
        }
    }
}

/// The field, V/m, at `way` m from an antenna that sends `power` W with a
/// gain (times): effective, not the peak.
pub fn field(power: f64, gain: f64, way: f64) -> f64 {
    (crate::Z0 * power * gain / (4.0 * PI)).sqrt() / way
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn close(value: Option<f64>, wanted: f64) {
        let value = value.unwrap();
        assert!((value - wanted).abs() < 2e-3, "{value} is not {wanted}");
    }

    #[test]
    fn ways_with_and_without_ground() {
        close(Path::Free.loss(2.4e9, 100.0), 80.0520);
        assert_eq!(Path::Free.loss(2.4e9, 0.01), None);
        let ground = Path::Ground {
            heights: [30.0, 2.0],
        };
        close(ground.loss(9e8, 100.0), 65.9952);
        close(ground.loss(9e8, 1000.0), 86.3835);
        close(ground.loss(9e8, 10000.0), 124.4556);
        assert!((ground.bend(9e8).unwrap() - 720.50).abs() < 0.01);
        // 1 W into a half-wave dipole.
        let e = field(1.0, 10f64.powf(0.215), 10.0);
        assert!((e - 0.70155).abs() < 5e-4, "{e}");
    }

    #[test]
    fn towns_and_buildings() {
        let town = |around| Path::Town {
            station: 30.0,
            other: 1.5,
            around,
        };
        for (around, wanted) in [
            (Around::SmallTown, 151.0244),
            (Around::LargeTown, 151.0412),
            (Around::Suburb, 141.0818),
            (Around::Open, 122.5180),
        ] {
            close(town(around).loss(9e8, 5000.0), wanted);
        }
        assert_eq!(town(Around::Open).loss(9e8, 500.0), None);
        assert_eq!(town(Around::Open).loss(2.4e9, 5000.0), None);
        let office = Path::Inside {
            grows: 30.0,
            floors: 14.0,
        };
        close(office.loss(2.4e9, 20.0), 92.6351);
    }
}
