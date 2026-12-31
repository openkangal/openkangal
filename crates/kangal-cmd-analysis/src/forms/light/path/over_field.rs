// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the picture changes from its middle to its edge, what stops the light
//! on the way there, and the image of a point.

use super::outcome::{cell, degrees, text, Told};
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight};
use kangal_optics::lens::field::Brightness;
use kangal_optics::lens::{even_places, image_of_point, Lost, Rule};

/// Pieces a curve over the field has at least.
const PIECES: usize = 10;
/// Rings of rays to find what stops the light.
const RINGS: usize = 12;
/// Points of a curve of light within a circle, and planes looked at to each
/// side of the picture.
const POINTS: usize = 50;
const PLANES: i32 = 16;
/// The part of a pupil a body has to take before it is told of.
const TAKES: f64 = 0.02;

/// The picture under one angle.
struct At {
    angle: f64,
    height: f64,
    /// Percent.
    off_place: f64,
    /// From the picture plane along the light: sagittal, tangential.
    foci: [f64; 2],
    brightness: Option<Brightness>,
}

pub(super) struct OverField {
    /// Even steps; the angles asked for are among them.
    all: Vec<At>,
    /// So many steps lie from one asked angle to the next.
    each: usize,
    /// By asked angle: what stops light, and the part of the rays, percent.
    stopped: Vec<Vec<(String, f64)>>,
}

fn rule(s: &Settings) -> Rule {
    match s.chosen("rule") {
        "angle" => Rule::Angle,
        "half_angle" => Rule::HalfAngle,
        "sine" => Rule::Sine,
        _ => Rule::Tangent,
    }
}

impl OverField {
    pub(super) fn of(told: &Told) -> OverField {
        let (asked, sight, plane) = (told.asked, told.sight, told.seen.plane);
        let gaps = asked.angles.len() - 1;
        let each = PIECES.div_ceil(gaps.max(1)).max(1);
        let edge = asked.angles[gaps];
        let angles: Vec<f64> = match gaps {
            0 => vec![0.0],
            _ => {
                let count = gaps * each;
                let part = |k: usize| edge * k as f64 / count as f64;
                (0..=count).map(part).collect()
            }
        };
        let ahead = if told.found.comes_out_ahead() {
            1.0
        } else {
            -1.0
        };
        let bright = sight.brightness(&angles, plane);
        let at = |(angle, brightness): (&f64, Option<Brightness>)| {
            let foci = sight.foci(*angle);
            At {
                angle: *angle,
                height: sight.height(*angle, plane).unwrap_or(f64::NAN),
                off_place: (sight.distortion(*angle, plane, rule(told.s))).unwrap_or(f64::NAN),
                foci: foci.map_or([f64::NAN; 2], |f| f.map(|z| ahead * (z - plane))),
                brightness,
            }
        };
        let places = even_places(RINGS);
        let stopped = |angle: &f64| {
            let all = sight.stopped(*angle, &places).into_iter();
            let part = |n: usize| 100.0 * n as f64 / places.len() as f64;
            all.map(|(why, n)| (by_what(told, why), part(n))).collect()
        };
        OverField {
            all: angles.iter().zip(bright).map(at).collect(),
            each,
            stopped: asked.angles.iter().map(stopped).collect(),
        }
    }

    /// Of the angles asked for.
    fn asked(&self) -> impl Iterator<Item = &At> {
        self.all.iter().step_by(self.each)
    }

    fn line(&self, name: &str, of: impl Fn(&At) -> f64) -> Line {
        let points = self.all.iter().map(|a| [a.angle, of(a)]);
        let points = points.filter(|p| p[1].is_finite()).collect();
        (name.to_owned(), points)
    }

    /// Adds what it found to the results.
    pub(super) fn put(&self, told: &Told, mut out: FormValues) -> FormValues {
        let light = |a: &At| a.brightness.map_or(f64::NAN, |b| 100.0 * b.light);
        let row = |a: &At| -> Vec<FormCell> {
            vec![
                cell(a.angle),
                cell(a.height),
                cell(a.off_place),
                cell(a.foci[0]),
                cell(a.foci[1]),
                cell(light(a)),
            ]
        };
        out = out.table("field", self.asked().map(row).collect());
        if let Some(edge) = self.all.last().filter(|a| a.angle > 0.0) {
            out = out
                .number("distortion", edge.off_place)
                .number("edge_light", light(edge))
                .chart(
                    "curved",
                    vec![
                        self.line("level", |a| a.foci[0]),
                        self.line("upright", |a| a.foci[1]),
                    ],
                )
                .chart("placed", vec![self.line("middle ray", |a| a.off_place)])
                .chart(
                    "bright",
                    vec![
                        self.line("this lens", |a| light(a) / 100.0),
                        self.line("a lens whose beam stays round", |a| a.angle.cos().powi(4)),
                    ],
                );
        }
        out = self.put_stopped(told, out);
        self.put_points(told, out)
    }

    fn put_stopped(&self, told: &Told, mut out: FormValues) -> FormValues {
        let mut rows = Vec::new();
        for (angle, all) in told.asked.angles.iter().zip(&self.stopped) {
            for (what, part) in all {
                rows.push(vec![cell(*angle), text(what.as_str()), cell(*part)]);
            }
        }
        if !rows.is_empty() {
            out = out.table("stopped", rows);
        }
        // The stop limits the beam; what does so before it is another stop.
        if let Some((what, part)) = self.stopped[0].first() {
            let axis = &told.found.crossed;
            // The holder of a mirror in the middle does so by its nature.
            let in_middle = axis.iter().any(|h| told.bodies[h.face.0].name == what);
            if *part > 100.0 * TAKES && !in_middle {
                let text = format!(
                    "On the axis {what} stops {part:.0} % of the beam: the beam is wider than the lens lets through, or {what} is the stop and wants an Aperture Stop."
                );
                out = out.say(Weight::Warning, text);
            }
        }
        out
    }

    fn put_points(&self, told: &Told, mut out: FormValues) -> FormValues {
        let (mut points, mut focus) = (Vec::new(), Vec::new());
        for (angle, waves) in told.asked.angles.iter().zip(&told.seen.waves) {
            if let Some(image) = image_of_point(waves) {
                points.push((degrees(*angle), image.gathered(POINTS)));
            }
            let Some(main) = waves.iter().find(|w| w.nm == told.asked.nm[0]) else {
                continue;
            };
            // Four times λ·N² to each side.
            let step = 2.0 * main.depth() / f64::from(PLANES);
            let at = |k: i32| {
                let moved = step * f64::from(k);
                [moved, main.peak_at(moved)]
            };
            if step.is_finite() && !main.is_coarse() {
                focus.push((degrees(*angle), (-PLANES..=PLANES).map(at).collect()));
            }
        }
        let main = told.seen.waves[0].first();
        if let Some(w) = main.filter(|w| w.nm == told.asked.nm[0]) {
            out = out.number("focus_depth", w.depth());
        }
        if !points.is_empty() {
            out = out.chart("point", points);
        }
        if !focus.is_empty() {
            out = out.chart("focus", focus);
        }
        out
    }
}

/// The name of what stops a ray.
fn by_what(told: &Told, why: Lost) -> String {
    let surface = |i: usize| told.found.met[i].name.as_str();
    match why {
        Lost::Rim(i) => format!("the rim of {}", surface(i)),
        Lost::Past(i) => format!("{}, which it passes by", surface(i)),
        Lost::Reflected(i) => format!("{}, which reflects it whole", surface(i)),
        Lost::Mount(b) => told.bodies[b].name.to_owned(),
    }
}
