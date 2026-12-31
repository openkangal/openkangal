// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sound a part sends out as numbers, tables, charts and pictures.

use super::super::levels::{telling, Levels};
use super::super::{largest, outside, PASCAL, WATT};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Line, Values, Weight, SENT_SOUND, SOUND_LEVEL, SOUND_SIZE,
    SOUND_VELOCITY,
};
use crate::analysis_fields::{Fields, Skin as Drawn, Step};
use crate::engines::{Computed, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_sound::c64;
use kangal_sound::levels::{a_weighting, of_power, POWER};
use kangal_sound::radiation::{Radiator, Skin, Surface};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Coefficients left out between the frequencies the equation was solved at,
/// beyond which it is told.
const DOUBTFUL: f64 = 0.03;

/// The sound at one frequency; sizes of pressures in MPa, power in mW.
pub(super) struct Heard {
    pub(super) frequency: f64,
    pub(super) power: f64,
    /// At the microphones, the ball, the rings.
    pub(super) points: Vec<f64>,
}

/// What the points are.
pub(super) struct Seen {
    pub(super) microphones: Vec<String>,
    pub(super) ball: Surface,
    /// Points of ball and rings without sound.
    pub(super) hidden: Vec<bool>,
    /// Points of each of the three rings: about Z, X and Y.
    pub(super) ring: usize,
}

pub(super) struct Found<'a> {
    pub(super) in_air: bool,
    pub(super) weighted: bool,
    pub(super) pictures: usize,
    /// Up to which frequencies the skin is good and rough, Hz.
    pub(super) carries: [f64; 2],
    pub(super) doubt: f64,
    pub(super) is_enough: bool,
    /// The lowest natural frequency, and with the push of the fluid when that
    /// is taken, Hz.
    pub(super) lowest_natural: (Option<f64>, Option<f64>),
    pub(super) notes: Vec<String>,
    pub(super) surface: &'a Surface,
    pub(super) skin: &'a Skin,
    pub(super) seen: Seen,
    pub(super) all: Vec<Heard>,
}

/// The skin of the part and the part of the ball that is drawn, together.
struct Picture {
    skin: Arc<Drawn>,
    /// For each of the first nodes, those of the part, the pieces around it.
    around: Vec<Vec<u32>>,
    /// The points of the ball the other nodes are.
    ball: Vec<usize>,
}

