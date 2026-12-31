// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the sun stands and how strong it is under a clear sky.
//!
//! Its place: US Naval Observatory, "Computing approximate solar coordinates", good to about
//! 1/60 degree; how the light bends near the horizon is left out. Its strength: the beam by the
//! air it passes, and all on flat ground by B. Haurwitz, both from M. Reno, C. Hansen and
//! J. Stein, "Global horizontal irradiance clear sky models", SAND2012-2389. A clear sky is a
//! mean of places: it may be 10 % off.

use super::case::SunOn;
use glam::DVec3;

/// A place and a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunPlace {
    /// Degrees, north and east positive.
    pub latitude: f64,
    pub longitude: f64,
    /// Year, month and day by the clock there.
    pub day: [i32; 3],
    /// Hours by the clock there, and how far it is ahead of that of Greenwich.
    pub hour: f64,
    pub zone: f64,
    /// Above the sea, km.
    pub height: f64,
}

/// How it stands: the way to it by east, north and up, of length one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunStands {
    pub way: DVec3,
}

/// What the ground throws up of the light on it.
const GROUND: f64 = 0.2;
/// Outside the air, W/m²; what is left of the beam behind one layer of air, the power it
/// follows, and what each km of height spares of it.
const BEYOND: f64 = 1353.0;
const ONE_AIR: f64 = 0.7;
const AIR_POWER: f64 = 0.678;
const HEIGHT: f64 = 0.14;

/// Days since noon of 1 January 2000 at the start of a day of the calendar.
fn days([year, month, day]: [i32; 3]) -> f64 {
    // Counted from March, so that the day a leap year has more stands last.
    let (y, m) = match month > 2 {
        true => (year, month - 3),
        false => (year - 1, month + 9),
    };
    let leaps = y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
    let count = 365 * y + leaps + (153 * m + 2) / 5 + day - 1;
    // 1 January 2000 is day 730 425 of this count.
    f64::from(count - 730_425) - 0.5
}

/// Is there such a day?
pub fn is_day([year, month, day]: [i32; 3]) -> bool {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let long = match month {
        2 => 28 + i32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1900..=2200).contains(&year) && (1..=long).contains(&day)
}

impl SunPlace {
    pub fn stands(&self) -> SunStands {
        let hours = self.hour - self.zone;
        let d = days(self.day) + hours / 24.0;
        let g = (357.529 + 0.985_600_28 * d).to_radians();
        let q = 280.459 + 0.985_647_36 * d;
        let l = (q + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
        let tilt = (23.439 - 0.000_000_36 * d).to_radians();
        let right = (tilt.cos() * l.sin()).atan2(l.cos()).to_degrees();
        let (sin_d, f) = (tilt.sin() * l.sin(), self.latitude.to_radians());
        let cos_d = (1.0 - sin_d * sin_d).sqrt();
        let ahead = (q - right + 180.0).rem_euclid(360.0) - 180.0;
        let turned = 15.0 * (hours - 12.0) + self.longitude + ahead;
        let (sin_h, cos_h) = turned.to_radians().sin_cos();
        SunStands {
            way: DVec3::new(
                -cos_d * sin_h,
                f.cos() * sin_d - f.sin() * cos_d * cos_h,
                f.sin() * sin_d + f.cos() * cos_d * cos_h,
            ),
        }
    }

    /// The light there where nothing is in the way but the part `clouds` of all light, on
    /// bodies whose axes `north` and `up` are, square to each other. `None`: it is night.
    pub fn light(&self, clouds: f64, [north, up]: [DVec3; 2], taken: f64) -> Option<SunOn> {
        let way = self.stands().way;
        let [beam, sky, whole] = clear(way.z, self.height)?;
        let left = 1.0 - clouds.clamp(0.0, 1.0);
        let east = north.cross(up);
        Some(SunOn {
            towards: east * way.x + north * way.y + up * way.z,
            up,
            beam: beam * left,
            sky: sky * left,
            ground: GROUND * whole * left,
            taken,
        })
    }
}

impl SunStands {
    /// From straight above, degrees.
    pub fn zenith(&self) -> f64 {
        self.way.z.clamp(-1.0, 1.0).acos().to_degrees()
    }

    /// From north over east, degrees.
    pub fn azimuth(&self) -> f64 {
        self.way.x.atan2(self.way.y).to_degrees().rem_euclid(360.0)
    }
}

/// Under a clear sky, W/m²: the beam square to its way, the sky alone on flat ground, and both
/// on flat ground. `up`: the cosine of the angle from straight above; `height`: km.
fn clear(up: f64, height: f64) -> Option<[f64; 3]> {
    if up <= 0.0 {
        return None;
    }
    let from_zenith = up.min(1.0).acos().to_degrees();
    let air = 1.0 / (up + 0.505_72 * (96.079_95 - from_zenith).powf(-1.6364));
    let spared = HEIGHT * height.clamp(0.0, 5.0);
    let beam = BEYOND * ((1.0 - spared) * ONE_AIR.powf(air.powf(AIR_POWER)) + spared);
    let whole = 1098.0 * up * (-0.057 / up).exp();
    let sky = (whole - beam * up).max(0.0);
    Some([beam, sky, whole])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, off: f64) {
        assert!((a - b).abs() < off, "{a} {b}");
    }

    /// The moment the long algorithm of I. Reda and A. Andreas is shown with, less the bending
    /// of the light; and a noon in Istanbul.
    #[test]
    fn the_sun_stands_where_it_does() {
        let golden = SunPlace {
            latitude: 39.742_476,
            longitude: -105.1786,
            day: [2003, 10, 17],
            hour: 12.0 + 30.0 / 60.0 + 30.0 / 3600.0,
            zone: -7.0,
            height: 0.0,
        };
        let s = golden.stands();
        close(s.zenith(), 50.1267, 0.002);
        close(s.azimuth(), 194.3363, 0.002);
        let [beam, sky, whole] = clear(s.way.z, 0.0).unwrap();
        close(beam, 835.8, 0.2);
        close(whole, 644.0, 0.2);
        close(sky, 108.2, 0.2);

        let noon = SunPlace {
            latitude: 41.0,
            longitude: 29.0,
            day: [2026, 6, 21],
            hour: 13.0,
            zone: 3.0,
            height: 0.0,
        };
        let s = noon.stands();
        close(s.zenith(), 17.6067, 0.002);
        close(s.azimuth(), 175.5914, 0.005);
        let [beam, _, whole] = clear(s.way.z, 0.0).unwrap();
        close(beam, 936.1, 0.2);
        close(whole, 985.8, 0.2);
        // With clouds that keep half of it away, on bodies whose y is up and whose -z is north.
        let on = noon.light(0.5, [-DVec3::Z, DVec3::Y], 0.7).unwrap();
        close(on.beam, 0.5 * beam, 1e-9);
        close(on.towards.y, s.way.z, 1e-12);
        close(on.towards.z, -s.way.y, 1e-12);
        close(on.towards.x, s.way.x, 1e-12);
        let night = SunPlace { hour: 1.0, ..noon };
        assert!(night.light(0.0, [DVec3::Y, DVec3::Z], 0.7).is_none());
    }

    #[test]
    fn days_are_those_of_the_calendar() {
        close(days([2000, 1, 1]), -0.5, 1e-12);
        close(days([2000, 3, 1]), 59.5, 1e-12);
        close(days([2003, 10, 17]), 1384.5, 1e-12);
        assert!(is_day([2024, 2, 29]) && !is_day([2023, 2, 29]) && !is_day([1900, 2, 29]));
        assert!(!is_day([2026, 13, 1]) && !is_day([2026, 4, 31]));
    }
}
