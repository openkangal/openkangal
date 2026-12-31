// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a motion gave, as the numbers, tables and curves of the study.

use super::setting::{Asked, MM};
use super::{bent, passed, rest};
use crate::analysis::{FormCell, FormValues, Line, Weight, MECHANISM};
use kangal_motion::{Along, Flanks, Moment, Outcome};
use std::f64::consts::TAU;

/// More energy than this part coming from nowhere is reported.
const GOOD: f64 = 1e-3;
/// Joints that come apart by more than this part of the size are reported.
const CLOSE: f64 = 1e-6;
/// A chart has the lines with the largest values, so many at most.
const MOST_LINES: usize = 12;

pub(super) struct Found<'a> {
    pub asked: &'a Asked<'a>,
    pub ran: &'a Outcome,
}

/// The largest size of a course with its sign and its time, and the mean of
/// its squares as a root.
#[derive(Clone, Copy, Default)]
pub(super) struct Peak {
    pub value: f64,
    pub at: f64,
    mean: f64,
}

impl Peak {
    pub(super) fn of(course: &[[f64; 2]]) -> Peak {
        let mut out = Peak::default();
        for &[at, value] in course {
            // What is no number stays the peak: it must not look like 0.
            if value.abs() > out.value.abs() || value.is_nan() {
                (out.value, out.at) = (value, at);
            }
        }
        // By the trapezoids, so that the ends count half.
        let pairs = course.windows(2);
        let sum: f64 = pairs
            .map(|w| 0.5 * (w[0][1].powi(2) + w[1][1].powi(2)) * (w[1][0] - w[0][0]))
            .sum();
        let span = match course {
            [first, .., last] => last[0] - first[0],
            _ => 0.0,
        };
        out.mean = if span > 0.0 { (sum / span).sqrt() } else { 0.0 };
        out
    }
}

fn none() -> FormCell {
    FormCell::from("-".to_owned())
}

fn open() -> FormCell {
    FormCell::from("not determined".to_owned())
}

/// The length of the `components` of the force and the moment together: 0 to
/// 2 of the force, 3 to 5 of the moment.
fn size_of(now: &kangal_motion::JointNow, components: &[usize]) -> f64 {
    let all = [now.force.to_array(), now.moment.to_array()].concat();
    let sum: f64 = components.iter().map(|i| all[*i].powi(2)).sum();
    sum.sqrt()
}

/// The lines with the largest values, in the order they came.
fn largest(mut lines: Vec<Line>) -> Vec<Line> {
    let size = |l: &Line| Peak::of(&l.1).value.abs();
    let mut sizes: Vec<f64> = lines.iter().map(size).collect();
    sizes.sort_by(|a, b| b.total_cmp(a));
    if let Some(&least) = sizes.get(MOST_LINES - 1) {
        lines.retain(|l| size(l) >= least);
        lines.truncate(MOST_LINES);
    }
    lines
}

/// A course at the kept moments alone, which lie evenly: a mean over them does
/// not take a blow for as long as they are apart.
fn even(ran: &Outcome, of: &dyn Fn(&Moment) -> f64) -> Vec<[f64; 2]> {
    ran.moments.iter().map(|m| [m.time, of(m)]).collect()
}

