// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves on round bars that stand or lie in water (docs/design/frame-case.md, "Sea
//! Waves"): cut into short stretches, each pushed by the water that passes it (Morison).
//! One wave meets all bars at one moment, so where its crest is, is found for the whole.

use super::BarPart;
use crate::AnalysisError;
use glam::DVec3;
use kangal_float::train::{Law, Train};
use kangal_shell::Section;
use std::f64::consts::{PI, TAU};

/// m in a mm, and mm in a m.
const MM: f64 = 1e-3;
/// Stretches of a straight piece, and of a whole bar at least.
const CUTS: f64 = 400.0;
/// A bar wider than this part of the wave throws it back.
const WIDE: f64 = 0.2;
/// The radii of a round section are one but for this part.
const ROUND: f64 = 0.01;
/// Places of the crest that are tried, and rounds to come nearer to the best.
const TRIED: usize = 360;
const NEARER: usize = 60;

/// The moment that is computed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Crest {
    /// All bars together are pushed hardest along the wave.
    Push,
    /// The pushes along the wave, times their height above the ground, are largest.
    Tip,
    /// The crest is so far along the wave from the origin, mm.
    At(f64),
}

/// Even waves, with still water and a level ground.
#[derive(Clone, Debug, PartialEq)]
pub struct SeaWaves {
    /// What it is called in messages.
    pub name: String,
    pub up: DVec3,
    /// The way it runs, square to `up`.
    pub along: DVec3,
    /// The height of the still water along `up`, mm.
    pub level: f64,
    pub train: Train,
    pub law: Law,
    pub crest: Crest,
}

/// Waves at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveNow {
    pub waves: SeaWaves,
    /// Along the wave from the origin, mm.
    pub crest: f64,
    /// On all bars, N, and that along the wave times its height above the ground, N·mm.
    pub push: DVec3,
    pub tips: f64,
}

/// A short piece of a bar in the water, mm.
struct Stretch {
    at: DVec3,
    along: DVec3,
    length: f64,
    diameter: f64,
}

/// The diameter of a round section; `None`: it is not round. The corners of its outline lie a
/// little outside, so that it has the area of the circle, and the diameter is that of the area.
fn diameter(section: &Section) -> Option<f64> {
    let outer = section.outline.first()?;
    let radii = outer.iter().map(|p| p[0].hypot(p[1]));
    let (low, high) = radii.fold((f64::INFINITY, 0.0f64), |(l, h), r| (l.min(r), h.max(r)));
    let next = outer.iter().cycle().skip(1);
    let twice: f64 = (outer.iter().zip(next))
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum();
    (high > 0.0 && low > (1.0 - ROUND) * high).then(|| (2.0 * twice.abs() / PI).sqrt())
}

impl SeaWaves {
    fn refuse<T>(&self, why: impl std::fmt::Display) -> Result<T, AnalysisError> {
        Err(AnalysisError::Condition(format!("{}: {why}", self.name)))
    }

    fn check(&self) -> Result<(), AnalysisError> {
        let (t, l) = (&self.train, &self.law);
        let positive = |v: f64| v > 0.0 && v.is_finite();
        let there = |v: f64| v >= 0.0 && v.is_finite();
        let sound = [t.deep, t.height, t.period, t.g, l.density];
        let square = self.up.is_normalized()
            && self.along.is_normalized()
            && self.up.dot(self.along).abs() < 1e-6;
        if !sound.into_iter().all(positive) || !there(l.drag) || !there(l.inertia) || !square {
            return self.refuse("a number of the wave is not usable");
        }
        if t.breaks() {
            let long = TAU / t.wave_number();
            return self.refuse(format!(
                "so high a wave breaks: it can be {:.2} m high in water of this depth with a \
                 length of {long:.1} m",
                (0.78 * t.deep).min(0.14 * long)
            ));
        }
        Ok(())
    }

