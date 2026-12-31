// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the wheel gave, as the numbers, tables and pictures of the study.

use super::Asked;
use crate::analysis::{FormCell, FormValues, ItemId, Line, Values, Weight, WHEEL};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use kangal_analysis::structure::{skin_of, WheelShape, WheelState};
use kangal_analysis::Meshed;
use kangal_rotor::driven_diameter;
use std::sync::Arc;

/// More than this part left of the equations is reported.
const GOOD: f64 = 1e-4;
/// A resonance nearer to the running speed than this part of it is reported.
const CLOSE: f64 = 0.1;

/// The wheel at one speed.
pub(super) struct AtSpeed {
    /// 1/min.
    pub(super) speed: f64,
    pub(super) state: Option<WheelState>,
    pub(super) modes: Vec<WheelShape>,
}

pub(super) struct Found<'a> {
    pub(super) asked: &'a Asked,
    /// By rising speed; at least one.
    pub(super) all: Vec<AtSpeed>,
    /// Against yielding, with the strength at the temperature of the place.
    pub(super) safety: Option<f64>,
}

fn way(runs: i8) -> &'static str {
    match runs {
        0 => "-",
        1.. => "with the turning",
        _ => "against the turning",
    }
}

/// Does something at rest that acts `order` times a turn drive `m` in a wheel
/// of `sectors`? Once a turn runs against the turning, seen from the wheel;
/// beyond half the sectors the wave looks like one the other way.
fn is_driven(m: &WheelShape, order: usize, sectors: usize) -> bool {
    let left = order % sectors;
    let runs = match 2 * left {
        twice if left == 0 || twice == sectors => 0,
        twice if twice < sectors => -1,
        _ => 1,
    };
    driven_diameter(order, sectors) == m.diameters && (m.runs == 0 || runs == 0 || m.runs == runs)
}

