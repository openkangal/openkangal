// SPDX-License-Identifier: AGPL-3.0-or-later
//! Warm walls that shine at each other in a flow, and the sun on them
//! (docs/design/flow-shine.md).

use super::flow::Flowing;
use super::flow_cells::FlowSection;
use super::flow_choices::FlowHeat;
use super::Toward;
use serde::{Deserialize, Serialize};

fn is_nothing(v: &f64) -> bool {
    *v == 0.0
}

fn whole() -> f64 {
    1.0
}

fn is_whole(v: &f64) -> bool {
    *v == 1.0
}

fn is_part(v: f64) -> bool {
    (0.0..=1.0).contains(&v)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowShine {
    /// The part of a black body's light that walls send out and take up, where no Shining Wall
    /// says otherwise.
    pub walls: f64,
    /// The fluid swallows this part of the light on each metre, 1/m; 0: it is clear.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub swallows: f64,
    /// How warm is what walls see through openings or far away, °C; absent: as what would come
    /// in from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<f64>,
    /// Counts only in a clear fluid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun: Option<FlowSun>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowSun {
    pub by: SunBy,
    /// The part of its light that walls take up, where no Shining Wall says otherwise.
    pub takes: f64,
    /// The part of it that comes through glass before the bodies.
    #[serde(default = "whole", skip_serializing_if = "is_whole")]
    pub through: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SunBy {
    /// The way to it, and its strength square to that, W/m².
    Given {
        towards: [f64; 3],
        strength: f64,
    },
    Place(SunHere),
}

/// Under a clear sky at a place and a time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SunHere {
    /// Degrees; north and east positive.
    pub latitude: f64,
    pub longitude: f64,
    /// Year, month and day, and the hour, by the clock there.
    pub day: [i32; 3],
    pub hour: f64,
    /// Hours by which that clock is ahead of Greenwich.
    pub zone: f64,
    /// m above the sea.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub height: f64,
    /// The axis of the bodies that points north; one that stands upright gives way to the next.
    pub north: Toward,
    /// The part of all its light that clouds keep away.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub clouds: f64,
}

impl SunHere {
    pub const USUAL: SunHere = SunHere {
        latitude: 45.0,
        longitude: 0.0,
        day: [2026, 6, 21],
        hour: 12.0,
        zone: 0.0,
        height: 0.0,
        north: Toward::Y,
        clouds: 0.0,
    };
    /// Years its formulas are good for.
    pub const YEARS: [i32; 2] = [1950, 2050];
    /// m
    pub const HEIGHTS: [f64; 2] = [0.0, 5000.0];
    pub const ZONES: [f64; 2] = [-12.0, 14.0];

    /// Days of a month.
    fn long(year: i32, month: i32) -> i32 {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        match month {
            2 => 28 + i32::from(leap),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    /// Puts the year (0), the month (1) or the day (2); a day the month does not have becomes
    /// its last one.
    pub fn put_day(&mut self, which: usize, value: i32) {
        let [first, last] = SunHere::YEARS;
        let most = [last, 12, 31];
        let least = [first, 1, 1];
        if which < 3 {
            self.day[which] = value.clamp(least[which], most[which]);
            let [year, month, day] = self.day;
            self.day[2] = day.min(SunHere::long(year, month));
        }
    }

    /// The axis that points north where things fall along `down`.
    pub fn north_way(&self, down: Toward) -> [f64; 3] {
        if self.north.index() % 3 != down.index() % 3 {
            return self.north.direction();
        }
        let mut out = [0.0; 3];
        out[(down.index() + 1) % 3] = 1.0;
        out
    }

    fn is_usable(&self) -> bool {
        let within = |v: f64, [least, most]: [f64; 2]| (least..=most).contains(&v);
        let [year, month, day] = self.day;
        let [first, last] = SunHere::YEARS;
        within(self.latitude, [-90.0, 90.0])
            && within(self.longitude, [-180.0, 180.0])
            && within(self.hour, [0.0, 24.0])
            && within(self.zone, SunHere::ZONES)
            && within(self.height, SunHere::HEIGHTS)
            && is_part(self.clouds)
            && (first..=last).contains(&year)
            && (1..=12).contains(&month)
            && (1..=SunHere::long(year, month)).contains(&day)
    }
}

impl SunBy {
    /// Of the sun: none, then these.
    pub const KEYS: &'static [&'static str] = &["ana_sun_none", "ana_sun_given", "ana_sun_place"];
    pub const GIVEN: SunBy = SunBy::Given {
        towards: [0.0, 0.0, 1.0],
        strength: 1000.0,
    };

    /// Its place among [`SunBy::KEYS`].
    pub fn index(&self) -> usize {
        match self {
            SunBy::Given { .. } => 1,
            SunBy::Place(_) => 2,
        }
    }

    fn is_usable(&self) -> bool {
        match self {
            SunBy::Given { towards, strength } => {
                towards.iter().all(|v| v.is_finite())
                    && towards.iter().any(|v| *v != 0.0)
                    && *strength >= 0.0
                    && strength.is_finite()
            }
            SunBy::Place(p) => p.is_usable(),
        }
    }
}

impl FlowSun {
    pub const USUAL: FlowSun = FlowSun {
        by: SunBy::GIVEN,
        takes: 0.7,
        through: 1.0,
    };
}

impl FlowShine {
    /// Paint, plastics and oxides in clear air.
    pub const USUAL: FlowShine = FlowShine {
        walls: 0.9,
        swallows: 0.0,
        around: None,
        sun: None,
    };

    pub fn is_clear(&self) -> bool {
        self.swallows == 0.0
    }

    /// The sun, where it counts.
    pub fn sunlight(&self) -> Option<FlowSun> {
        self.sun.filter(|_| self.is_clear())
    }

    pub(super) fn is_usable(&self) -> bool {
        is_part(self.walls)
            && self.swallows >= 0.0
            && self.swallows.is_finite()
            && self.around.is_none_or(|t| t.is_finite() && t > -273.15)
            && self
                .sun
                .is_none_or(|s| s.by.is_usable() && is_part(s.takes) && is_part(s.through))
    }
}

impl Flowing {
    /// Can its walls shine at each other? A flame has its own light, and a gas that is pressed
    /// together and a section have none.
    pub fn takes_shine(&self) -> bool {
        self.heat != FlowHeat::None
            && !self.fast
            && self.burns.is_none()
            && self.section == FlowSection::Whole
    }

    /// What its walls shine, where it counts.
    pub fn shining(&self) -> Option<FlowShine> {
        self.shine.filter(|_| self.takes_shine())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_one_of_the_calendar() {
        let mut p = SunHere::USUAL;
        p.put_day(2, 31);
        assert_eq!(p.day, [2026, 6, 30]);
        p.put_day(1, 2);
        assert_eq!(p.day, [2026, 2, 28]);
        p.put_day(0, 9999);
        assert_eq!(p.day[0], SunHere::YEARS[1]);
        assert!(p.is_usable());
        p.day = [2025, 2, 29];
        assert!(!p.is_usable());
    }

    #[test]
    fn north_is_never_upright() {
        let mut p = SunHere::USUAL;
        assert_eq!(p.north_way(Toward::NegZ), [0.0, 1.0, 0.0]);
        p.north = Toward::NegZ;
        assert_eq!(p.north_way(Toward::NegZ), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn walls_shine_only_beside_heat() {
        let mut own = Flowing {
            shine: Some(FlowShine::USUAL),
            ..Flowing::USUAL
        };
        assert!(own.shining().is_none());
        own.heat = FlowHeat::Carried;
        assert!(own.shining().is_some());
        own.fast = true;
        assert!(own.shining().is_none());
    }
}