impl Found<'_> {
    fn levels(&self) -> Levels {
        Levels {
            in_air: self.in_air,
            weighted: self.weighted,
        }
    }

    fn power_level(&self, h: &Heard) -> f64 {
        let ear = if self.weighted {
            a_weighting(h.frequency)
        } else {
            0.0
        };
        // Of a skin that is at rest nothing goes out.
        of_power((WATT * h.power).max(1e-6 * POWER), POWER) + ear
    }

    fn picture(&self) -> Picture {
        let own = self.surface.points.len();
        let mut around = vec![Vec::new(); own];
        for (t, piece) in self.surface.triangles.iter().zip(&self.skin.of_triangle) {
            if let Some(p) = piece {
                t.iter().for_each(|n| around[*n as usize].push(*p));
            }
        }
        let mut triangles = self.surface.triangles.clone();
        let mut number = vec![u32::MAX; self.seen.ball.points.len()];
        let mut ball = Vec::new();
        for t in &self.seen.ball.triangles {
            triangles.push(t.map(|n| {
                let place = &mut number[n as usize];
                if *place == u32::MAX {
                    *place = (own + ball.len()) as u32;
                    ball.push(n as usize);
                }
                *place
            }));
        }
        let of_ball = ball.iter().map(|n| &self.seen.ball.points[*n]);
        let nodes = self.surface.points.iter().chain(of_ball);
        Picture {
            skin: Arc::new(Drawn {
                nodes: nodes.map(|p| DVec3::from(*p)).collect(),
                triangles,
                parabolic: false,
                faces: Vec::new(),
            }),
            around,
            ball,
        }
    }

    fn step(&self, h: &Heard, r: &Radiator, picture: &Picture) -> Step {
        let mean = |values: &[c64], pieces: &[u32]| {
            let of = |p: &u32| (values[*p as usize], self.skin.pieces[*p as usize].area);
            let sum: f64 = pieces.iter().map(|p| of(p).0.norm() * of(p).1).sum();
            let area: f64 = pieces.iter().map(|p| of(p).1).sum();
            if area > 0.0 {
                sum / area
            } else {
                0.0
            }
        };
        let on_part = |values: &[c64]| -> Vec<f64> {
            picture.around.iter().map(|p| mean(values, p)).collect()
        };
        let mut sizes = on_part(&r.pressure);
        let first = self.seen.microphones.len();
        sizes.extend(picture.ball.iter().map(|n| h.points[first + n]));
        let mut velocity = on_part(&r.velocity);
        velocity.resize(sizes.len(), 0.0);
        let levels = self.levels();
        let level = sizes.iter().map(|p| levels.of(*p, h.frequency)).collect();
        let pascals = sizes.iter().map(|p| p / PASCAL).collect();
        Step {
            at: h.frequency,
            forms: vec![
                FieldValues::plain(&SOUND_LEVEL, level),
                FieldValues::plain(&SOUND_SIZE, pascals),
                FieldValues::plain(&SOUND_VELOCITY, velocity),
            ],
            ..Step::default()
        }
    }

    /// The level around the part at `h`, over the angle, in three planes.
    fn directions(&self, h: &Heard) -> Vec<Line> {
        let balls = self.seen.ball.points.len();
        let first = self.seen.microphones.len();
        let levels = self.levels();
        let names = ["about Z, from X", "about X, from Y", "about Y, from Z"];
        let line = |(k, name): (usize, &str)| {
            let begin = balls + k * self.seen.ring;
            // The first one comes again at the end.
            let points = (0..=self.seen.ring).filter_map(|i| {
                let at = begin + i % self.seen.ring;
                let angle = TAU * i as f64 / self.seen.ring as f64;
                let level = levels.of(h.points[first + at], h.frequency);
                (!self.seen.hidden[at]).then_some([angle, level])
            });
            (name.to_owned(), points.collect())
        };
        let all: Vec<Line> = names.into_iter().enumerate().map(line).collect();
        all.into_iter().filter(|l| !l.1.is_empty()).collect()
    }

    /// The highest level on the ball and the rings.
    fn on_ball(&self, h: &Heard) -> f64 {
        let first = self.seen.microphones.len();
        let own = h.points[first..].iter().zip(&self.seen.hidden);
        let most = own.filter(|p| !p.1).map(|p| *p.0).fold(0.0, f64::max);
        self.levels().of(most, h.frequency)
    }

    fn say(&self, mut out: FormValues, highest: f64) -> FormValues {
        out = outside::say(out, self.carries, highest);
        if !self.is_enough {
            let text = "The Harmonic Response study has too few modes for its highest frequencies: more of \
                        them would swing there.";
            out = out.say(Weight::Warning, text);
        }
        if !(self.doubt <= DOUBTFUL) {
            let text = format!(
                "Between the frequencies the outside was solved at, the sound is uncertain by \
                 about {:.0} %.",
                100.0 * self.doubt
            );
            out = out.say(Weight::Warning, text);
        }
        if self.weighted {
            let text = "All levels are weighted as the ear hears them, dB(A).";
            out = out.say(Weight::Note, text);
        }
        if self.lowest_natural.1.is_none() && !self.in_air {
            let text =
                "The push of the liquid back on the part is left out: a part under a liquid \
                        swings lower and less than this says.";
            out = out.say(Weight::Warning, text);
        }
        out
    }

    /// `on_skin` gives the pressure on the skin at a frequency by its number.
    pub(super) fn computed<'r>(
        self,
        on_skin: impl Fn(usize) -> Result<Radiator<'r>, AnalysisError>,
    ) -> Outcome {
        const NONE: AnalysisError = AnalysisError::BadInput("the range of frequencies");
        let highest = self.all.last().ok_or(NONE)?.frequency;
        let power: Vec<f64> = self.all.iter().map(|h| self.power_level(h)).collect();
        let loudest = largest(&power);
        let shown = telling(&power, self.pictures);
        let picture = self.picture();
        let (mut steps, mut rows) = (Vec::new(), Vec::new());
        for &i in &shown {
            let (h, r) = (&self.all[i], on_skin(i)?);
            steps.push(self.step(h, &r, &picture));
            let efficiency = r.efficiency();
            rows.push(vec![
                FormCell::from(h.frequency),
                FormCell::from(WATT * h.power),
                FormCell::from(power[i]),
                FormCell::from(self.on_ball(h)),
                match efficiency.is_finite() {
                    true => FormCell::from(efficiency),
                    false => FormCell::from("-".to_owned()),
                },
            ]);
        }
        let points = self.all.iter().zip(&power);
        let line = points.map(|(h, l)| [h.frequency, *l]).collect();
        let mut out = FormValues::of(&SENT_SOUND)
            .number("loudest_power", power[loudest])
            .number("most_power", WATT * self.all[loudest].power)
            .number("loudest_at", self.all[loudest].frequency)
            .number("lowest", self.lowest_natural.0.unwrap_or(f64::NAN))
            .number("lowest_pushed", self.lowest_natural.1.unwrap_or(f64::NAN))
            .table("pictures", rows)
            .chart("power", vec![("sound power".to_owned(), line)])
            .chart("directions", self.directions(&self.all[loudest]))
            .first_shown(shown.iter().position(|i| *i == loudest).unwrap_or(0));
        if !self.seen.microphones.is_empty() {
            let levels = self.levels();
            let line = |(m, name): (usize, &String)| -> Line {
                let of = |h: &Heard| [h.frequency, levels.of(h.points[m], h.frequency)];
                (name.clone(), self.all.iter().map(of).collect())
            };
            let lines: Vec<Line> = self.seen.microphones.iter().enumerate().map(line).collect();
            let row = |(name, points): &Line| {
                let own: Vec<f64> = points.iter().map(|p| p[1]).collect();
                let most = points[largest(&own)];
                vec![
                    FormCell::from(name.clone()),
                    FormCell::from(most[1]),
                    FormCell::from(most[0]),
                ]
            };
            out = out.table("microphones", lines.iter().map(row).collect());
            out = out.chart("levels", lines);
        }
        let out = self.say(out, highest);
        let mut notes = self.notes;
        notes.push("the ball around the part is open on one side, to see the part".into());
        Ok(Computed {
            values: Values::Form(out),
            fields: Fields {
                skin: picture.skin,
                steps,
            },
            elements: 0,
            meshes: Vec::new(),
            parts: Parts {
                notes,
                ..Parts::default()
            },
        })
    }
}
