// SPDX-License-Identifier: AGPL-3.0-or-later
//! What antennas on a body send, and its own currents, as numbers, tables,
//! curves and pictures.

use crate::analysis::{
    FieldValues, FormCell, FormValues, Line, Values, Weight, ANTENNA_ON_BODY, OWN_CURRENT,
    SKIN_CURRENT, SKIN_CURRENT_NOW,
};
use crate::analysis_fields::{Fields, Skin as Shown, Step};
use crate::engines::{Computed, Parts};
use crate::forms::room::{cell, text};
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_sound::radiation::Surface;
use kangal_surface_waves::{
    c64, heard, held_out, Around, OwnShape, Sent, Skin, SmallAntenna, LEAST, SHARP,
};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// Below this the pattern is not drawn further, dBi.
const FAINT: f64 = -40.0;
/// Angles of a curve.
const STEPS: usize = 180;
/// From this part of the field on that is left inside a body the result is rough.
const LEFT: f64 = 0.05;
/// Antennas that hand over more than this change each other: the formula is for less.
const MUCH: f64 = 0.1;
/// Antennas whose curves are drawn; the table has all.
const CURVES: usize = 4;

/// The skin as it was meshed and as it was computed.
pub(super) struct Drawn<'a> {
    pub(super) surface: &'a Surface,
    pub(super) faces: Vec<FaceId>,
    pub(super) skin: &'a Skin,
}

/// One antenna with all it makes flow, for 1 A mm.
pub(super) struct Sending {
    name: String,
    antenna: SmallAntenna,
    around: Around,
    alone: Around,
    sent: Sent,
    /// W, of the same antenna with nothing about it, not even the ground.
    free: f64,
}

impl Sending {
    pub(super) fn of(name: String, antenna: SmallAntenna, around: Around) -> Sending {
        Sending {
            name,
            antenna,
            sent: around.sent(),
            alone: Around::alone(around.wave_number, around.ground, &antenna),
            free: kangal_surface_waves::alone(around.wave_number),
            around,
        }
    }

    fn directivity(&self) -> f64 {
        level(self.sent.over_even(self.sent.strongest))
    }

    /// What 1 A mm has to be multiplied with to send `power`.
    fn times(&self, power: f64) -> f64 {
        (power / self.sent.power).sqrt()
    }

    /// The directivity in three planes.
    fn curves(&self, with_name: bool) -> Vec<Line> {
        let planes: [(&str, fn(f64) -> [f64; 3]); 3] = [
            ("Plane X-Z, from Z", |a| [a.sin(), 0.0, a.cos()]),
            ("Plane Y-Z, from Z", |a| [0.0, a.sin(), a.cos()]),
            ("Plane X-Y, from X", |a| [a.cos(), a.sin(), 0.0]),
        ];
        let line = |(plane, way): (&str, fn(f64) -> [f64; 3])| {
            let angles: Vec<f64> = (0..=STEPS)
                .map(|i| TAU * i as f64 / STEPS as f64 - PI)
                .collect();
            let ways: Vec<[f64; 3]> = angles.iter().map(|a| way(*a)).collect();
            let sent = self.around.intensities(&ways);
            let points = angles.into_iter().zip(sent);
            let points = points.map(|(a, u)| [a, level(self.sent.over_even(u)).max(FAINT)]);
            let name = if with_name {
                format!("{}: {plane}", self.name)
            } else {
                plane.to_owned()
            };
            (name, points.collect())
        };
        planes.map(line).into()
    }
}

fn level(v: f64) -> f64 {
    10.0 * v.log10()
}