impl Found<'_> {
    /// The course of a value: at the kept moments and at the peaks between them.
    pub(super) fn over(&self, of: impl Fn(&Moment) -> f64) -> Vec<[f64; 2]> {
        let every = self.ran.every();
        every.into_iter().map(|m| [m.time, of(m)]).collect()
    }

    /// The drives with their efforts, N·m or N, and powers, W.
    fn drives(&self) -> Vec<Driven> {
        let all = self.asked.model.drives.iter().enumerate();
        all.map(|(i, d)| {
            let turns = d.along == Along::Turn;
            let unit = if turns { MM } else { 1.0 };
            Driven {
                name: d.name.clone(),
                turns,
                effort: self.over(|m| m.drives[i].effort / unit),
                even: Peak::of(&even(self.ran, &|m| m.drives[i].effort / unit)).mean,
                power: self.over(|m| m.drives[i].power / MM),
            }
        })
        .collect()
    }

    /// Which components of the force and the moment of joint `j` are
    /// determined at every moment.
    fn told(&self, j: usize) -> [bool; 6] {
        let mut out = [true; 6];
        for m in self.ran.every() {
            for (own, open) in out.iter_mut().zip(m.joints[j].undecided) {
                *own &= !open;
            }
        }
        out
    }

    fn joint_rows(&self) -> Vec<Vec<FormCell>> {
        let row = |(j, joint): (usize, &kangal_motion::Joint)| {
            let told = self.told(j);
            // The size of `components`, with those that are not determined
            // left out, and its cell.
            let size = |components: &[usize]| {
                let own = components.iter().filter(|i| told[**i]);
                let own: Vec<usize> = own.copied().collect();
                let peak = Peak::of(&self.over(|m| size_of(&m.joints[j], &own)));
                (peak, own.len(), components.len())
            };
            let cell = |(peak, told, of): (Peak, usize, usize), unit: f64, name: &str| match told {
                0 => open(),
                n if n == of => FormCell::from(peak.value / unit),
                _ => FormCell::from(format!("at least {:.4} {name}", peak.value / unit)),
            };
            let across = size(&[0, 1]);
            let at = match across.1 {
                0 => none(),
                _ => FormCell::from(across.0.at),
            };
            vec![
                FormCell::from(joint.name.clone()),
                cell(across, 1.0, "N"),
                cell(size(&[2]), 1.0, "N"),
                at,
                cell(size(&[3, 4, 5]), MM, "N\u{b7}m"),
            ]
        };
        let joints = self.asked.model.joints.iter().enumerate();
        joints.map(row).collect()
    }

    fn part_rows(&self) -> Vec<Vec<FormCell>> {
        let bodies = self.asked.model.bodies.iter().enumerate();
        let row = |(i, b): (usize, &kangal_motion::Body)| {
            let fast = Peak::of(&self.over(|m| m.speeds[i].along.length()));
            let faster = Peak::of(&self.over(|m| m.accelerations[i].along.length() / MM));
            vec![
                FormCell::from(b.name.clone()),
                // t to kg.
                FormCell::from(1000.0 * b.mass),
                FormCell::from(fast.value),
                FormCell::from(faster.value),
                FormCell::from(faster.at),
            ]
        };
        let own = bodies.filter(|(_, b)| !b.fixed && b.rides.is_none());
        own.map(row).collect()
    }

    /// The course of every joint that turns, or slides, with `of` taking
    /// its value and its speed.
    fn joints(&self, along: Along, of: impl Fn([f64; 2]) -> f64) -> Vec<Line> {
        let i = usize::from(along == Along::Slide);
        let joints = self.asked.model.joints.iter().enumerate();
        let own = joints.filter(|(_, j)| j.has(along));
        let line = |(k, j): (usize, &kangal_motion::Joint)| {
            let now = |m: &Moment| of([m.joints[k].values[i], m.joints[k].speeds[i]]);
            (j.name.clone(), self.over(now))
        };
        largest(own.map(line).collect())
    }

    /// The force of each joint, without the directions that are not
    /// determined.
    fn joint_forces(&self) -> Vec<Line> {
        let joints = self.asked.model.joints.iter().enumerate();
        let line = |(j, joint): (usize, &kangal_motion::Joint)| {
            let told = self.told(j);
            let own: Vec<usize> = (0..3).filter(|i| told[*i]).collect();
            let name = match own.len() {
                0 => return None,
                3 => joint.name.clone(),
                _ => format!("{}, at least", joint.name),
            };
            Some((name, self.over(|m| size_of(&m.joints[j], &own))))
        };
        joints.filter_map(line).collect()
    }

    fn energies(&self) -> Vec<Line> {
        // mJ to J.
        let line = |name: &str, of: &dyn Fn(&kangal_motion::Energy) -> f64| {
            (name.to_owned(), self.over(|m| of(&m.energy) / MM))
        };
        let all = vec![
            line("of the motion", &|e| e.moving),
            line("of the height", &|e| e.lifted),
            line("in springs and contacts", &|e| e.stored),
            line("brought in", &|e| e.given),
            line("lost", &|e| e.lost),
        ];
        all.into_iter()
            .filter(|l| l.1.iter().any(|p| p[1] != 0.0))
            .collect()
    }

    pub(super) fn values(&self) -> FormValues {
        let ran = self.ran;
        let drives = self.drives();
        let forces = self.joint_forces();
        let lasted = ran.moments.last().map_or(0.0, |m| m.time);
        let most = |all: &mut dyn Iterator<Item = f64>| {
            all.reduce(kangal_field::larger).unwrap_or(f64::NAN)
        };
        let effort = |turns: bool| {
            let own = drives.iter().filter(|d| d.turns == turns);
            most(&mut own.map(|d| Peak::of(&d.effort).value.abs()))
        };
        let power = most(&mut drives.iter().map(|d| Peak::of(&d.power).value.abs()));
        let force = most(&mut forces.iter().map(|l| Peak::of(&l.1).value));
        let mut out = FormValues::of(&MECHANISM)
            .number("drive_torque", effort(true))
            .number("drive_force", effort(false))
            .number("drive_power", power)
            .number("joint_force", force)
            .number("free", ran.freedom.left as f64)
            .number("lasted", lasted)
            .number("imbalance", 100.0 * ran.quality.imbalance)
            .table("joints", self.joint_rows())
            .table("parts", self.part_rows());
        if !drives.is_empty() {
            out = out.table("drives", drives.iter().map(Driven::row).collect());
        }
        let of = |turns: bool| -> Vec<Line> {
            let own = drives.iter().filter(|d| d.turns == turns);
            own.map(|d| (d.name.clone(), d.effort.clone())).collect()
        };
        let powers = drives.iter().map(|d| (d.name.clone(), d.power.clone()));
        let bent = bent::bent(self);
        if !bent.is_empty() {
            let most = bent.iter().map(|l| Peak::of(&l.1).value);
            out = out.number("bent", most.fold(0.0, kangal_field::larger));
        }
        let charts = [
            ("drive_torque", largest(of(true))),
            ("drive_force", largest(of(false))),
            ("drive_power", largest(powers.collect())),
            ("joint_force", largest(forces)),
            ("passed", largest(passed::pushes(self))),
            ("belts", largest(passed::pulls(self))),
            ("angle", self.joints(Along::Turn, |[v, _]| v)),
            ("way", self.joints(Along::Slide, |[v, _]| v)),
            ("turning", self.joints(Along::Turn, |[_, w]| 60.0 * w / TAU)),
            ("sliding", self.joints(Along::Slide, |[_, v]| v)),
            ("energy", self.energies()),
            ("bent", largest(bent)),
        ];
        for (id, lines) in charts {
            if !lines.is_empty() {
                out = out.chart(id, lines);
            }
        }
        for (id, rows) in passed::tables(self) {
            if !rows.is_empty() {
                out = out.table(id, rows);
            }
        }
        if let Some(found) = &ran.rest {
            out = rest::add(self.asked, found, out);
        }
        self.say(out)
    }

    /// What it means, the most important first.
    fn say(&self, mut out: FormValues) -> FormValues {
        let (ran, model) = (self.ran, &self.asked.model);
        let (quality, freedom) = (&ran.quality, &ran.freedom);
        if let Some(why) = &ran.ended {
            let text = format!("The motion ended before its time: {why}.");
            out = out.say(Weight::Warning, text);
        }
        if !(quality.imbalance <= GOOD) {
            let text = format!(
                "{:.2} % of the energy is not accounted for: compute it finer, or look for \
                 something very stiff.",
                100.0 * quality.imbalance
            );
            out = out.say(Weight::Warning, text);
        }
        if !(quality.apart <= CLOSE) {
            let text = format!(
                "The joints came apart by {:.1e} of the size of the mechanism.",
                quality.apart
            );
            out = out.say(Weight::Warning, text);
        }
        if bent::too_far(self.asked, &bent::bent(self)) {
            let text = "A part bends by more than a tenth of its size: its shapes are those of \
                        small bending, so take the numbers as a guess.";
            out = out.say(Weight::Warning, text);
        }
        if quality.jammed {
            let text = "Friction and the forces in the joints did not agree at some moment: \
                        something jams, or nearly.";
            out = out.say(Weight::Warning, text);
        }
        if freedom.doubled > 0 {
            let joints = freedom.joints.iter().map(|j| model.joints[*j].name.clone());
            let ties = freedom
                .couplings
                .iter()
                .map(|c| model.couplings[*c].name.clone());
            let names: Vec<String> = joints.chain(ties).collect();
            let text = format!(
                "{} motions are held more than once, by {}: how these joints share their forces \
                 depends on how the parts bend and is not determined here.",
                freedom.doubled,
                names.join(", ")
            );
            out = out.say(Weight::Note, text);
        }
        for (weight, text) in passed::said(self) {
            out = out.say(weight, text);
        }
        let text = match freedom.left {
            0 => "The drives decide every motion: what they need and what the joints carry \
                  follows from the masses."
                .to_owned(),
            1 => "One motion is free: it follows from the forces.".to_owned(),
            n => format!("{n} motions are free: they follow from the forces."),
        };
        out.say(Weight::Good, text)
    }

    /// What the curves leave out, in words.
    pub(super) fn notes(&self) -> Vec<String> {
        let mut out = self.asked.notes.clone();
        let count = self.asked.model.joints.len();
        if count > MOST_LINES {
            out.push(format!(
                "the curves show the {MOST_LINES} largest of {count} joints, the tables all"
            ));
        }
        // Those with teeth of their own tell what they push.
        let teeth = self.asked.model.teeth.iter();
        let told = teeth.filter(|t| matches!(t.flanks, Flanks::Exact { .. }));
        if self.asked.model.couplings.len() > told.count() {
            out.push(
                "gears, racks and cables pass a torque or a pull alone: what teeth push on the \
                 bearings is not in the forces of the joints unless the study has their teeth"
                    .into(),
            );
        }
        out
    }
}

