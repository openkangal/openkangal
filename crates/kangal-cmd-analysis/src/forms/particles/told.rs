// SPDX-License-Identifier: AGPL-3.0-or-later
//! What both kinds tell of the parts: forces, torques, their curves, and
//! what a run will cost before it starts.

use super::scene::Scene;
use crate::analysis::{FormCell, Line};
use glam::DVec3;
use kangal_particles::{Motion, Scores};

/// More than this is not started, bytes.
pub(in crate::forms) const MOST_BYTES: f64 = 24e9;

/// The forces and moments on the walls at one moment of the curves.
pub(in crate::forms) struct Pushed<'a> {
    pub time: f64,
    pub walls: &'a [[DVec3; 2]],
}

/// The force on every body over the time.
pub(in crate::forms) fn force_lines(
    scene: &Scene,
    names: &[&str],
    samples: &[Pushed],
) -> Vec<Line> {
    let of = |(b, name): (usize, &&str)| {
        let point = |s: &Pushed| {
            let own = s.walls.iter().zip(&scene.origins);
            let own = own.filter(|(_, o)| o.body == b).map(|(w, _)| w[0]);
            [s.time, own.sum::<DVec3>().length()]
        };
        ((*name).to_owned(), samples.iter().map(point).collect())
    };
    names.iter().enumerate().map(of).collect()
}

/// The largest force on a body at any moment from `from` on, N.
pub(in crate::forms) fn largest_force(lines: &[Line], from: f64) -> f64 {
    let points = lines.iter().flat_map(|l| &l.1).filter(|p| p[0] >= from);
    points.map(|p| p[1]).fold(0.0, kangal_field::larger)
}

/// The torque that drives each wall that turns, N·m, the mean from `from` on;
/// `None` for the others.
pub(in crate::forms) fn torques(scene: &Scene, samples: &[Pushed], from: f64) -> Vec<Option<f64>> {
    let of = |(w, wall): (usize, &kangal_particles::Wall)| {
        let Motion::Turns { axis, .. } = wall.motion else {
            return None;
        };
        let own = samples.iter().filter(|s| s.time >= from);
        // What drives it holds against what the particles do.
        let all: Vec<f64> = own.map(|s| -s.walls[w][1].dot(axis)).collect();
        (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64)
    };
    scene.walls.iter().enumerate().map(of).collect()
}

/// The value furthest from 0; not a number when there is none.
pub(in crate::forms) fn furthest(all: &[Option<f64>]) -> f64 {
    let all = all.iter().flatten().copied();
    all.reduce(|a, b| if b.abs() > a.abs() { b } else { a })
        .unwrap_or(f64::NAN)
}

/// A row for every wall: its name, the mean force along X, Y and Z, the
/// largest push by area (MPa), the torque, and what else there is.
pub(in crate::forms) fn rows(
    scene: &Scene,
    mean: &[Scores],
    hardest: &[f64],
    torques: &[Option<f64>],
    more: &dyn Fn(usize) -> Vec<f64>,
) -> Vec<Vec<FormCell>> {
    let of = |(w, wall): (usize, &kangal_particles::Wall)| {
        let [force, _] = mean[w].whole(wall, DVec3::ZERO);
        let numbers = [force.x, force.y, force.z, hardest[w]];
        let mut row: Vec<FormCell> = vec![wall.name.clone().into()];
        row.extend(numbers.map(FormCell::from));
        row.push(match torques[w] {
            Some(t) => t.into(),
            None => String::new().into(),
        });
        row.extend(more(w).into_iter().map(FormCell::from));
        row
    };
    scene.walls.iter().enumerate().map(of).collect()
}

/// What a run costs, before it starts.
pub(in crate::forms) struct Cost {
    pub count: usize,
    pub steps: f64,
    /// s.
    pub step: f64,
    pub bytes: f64,
    pub seconds: f64,
}

impl Cost {
    /// In words; `what` are the particles.
    pub(in crate::forms) fn told(&self, what: &str) -> String {
        format!(
            "about {} {what}, {} steps of {}; {} of memory and {} of computing, by a rough guess \
             that may be off by three times",
            thousands(self.count as f64),
            thousands(self.steps),
            time(self.step),
            memory(self.bytes),
            time(self.seconds)
        )
    }
}

fn thousands(v: f64) -> String {
    match v {
        v if v < 1e4 => format!("{v:.0}"),
        v if v < 1e6 => format!("{:.0} thousand", v / 1e3),
        v => format!("{:.1} million", v / 1e6),
    }
}

fn time(s: f64) -> String {
    match s {
        s if s < 1e-3 => format!("{:.2} \u{b5}s", s * 1e6),
        s if s < 1.0 => format!("{:.2} ms", s * 1e3),
        s if s < 90.0 => format!("{s:.0} s"),
        s if s < 5400.0 => format!("{:.0} min", s / 60.0),
        s if s < 172_800.0 => format!("{:.1} h", s / 3600.0),
        s => format!("{:.0} days", s / 86_400.0),
    }
}

fn memory(bytes: f64) -> String {
    match bytes / 1e6 {
        mb if mb < 1.0 => "less than 1 MB".into(),
        mb if mb < 1e3 => format!("{mb:.0} MB"),
        mb => format!("{:.1} GB", mb / 1e3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cost_is_told_in_words_one_can_judge() {
        let cost = Cost {
            count: 42_300,
            steps: 1.25e6,
            step: 8e-6,
            bytes: 2.1e8,
            seconds: 7200.0,
        };
        let text = cost.told("grains");
        for part in [
            "42 thousand grains",
            "1.2 million steps",
            "8.00 \u{b5}s",
            "210 MB",
            "2.0 h",
        ] {
            assert!(text.contains(part), "{part} is not in: {text}");
        }
    }

    #[test]
    fn the_torque_that_counts_is_the_largest_either_way() {
        assert_eq!(furthest(&[None, Some(2.0), Some(-3.0)]), -3.0);
        assert!(furthest(&[None]).is_nan());
    }
}
