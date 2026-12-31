// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a Printing study with the names and units the engine works
//! with (docs/design/additive.md).

use super::NONE;
use crate::analysis::{Settings, Study, PRINTING};
use glam::{DQuat, DVec3};
use kangal_additive::{Blade, Cut, Order, Pace, Tracks};
use kangal_analysis::AnalysisError;

/// 0 °C in K.
const ZERO: f64 = 273.15;
/// s.
const HOUR: f64 = 3600.0;
/// cm³ an hour in mm³/s.
const PER_HOUR: f64 = 1000.0 / 3600.0;
/// W/(m²·K) in W/(mm²·K).
const PER_AREA: f64 = 1e-6;

/// The settings with the names the engine works with.
pub(super) struct Asked {
    pub(super) up: DVec3,
    /// mm; 0: found from the size of the body.
    pub(super) cell: f64,
    pub(super) shrinks: Shrinks,
    /// The side of the cubes that strain was found with, mm; none: not known.
    pub(super) found_cell: Option<f64>,
    pub(super) yields: bool,
    /// The angle from the horizontal and how full the supports are.
    pub(super) supports: Option<[f64; 2]>,
    pub(super) pace: Pace,
    pub(super) room: f64,
    pub(super) warm: Option<Warm>,
    /// What it is cooled by goes into the stresses.
    pub(super) heat_pulls: bool,
    pub(super) cut: Cut,
    pub(super) oven: Option<Heated>,
    /// How much of the powder is solid.
    pub(super) powder: f64,
    /// The plastic strain it bears; `None`: as its material says.
    pub(super) bears: Option<f64>,
    pub(super) pictures: usize,
    /// Bend the part against its warping, in rounds.
    pub(super) rounds: Option<kangal_additive::Rounds>,
    /// Per hour and per kg.
    pub(super) rate: f64,
    pub(super) price: f64,
}

pub(super) struct Warm {
    pub(super) power: f64,
    pub(super) plate: f64,
    pub(super) film: f64,
    pub(super) shines: f64,
    pub(super) limit: f64,
}

/// How a layer shrinks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shrinks {
    /// Along x and y of the printer, positive: it shrinks.
    Typed([f64; 2]),
    /// By cooling once it is firm, at this temperature.
    Cooling(f64),
    Tracks(Tracks),
}

/// The oven: hours and K, and whether the part is still on its plate.
pub(super) struct Heated {
    pub(super) course: Vec<[f64; 2]>,
    pub(super) on_plate: bool,
}

impl Asked {
    pub(super) fn of(study: &Study) -> Result<Asked, AnalysisError> {
        let own = study.kind.form().filter(|f| f.of.id == PRINTING.id);
        Ok(Asked::read(
            &own.ok_or(NONE)?.settings,
            study.course("oven"),
        ))
    }

    /// `table`: hours and °C of the oven.
    fn read(s: &Settings, table: &[[f64; 2]]) -> Asked {
        let pair = |a, b| [s.get(a), s.get(b)];
        let shrinks = match s.chosen("given") {
            "tracks" => Shrinks::Tracks(Tracks {
                strain: pair("along_track", "across_track").map(|v| -v),
                first: s.get("first_track"),
                turn: s.get("turn"),
                layer: s.get("layer"),
            }),
            "cooling" => Shrinks::Cooling(s.get("firm")),
            _ => Shrinks::Typed(pair("along_x", "along_y")),
        };
        let is_found = !matches!(shrinks, Shrinks::Cooling(_));
        Asked {
            up: up(s),
            cell: s.get("cell"),
            shrinks,
            found_cell: Some(s.get("found_cell")).filter(|c| is_found && *c > 0.0),
            yields: s.is_on("yields"),
            supports: (s.is_on("supports")).then(|| [s.get("overhang"), s.get("share")]),
            pace: Pace {
                layer: s.get("layer"),
                rate: s.get("speed") * PER_HOUR,
                pause: s.get("pause"),
            },
            room: s.get("room"),
            warm: s.is_on("warm").then(|| Warm {
                power: s.get("power"),
                plate: s.get("plate"),
                film: s.get("film") * PER_AREA,
                shines: s.get("shines"),
                limit: s.get("limit"),
            }),
            heat_pulls: s.is_on("warm") && s.is_on("heat_pulls"),
            cut: cut(s),
            oven: oven(s, table),
            powder: s.get("powder"),
            bears: Some(s.get("most_yield")).filter(|v| *v > 0.0),
            pictures: s.count("pictures"),
            rounds: s.is_on("rounds").then(|| kangal_additive::Rounds {
                limit: s.get("rounds_limit"),
                most: s.count("rounds_most"),
                factor: s.get("rounds_factor"),
            }),
            rate: s.get("rate"),
            price: s.get("price"),
        }
    }
}