/// A drive over the time.
struct Driven {
    name: String,
    turns: bool,
    effort: Vec<[f64; 2]>,
    /// The root of the mean square of the effort.
    even: f64,
    power: Vec<[f64; 2]>,
}

impl Driven {
    fn row(&self) -> Vec<FormCell> {
        let effort = Peak::of(&self.effort);
        let own = || [FormCell::from(effort.value), FormCell::from(self.even)];
        let not = || [none(), none()];
        let (torque, force) = match self.turns {
            true => (own(), not()),
            false => (not(), own()),
        };
        let name = std::iter::once(FormCell::from(self.name.clone()));
        let power = Peak::of(&self.power).value;
        name.chain(torque)
            .chain(force)
            .chain([FormCell::from(power), FormCell::from(effort.at)])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peak_keeps_its_sign_and_the_mean_is_of_the_squares() {
        let course: Vec<[f64; 2]> = (0..=1000)
            .map(|k| f64::from(k) / 1000.0)
            .map(|t| [t, -3.0 * (TAU * t).sin()])
            .collect();
        let peak = Peak::of(&course);
        assert!((peak.value + 3.0).abs() < 1e-9 && (peak.at - 0.25).abs() < 1e-9);
        assert!((peak.mean - 3.0 / 2f64.sqrt()).abs() < 1e-6);
        assert_eq!(Peak::of(&[]).mean, 0.0);
    }

    #[test]
    fn a_chart_keeps_the_largest_lines_in_their_order() {
        let line = |k: usize| (format!("{k}"), vec![[0.0, k as f64], [1.0, 0.0]]);
        let kept = largest((0..20).map(line).collect());
        assert_eq!(kept.len(), MOST_LINES);
        assert_eq!((kept[0].0.as_str(), kept[11].0.as_str()), ("8", "19"));
        assert_eq!(largest((0..3).map(line).collect()).len(), 3);
    }

    /// The row of a drive has as many cells as its table has columns.
    #[test]
    fn a_drive_fills_its_row() {
        let table = MECHANISM.tables.iter().find(|t| t.id == "drives").unwrap();
        for turns in [true, false] {
            let drive = Driven {
                name: "Revolute.1".into(),
                turns,
                effort: vec![[0.0, 1.0], [1.0, -2.0]],
                even: 1.5,
                power: vec![[0.0, 0.0], [1.0, 5.0]],
            };
            assert_eq!(drive.row().len(), table.columns.len());
        }
    }
}
