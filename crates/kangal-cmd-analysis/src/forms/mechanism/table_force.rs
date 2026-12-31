// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forces whose size is typed as a table (docs/design/motion.md, "Forces by
//! table").

use super::lines::listed;
use super::setting::{main_motion, per_second, refuse, MM};
use crate::analysis::{course_at, Item, Load, Moment, Settings, TABLE_FORCE};
use crate::analysis_mechanism::MechanismNow;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_motion::{Along, Drive, Effort, How, Model, Now, Push};

/// The faces of one part it stands on: the part, their middle and the sum of
/// their areas with their directions, out of the solid.
pub(super) struct On {
    pub body: usize,
    pub middle: DVec3,
    pub area: DVec3,
}

/// A joint of the mechanism by its place in the model.
#[derive(Clone, Copy)]
struct Joint {
    number: usize,
    along: Along,
}

/// The joint with this number in the list of the study.
fn joint(load: &Item<Load>, now: &MechanismNow, number: usize) -> Result<Joint, AnalysisError> {
    let all = listed(now);
    let own = all.get(number.saturating_sub(1)).ok_or_else(|| {
        let names = all.iter().enumerate();
        let names: Vec<String> = names
            .map(|(i, j)| format!("{} {}", i + 1, j.name))
            .collect();
        refuse(format!(
            "{}: there is no joint number {number}; the list has {}",
            load.name,
            names.join(", ")
        ))
    })?;
    let mut places = now.geometry.iter().flat_map(|g| &g.joints);
    let found = places.position(|p| p.joint == own.id);
    match (found, main_motion(own)) {
        (Some(number), Some(along)) => Ok(Joint { number, along }),
        _ => Err(refuse(format!(
            "{}: {} has no angle or length to go by",
            load.name, own.name
        ))),
    }
}

/// The table as it is asked while the mechanism moves.
fn course(load: &Item<Load>, s: &Settings, of: Option<Joint>, unit: f64) -> Effort {
    let turns = of.is_some_and(|j| j.along == Along::Turn);
    let over = s.chosen("over");
    let place = |v: f64| match (over, turns) {
        ("place", true) => v.to_radians(),
        ("speed", true) => per_second(v),
        _ => v,
    };
    let times = unit * s.get("times");
    let rows = load.rows.iter();
    let rows: Vec<[f64; 2]> = rows.map(|r| [place(r[0]), times * r[1]]).collect();
    let ends = [rows[0][0], rows[rows.len() - 1][0]];
    let again = s.is_on("repeats") && over != "speed" && ends[1] > ends[0];
    Effort::new(move |now: Now| {
        let at = match over {
            "place" => now.value,
            "speed" => now.speed,
            _ => now.time,
        };
        let at = match again {
            true => ends[0] + (at - ends[0]).rem_euclid(ends[1] - ends[0]),
            false => at,
        };
        course_at(&rows, Moment::At(at)).unwrap_or(0.0)
    })
}

/// Adds `load` to `model`; true when it is a push from outside, false when it
/// acts in a joint. `on`: the faces it stands on, when they are of one part.
pub(super) fn add(
    load: &Item<Load>,
    now: &MechanismNow,
    on: Option<On>,
    model: &mut Model,
) -> Result<bool, AnalysisError> {
    let Load::Form(own) = load.what else {
        return Ok(false);
    };
    debug_assert_eq!(own.of.id, TABLE_FORCE.id);
    let s = own.settings;
    if !load.what.rows_form().is_some_and(|f| f.takes(&load.rows)) {
        return Err(refuse(format!("{} has no table: type one", load.name)));
    }
    let in_joint = s.chosen("acts") == "joint";
    let of = match in_joint || s.chosen("over") != "time" {
        true => Some(joint(load, now, s.count("joint"))?),
        false => None,
    };
    if let (true, Some(j)) = (in_joint, of) {
        let unit = if j.along == Along::Turn { MM } else { 1.0 };
        model.drives.push(Drive {
            name: load.name.clone(),
            joint: j.number,
            along: j.along,
            how: How::Pushes(course(load, &s, of, unit)),
        });
        return Ok(false);
    }
    let on = on.ok_or_else(|| {
        refuse(format!(
            "{} needs faces of one part of the mechanism",
            load.name
        ))
    })?;
    let toward = s.chosen("toward");
    let whole = |v: DVec3| {
        v.try_normalize().ok_or_else(|| {
            refuse(format!(
                "{}: its faces look every way and have no direction in common: choose one",
                load.name
            ))
        })
    };
    let (force, turns) = match (s.chosen("acts"), toward) {
        // MPa on mm².
        ("pressure", _) => (-on.area, true),
        (_, "in") => (whole(-on.area)?, true),
        (_, "x") => (DVec3::X, false),
        (_, "y") => (DVec3::Y, false),
        (_, "z") => (DVec3::Z, false),
        (_, "-x") => (-DVec3::X, false),
        (_, "-y") => (-DVec3::Y, false),
        _ => (-DVec3::Z, false),
    };
    model.pushes.push(Push {
        name: load.name.clone(),
        body: on.body,
        at: on.middle,
        force,
        moment: DVec3::ZERO,
        turns,
        course: course(load, &s, of, 1.0),
        by: of.map(|j| (j.number, j.along)),
    });
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use std::f64::consts::PI;

    fn of(over: f64, repeats: f64, rows: &[[f64; 2]]) -> (Item<Load>, Settings) {
        let own = Filled::usual(&TABLE_FORCE).with("over", over).unwrap();
        let own = own.with("repeats", repeats).unwrap();
        let load = Item {
            id: 1,
            name: "Force by Table.1".into(),
            supports: Vec::new(),
            groups: Vec::new(),
            over_time: Vec::new(),
            rows: rows.iter().map(|r| r.to_vec()).collect(),
            varies: None,
            what: Load::Form(own),
        };
        (load, own.settings)
    }

    const CRANK: Option<Joint> = Some(Joint {
        number: 0,
        along: Along::Turn,
    });

    /// A table over the angle of a crank is typed in degrees and begins again
    /// with each turn, also when it runs back.
    #[test]
    fn a_table_over_the_angle_begins_again() {
        let (load, s) = of(1.0, 1.0, &[[0.0, 0.0], [90.0, 6.0], [360.0, 0.0]]);
        let course = course(&load, &s, CRANK, 1.0);
        let at = |value: f64| {
            course.at(Now {
                value,
                ..Now::default()
            })
        };
        for turns in [-2.0, 0.0, 3.0] {
            assert!((at(turns * 2.0 * PI + 0.25 * PI) - 3.0).abs() < 1e-9);
            assert!((at(turns * 2.0 * PI + 0.5 * PI) - 6.0).abs() < 1e-9);
        }
    }

    #[test]
    fn a_table_over_the_speed_keeps_its_ends() {
        let (load, s) = of(2.0, 1.0, &[[0.0, 5.0], [60.0, 1.0]]);
        let course = course(&load, &s, CRANK, MM);
        let at = |speed: f64| {
            course.at(Now {
                speed,
                ..Now::default()
            })
        };
        assert!((at(PI) - 3000.0).abs() < 1e-9, "half a turn a second");
        assert!((at(-9.0) - 5000.0).abs() < 1e-9 && (at(99.0) - 1000.0).abs() < 1e-9);
    }
}