/// The way up in the part.
fn up(s: &Settings) -> DVec3 {
    match s.chosen("up") {
        "z" => DVec3::Z,
        "-z" => -DVec3::Z,
        "x" => DVec3::X,
        "-x" => -DVec3::X,
        "y" => DVec3::Y,
        "-y" => -DVec3::Y,
        _ => {
            // Away from Z towards X, then round Z.
            let lean = DQuat::from_rotation_y(s.get("lean"));
            DQuat::from_rotation_z(s.get("round")) * (lean * DVec3::Z)
        }
    }
}

fn cut(s: &Settings) -> Cut {
    let order = match s.chosen("cut") {
        "supports_first" => Order::SupportsFirst,
        "plate_first" => Order::PlateFirst,
        _ => Order::AtOnce,
    };
    let side = match s.chosen("blade") {
        "x" => Some((0, false)),
        "-x" => Some((0, true)),
        "y" => Some((1, false)),
        "-y" => Some((1, true)),
        _ => None,
    };
    let cuts = s.count("cuts");
    let blade = side.map(|(axis, back)| Blade { axis, back, cuts });
    Cut {
        order,
        blade: blade.filter(|_| order != Order::AtOnce),
    }
}

fn oven(s: &Settings, table: &[[f64; 2]]) -> Option<Heated> {
    let course = match s.chosen("oven") {
        "held" => {
            let warm = s.get("oven_warmth");
            vec![[0.0, warm], [s.get("oven_time") / HOUR, warm]]
        }
        "table" => table.iter().map(|[h, c]| [*h, c + ZERO]).collect(),
        _ => return None,
    };
    Some(Heated {
        course,
        on_plate: s.chosen("oven_when") == "before",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn asked(set: &[(&str, f64)]) -> Asked {
        let usual = Filled::usual(&PRINTING);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Asked::read(&all.settings, &[[0.0, 20.0], [2.0, 600.0]])
    }

    #[test]
    fn the_way_up_is_an_axis_or_turned() {
        assert_eq!(asked(&[]).up, DVec3::Z);
        assert_eq!(asked(&[("up", 5.0)]).up, -DVec3::Y);
        let quarter = std::f64::consts::FRAC_PI_2;
        let turned = asked(&[("up", 6.0), ("lean", quarter), ("round", quarter)]);
        assert!((turned.up - DVec3::Y).length() < 1e-12, "{}", turned.up);
    }

    #[test]
    fn units_are_those_of_the_engine() {
        let a = asked(&[("speed", 3.6), ("film", 10.0)]);
        assert!((a.pace.rate - 1.0).abs() < 1e-12, "3.6 cm³/h is 1 mm³/s");
        assert!((a.warm.unwrap().film - 1e-5).abs() < 1e-18);
        assert!(asked(&[("supports", 0.0)]).supports.is_none());
        let cooled = asked(&[("given", 1.0)]).shrinks;
        assert_eq!(cooled, Shrinks::Cooling(378.15));
        assert_eq!(asked(&[]).found_cell, None);
        assert_eq!(asked(&[("found_cell", 0.5)]).found_cell, Some(0.5));
        assert_eq!(
            asked(&[("found_cell", 0.5), ("given", 1.0)]).found_cell,
            None
        );
        assert!(asked(&[]).rounds.is_none());
        let r = asked(&[("rounds", 1.0), ("rounds_factor", 0.8)]).rounds;
        assert_eq!(r.map(|r| (r.most, r.factor)), Some((5, 0.8)));
    }

    #[test]
    fn a_part_is_cut_and_heated_as_the_study_says() {
        let plain = asked(&[("cuts", 5.0)]);
        assert!(plain.cut == Cut::default() && plain.oven.is_none());
        let sawn = asked(&[("cut", 2.0), ("blade", 3.0), ("cuts", 5.0)]).cut;
        assert_eq!(sawn.order, Order::PlateFirst);
        let blade = sawn.blade.unwrap();
        assert!(blade.axis == 1 && blade.back && blade.cuts == 5);
        assert_eq!(asked(&[("cut", 1.0), ("blade", 4.0)]).cut.blade, None);
        let held = asked(&[("oven", 1.0), ("oven_time", 1800.0)]).oven.unwrap();
        assert_eq!(held.course, [[0.0, 873.15], [0.5, 873.15]]);
        let table = asked(&[("oven", 2.0), ("oven_when", 1.0)]).oven.unwrap();
        assert!(!table.on_plate && table.course[1] == [2.0, 873.15]);
    }

    #[test]
    fn tracks_shrink_and_turn() {
        let own = asked(&[("given", 2.0), ("along_track", 0.013), ("found_cell", 0.5)]);
        let Shrinks::Tracks(t) = own.shrinks else {
            panic!("{:?}", own.shrinks);
        };
        assert_eq!(t.strain, [-0.013, -0.01]);
        assert!((t.turn.to_degrees() - 67.0).abs() < 1e-9 && t.layer == 0.03);
        assert_eq!(own.found_cell, Some(0.5));
    }
}