    /// The bar of `part` between the ground and the level.
    fn stretches(&self, part: &BarPart, k: f64) -> Result<Vec<Stretch>, AnalysisError> {
        let way = &part.shape.way;
        let whole = part.shape.length();
        let ground = self.level - self.train.deep / MM;
        let mut out = Vec::new();
        for (n, ends) in way.points.windows(2).enumerate() {
            let [low, high] = [ends[0], ends[1]].map(|p| p.dot(self.up));
            let rise = high - low;
            // The part of the piece that is in the water.
            let (mut from, mut to) = (0.0f64, 1.0f64);
            if rise.abs() > 1e-9 {
                let [a, b] = [ground, self.level].map(|h| (h - low) / rise);
                (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
            } else if low < ground || low > self.level {
                continue;
            }
            if to <= from {
                continue;
            }
            let section = &way.sections[n.min(way.sections.len() - 1)];
            let Some(diameter) = diameter(section) else {
                return self.refuse(format!(
                    "{} is in the water and is not round: what a wave does to other sections \
                     is known from trials only",
                    part.name
                ));
            };
            if diameter * MM > WIDE * TAU / k {
                return self.refuse(format!(
                    "{} is wider than a fifth of the wave, which it throws back: take the hand \
                     calculation of a wide pile",
                    part.name
                ));
            }
            let way = ends[1] - ends[0];
            let length = way.length();
            let cuts = (CUTS * length / whole).ceil().max(4.0) as usize;
            let part = (to - from) / cuts as f64;
            out.extend((0..cuts).map(|i| Stretch {
                at: ends[0] + way * (from + (i as f64 + 0.5) * part),
                along: way / length,
                length: length * part,
                diameter,
            }));
        }
        Ok(out)
    }

    /// The push on a stretch with the crest `crest` mm along the wave, N.
    fn push(&self, k: f64, s: &Stretch, crest: f64) -> DVec3 {
        let turn = k * MM * (s.at.dot(self.along) - crest);
        let up = MM * (s.at.dot(self.up) - self.level);
        let water = self.train.at(k, up, turn);
        let of = |v: [f64; 2]| self.along * v[0] + self.up * v[1];
        let (speed, change) = (of(water.speed), of(water.change));
        let own = (self.law).push(s.diameter * MM, s.along, speed, change);
        own * (s.length * MM)
    }

    fn whole(&self, k: f64, all: &[Stretch], crest: f64) -> (DVec3, f64) {
        let ground = self.level - self.train.deep / MM;
        let mut out = (DVec3::ZERO, 0.0);
        for s in all {
            let push = self.push(k, s, crest);
            out.0 += push;
            out.1 += push.dot(self.along) * (s.at.dot(self.up) - ground);
        }
        out
    }

    /// Finds where the crest is.
    pub fn settle(self, parts: &[BarPart]) -> Result<WaveNow, AnalysisError> {
        self.check()?;
        let k = self.train.wave_number();
        let mut all = Vec::new();
        for part in parts {
            all.extend(self.stretches(part, k)?);
        }
        if all.is_empty() {
            return self.refuse("no bar is between the ground and the still water");
        }
        let long = TAU / k / MM;
        let size = |crest: f64| match self.crest {
            Crest::Tip => self.whole(k, &all, crest).1,
            _ => self.whole(k, &all, crest).0.dot(self.along),
        };
        let crest = match self.crest {
            Crest::At(crest) => crest,
            _ => {
                let step = long / TRIED as f64;
                let tried = (0..TRIED).map(|i| i as f64 * step);
                let sizes = tried.map(|c| (c, size(c)));
                let best = sizes.max_by(|a, b| a.1.total_cmp(&b.1));
                let (mut low, mut high) = best.map_or((0.0, long), |b| (b.0 - step, b.0 + step));
                for _ in 0..NEARER {
                    let third = (high - low) / 3.0;
                    match size(low + third) < size(high - third) {
                        true => low += third,
                        false => high -= third,
                    }
                }
                0.5 * (low + high)
            }
        };
        let (push, tips) = self.whole(k, &all, crest);
        Ok(WaveNow {
            waves: self,
            crest,
            push,
            tips,
        })
    }
}

impl WaveNow {
    /// The pushes on one bar with their places, N and mm.
    pub(super) fn on(&self, part: &BarPart) -> Result<Vec<(DVec3, DVec3)>, AnalysisError> {
        let k = self.waves.train.wave_number();
        let all = self.waves.stretches(part, k)?;
        let one = |s: Stretch| (s.at, self.waves.push(k, &s, self.crest));
        Ok(all.into_iter().map(one).collect())
    }

    /// What is worth knowing, in words.
    pub fn told(&self) -> String {
        let w = &self.waves;
        let long = TAU / w.train.wave_number();
        let moment = match w.crest {
            Crest::Push => "the moment of the largest push along it",
            Crest::Tip => "the moment it tips the bars hardest",
            Crest::At(_) => "the moment asked for",
        };
        format!(
            "{}: a wave of {long:.2} m, at {moment}, with its crest {:.1} mm along it from the \
             origin; it pushes with {:.6} N along it and {:.6} N upwards, and with {:.6} N m \
             about the ground. What stands above the still water is not pushed",
            w.name,
            self.crest,
            self.push.dot(w.along),
            self.push.dot(w.up),
            self.tips * MM
        )
    }
}