impl Drawn<'_> {
    /// Values of the triangles that count, at the nodes.
    fn at_nodes(&self, of: &[DVec3]) -> Vec<DVec3> {
        let count = self.surface.points.len();
        let (mut sums, mut areas) = (vec![DVec3::ZERO; count], vec![0.0; count]);
        for ((t, given), v) in self.skin.triangles.iter().zip(&self.skin.given).zip(of) {
            for n in self.surface.triangles[*given as usize] {
                sums[n as usize] += t.area * *v;
                areas[n as usize] += t.area;
            }
        }
        let mean = |(sum, area): (DVec3, f64)| if area > 0.0 { sum / area } else { sum };
        sums.into_iter().zip(areas).map(mean).collect()
    }

    /// The largest and the one at the moment `phase`, of a current of `times` this one.
    fn step(&self, around: &Around, times: f64, phase: f64, at: f64) -> (Step, f64) {
        let turned = |by: f64| -> Vec<DVec3> {
            let by = c64::from_polar(times, by);
            let one = |v: &[c64; 3]| DVec3::from(v.map(|c| (c * by).re));
            self.at_nodes(&around.density.iter().map(one).collect::<Vec<_>>())
        };
        // Of a current that turns round, the long axis of its ellipse.
        let (one, other) = (turned(0.0), turned(-0.5 * PI));
        let longest = |(a, b): (&DVec3, &DVec3)| {
            let (sum, off) = (a.length_squared() + b.length_squared(), 2.0 * a.dot(*b));
            let apart = (a.length_squared() - b.length_squared()).hypot(off);
            (0.5 * (sum + apart)).sqrt()
        };
        let sizes: Vec<f64> = one.iter().zip(&other).map(longest).collect();
        let most = kangal_field::largest(sizes.iter().copied());
        let step = Step {
            at,
            forms: vec![
                FieldValues::plain(&SKIN_CURRENT, sizes),
                FieldValues::directed(&SKIN_CURRENT_NOW, turned(phase)),
            ],
            ..Step::default()
        };
        (step, most)
    }

    fn computed(self, values: FormValues, steps: Vec<Step>) -> Computed {
        let nodes = self.surface.points.iter().map(|p| DVec3::from(*p));
        Computed {
            values: Values::Form(values),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
            fields: Fields {
                skin: Arc::new(Shown {
                    nodes: nodes.collect(),
                    triangles: self.surface.triangles.clone(),
                    parabolic: false,
                    faces: self.faces.iter().map(|f| *f as u32).collect(),
                }),
                steps,
            },
        }
    }
}

/// Is the skin fine enough for the wave?
fn fineness(out: FormValues, skin: &Skin, k: f64) -> FormValues {
    let per_wave = skin.per_wave(k);
    let has = format!("The longest edge of the skin goes {per_wave:.1} times into the wave");
    let (weight, end) = if per_wave >= SHARP {
        (Weight::Good, ", which is enough for a sharp answer.")
    } else if per_wave >= LEAST {
        let end =
            ": the result is rough. 15 are sharp; take smaller elements or a lower frequency.";
        (Weight::Warning, end)
    } else {
        let end = ": do not trust the result. Take smaller elements or a lower frequency.";
        (Weight::Critical, end)
    };
    out.number("per_wave", per_wave).say(weight, has + end)
}

const METAL: &str =
    "All bodies are taken as metal that loses nothing, and as all there is: glass, \
                     tyres, plastics and people that are not drawn are missing in the result.";
const PROOF: &str = "The method was held against the exact waves about a ball. For a whole car, \
                     ship or aircraft there is no open measured answer it was held against: measure \
                     before you rely on it.";

/// What each antenna takes in of what another one sends, in dB; with nothing between them
/// in the second place.
fn pairs(all: &[Sending]) -> (Vec<Vec<FormCell>>, bool) {
    let mut near = false;
    let mut out = Vec::new();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let mut of = |one: &Around, sent: [f64; 2]| {
                let share = heard(one.field(b.antenna.at).0, b.antenna.way, sent);
                near |= share > MUCH;
                Some(level(share)).filter(|v| share <= MUCH && v.is_finite())
            };
            let here = of(&a.around, [a.sent.power, b.sent.power]);
            let alone = Around::alone(a.around.wave_number, None, &a.antenna);
            let open = of(&alone, [a.free, b.free]);
            out.push(vec![text(&a.name), text(&b.name), cell(here), cell(open)]);
        }
    }
    (out, near)
}