impl Found<'_> {
    fn last(&self) -> &AtSpeed {
        self.all.last().expect("a speed was computed")
    }

    /// The speed at which the disturbances of the study shake `m`, 1/min,
    /// with the frequency it has at the running speed.
    fn shaken_at(&self, m: &WheelShape) -> Option<f64> {
        let order = self.asked.order;
        let driven = order > 0 && is_driven(m, order, self.asked.sectors);
        driven.then(|| 60.0 * m.frequency / order as f64)
    }

    /// The resonance nearest to the running speed.
    fn nearest(&self) -> Option<f64> {
        let own = self.last();
        let off = |s: &f64| (s - own.speed).abs();
        let all = own.modes.iter().filter_map(|m| self.shaken_at(m));
        all.min_by(|a, b| off(a).total_cmp(&off(b)))
    }

    /// A row for each step of the pictures.
    fn rows(&self) -> Vec<Vec<FormCell>> {
        let none = || FormCell::from("-".to_owned());
        let own = self.last();
        let state = own.state.as_ref().map(|_| {
            let name = FormCell::from("under load".to_owned());
            vec![name, none(), none(), none(), none()]
        });
        let mode = |m: &WheelShape| {
            vec![
                FormCell::from(m.diameters as f64),
                FormCell::from(m.number as f64),
                FormCell::from(m.frequency),
                FormCell::from(way(m.runs).to_owned()),
                self.shaken_at(m).map_or_else(none, FormCell::from),
            ]
        };
        state
            .into_iter()
            .chain(own.modes.iter().map(mode))
            .collect()
    }

    /// The frequencies over the speed; at rest a pair has one for both ways.
    fn lines(&self) -> Vec<Line> {
        let line = |m: &WheelShape| {
            let same = |o: &&WheelShape| {
                (o.diameters, o.number) == (m.diameters, m.number)
                    && (o.runs == m.runs || o.runs == 0)
            };
            let at = |a: &AtSpeed| Some([a.speed, a.modes.iter().find(same)?.frequency]);
            let mut name = format!("{} waves, {}", m.diameters, m.number);
            if m.runs != 0 {
                name += &format!(", {}", way(m.runs));
            }
            (name, self.all.iter().filter_map(at).collect())
        };
        self.last().modes.iter().map(line).collect()
    }

    fn values(&self) -> FormValues {
        let own = self.last();
        let lowest = own.modes.iter().map(|m| m.frequency).reduce(f64::min);
        let mut out = FormValues::of(&WHEEL)
            .number("lowest", lowest.unwrap_or(f64::NAN))
            .table("modes", self.rows())
            .first_shown(usize::from(own.state.is_some()));
        if let Some(s) = &own.state {
            let most = |all: &mut dyn Iterator<Item = f64>| all.fold(0.0, kangal_field::larger);
            out = out
                .number("max_von_mises", most(&mut s.von_mises.iter().copied()))
                .number(
                    "max_displacement",
                    most(&mut s.displacement.iter().map(|d| d.length())),
                );
        }
        if let Some(safety) = self.safety {
            out = out.number("safety", safety);
        }
        if let Some(speed) = self.nearest() {
            out = out.number("nearest_order", speed);
            let off = speed / own.speed - 1.0;
            if off.abs() < CLOSE {
                let text = format!(
                    "{} disturbances a turn shake the wheel at {speed:.0} 1/min, {:.1} % from the \
                     speed it runs at.",
                    self.asked.order,
                    100.0 * off.abs()
                );
                out = out.say(Weight::Warning, text);
            }
        }
        if self.all.len() > 1 {
            out = out.chart("over_speed", self.lines());
        }
        let states = self.all.iter().filter_map(|a| a.state.as_ref());
        let left = states.map(|s| s.remainder);
        let left = left.chain(self.all.iter().flat_map(|a| &a.modes).map(|m| m.remainder));
        let left = left.fold(0.0, kangal_field::larger);
        if !(left <= GOOD) {
            let text =
                format!("The equations are met only to {left:.1e}: do not trust the numbers.");
            out = out.say(Weight::Warning, text);
        }
        out
    }

    /// `bodies`: the one body, when the analysis lists its bodies.
    pub(super) fn computed(self, job: &Job, meshed: &Meshed, bodies: &[ItemId]) -> Computed {
        let values = Values::Form(self.values());
        let drawn = skin_of(&[meshed]);
        let own = self.all.into_iter().next_back();
        let (state, modes) = own.map_or((None, Vec::new()), |a| (a.state, a.modes));
        let mut steps: Vec<Step> = Vec::new();
        steps.extend(state.map(|s| Step {
            displacement: s.displacement,
            von_mises: s.von_mises,
            stress: s.stress,
            ..Step::default()
        }));
        // Of the two moments of a wave the one that moves more.
        let shape = |m: WheelShape| {
            let size = |v: &[glam::DVec3]| v.iter().map(|d| d.length()).fold(0.0, f64::max);
            let [now, later] = m.shape;
            let more = if size(&now) >= size(&later) {
                now
            } else {
                later
            };
            (m.frequency, more)
        };
        steps.extend(Fields::shapes(modes.into_iter().map(shape)));
        Computed {
            values,
            elements: meshed.elements(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(bodies, &drawn.bodies),
                joints: Vec::new(),
                notes: vec!["one sector is shown".into()],
            },
            fields: Fields {
                skin: Arc::new(Skin {
                    nodes: drawn.nodes,
                    triangles: drawn.triangles,
                    parabolic: job.parabolic(),
                    faces: Vec::new(),
                }),
                steps,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(diameters: usize, runs: i8) -> WheelShape {
        WheelShape {
            diameters,
            number: 1,
            frequency: 600.0,
            runs,
            shape: [Vec::new(), Vec::new()],
            remainder: 0.0,
        }
    }

    /// Eleven vanes before twelve blades make one wave, with the turning;
    /// thirteen make one against it.
    #[test]
    fn vanes_drive_the_waves_their_number_leaves() {
        assert!(is_driven(&wave(1, 1), 11, 12) && !is_driven(&wave(1, -1), 11, 12));
        assert!(is_driven(&wave(1, -1), 13, 12) && !is_driven(&wave(1, 1), 13, 12));
        assert!(is_driven(&wave(0, 0), 24, 12) && is_driven(&wave(6, 0), 6, 12));
        assert!(!is_driven(&wave(2, 0), 11, 12));
    }
}