/// `power`: W each of them sends. `phase`: the moment of the pictures.
pub(super) fn of_antennas(drawn: Drawn, all: Vec<Sending>, power: f64, phase: f64) -> Computed {
    let k = all[0].around.wave_number;
    let (mut steps, mut rows) = (Vec::new(), Vec::new());
    for (i, a) in all.iter().enumerate() {
        let (step, most) = drawn.step(&a.around, a.times(power), phase, (i + 1) as f64);
        steps.push(step);
        let [x, y, z] = a.sent.way;
        rows.push(vec![
            text(&a.name),
            a.directivity().into(),
            (a.sent.power / a.free).into(),
            z.clamp(-1.0, 1.0).acos().into(),
            y.atan2(x).into(),
            most.into(),
        ]);
    }
    let drawn_curves = all.iter().take(CURVES);
    let curves = drawn_curves.flat_map(|a| a.curves(all.len() > 1)).collect();
    let mut out = FormValues::of(&ANTENNA_ON_BODY)
        .number("directivity", all[0].directivity())
        .number("over_alone", all[0].sent.power / all[0].free)
        .table("on_body_sent", rows)
        .chart("on_body_pattern", curves);
    out = fineness(out, drawn.skin, k);
    let left = all
        .iter()
        .filter_map(|a| held_out(drawn.skin, &a.around, &a.alone));
    if let Some(left) = left.reduce(kangal_field::larger) {
        out = out.number("left_inside", left);
        let has = format!(
            "Inside the bodies {:.1} % of the field is left, where there is none in truth",
            100.0 * left
        );
        out = if left <= LEFT {
            out.say(Weight::Good, has + ": the currents fit.")
        } else {
            let end = ": the currents are rough. Take smaller elements, or move the antenna away \
                       from the skin.";
            out.say(Weight::Warning, has + end)
        };
    }
    if all.len() > 1 {
        let (pairs, near) = pairs(&all);
        out = out.table("on_body_heard", pairs).say(
            Weight::Note,
            "What two antennas hear of each other is the most there can be, with both matched.",
        );
        if near {
            let text =
                "Where there is no value the two hand over more than a tenth and change each \
                        other: that needs an Antenna study with both.";
            out = out.say(Weight::Note, text);
        }
    }
    if all.len() > CURVES {
        let text = format!("The curves are those of the first {CURVES} antennas.");
        out = out.say(Weight::Note, text);
    }
    out = out.say(
        Weight::Note,
        "Each antenna is a short rod with a given current, far smaller than the wave. Power over \
         alone says how much more it sends with the same current than with nothing about it.",
    );
    out = out.say(Weight::Note, METAL).say(Weight::Note, PROOF);
    drawn.computed(out, steps)
}

pub(super) fn of_shapes(drawn: Drawn, shapes: &[OwnShape], k: f64) -> Computed {
    let row = |s: &OwnShape| {
        let stores = match s.value {
            v if v.abs() < 0.1 => "nothing: it resonates",
            v if v > 0.0 => "magnetic energy",
            _ => "electric energy",
        };
        vec![s.value.into(), s.share().into(), text(stores)]
    };
    let step = |(i, s): (usize, &OwnShape)| {
        let own: Vec<DVec3> = s.density.iter().map(|v| DVec3::from(*v)).collect();
        Step {
            at: (i + 1) as f64,
            forms: vec![FieldValues::directed(&OWN_CURRENT, drawn.at_nodes(&own))],
            ..Step::default()
        }
    };
    let steps = shapes.iter().enumerate().map(step).collect();
    let out =
        FormValues::of(&ANTENNA_ON_BODY).table("own_shapes", shapes.iter().map(row).collect());
    let out = fineness(out, drawn.skin, k)
        .say(
            Weight::Note,
            "A share of 1 is a current that keeps going by itself; one far below 1 hardly takes \
             part. Feed the body where the wanted shape has its largest current and the others \
             have little.",
        )
        .say(Weight::Note, METAL)
        .say(Weight::Note, PROOF);
    drawn.computed(out, steps)
}
