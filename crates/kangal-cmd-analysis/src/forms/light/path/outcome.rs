// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a lens does, as the numbers, tables, charts and pictures of the
//! study.

use super::super::drawn::{drawn, Drawn, INKS};
use super::super::given::refused;
use super::errors::Made;
use super::found::Found;
use super::over_field::OverField;
use super::{Asked, Seen};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Line, Settings, Values, Weight, LIGHT_ANGLE, LIGHT_PATH,
};
use crate::analysis_fields::{Fields, Step, Way};
use crate::engines::{BodyOf, Computed, Parts};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_optics::lens::third_order::total;
use kangal_optics::lens::wave::{best_contrast, contrast};
use kangal_optics::lens::{third_order, Sight, Spot, ZERNIKE_NAMES};
use kangal_optics::surface::Ray;
use std::sync::Arc;

/// mm in a nm.
pub(super) const NM: f64 = 1e-6;
/// Points of a curve.
const POINTS: usize = 40;
/// Rays to each side of a fan.
const FAN: usize = 20;
/// A lens whose peak is as high as this is as good as one without errors
/// (W. Strehl's rule after K. Strehl 1902, with the limit of A. Maréchal
/// 1947: a mean square error of a fourteenth of the wavelength).
const SHARP: f64 = 0.8;
/// A face farther than this part of the wavelength from its shape is told of.
const FAR_OFF: f64 = 0.1;
/// Less light than this at the edge of the picture is told of.
const DIM: f64 = 0.5;

pub(super) struct Told<'a> {
    pub(super) s: &'a Settings,
    pub(super) asked: &'a Asked,
    pub(super) found: &'a Found,
    pub(super) sight: &'a Sight<'a>,
    pub(super) bodies: &'a [BodyOf<'a>],
    pub(super) seen: &'a Seen,
    pub(super) errors: Option<&'a Made>,
    /// Are temperatures and displacements in it?
    pub(super) linked: [bool; 2],
}

pub(super) fn text(s: impl Into<String>) -> FormCell {
    FormCell::Text(s.into())
}

/// A number, or `-` where there is none.
pub(super) fn cell(v: f64) -> FormCell {
    if v.is_finite() {
        v.into()
    } else {
        text("-")
    }
}

pub(super) fn degrees(angle: f64) -> String {
    format!("{:.2}\u{b0}", angle.to_degrees())
}

impl Told<'_> {
    fn lines(&self) -> f64 {
        self.s.get("lines")
    }

    fn spots(&self) -> Vec<Option<Spot>> {
        let all = self.seen.bundles.iter();
        all.map(|b| b.spot(self.seen.plane).ok()).collect()
    }

    /// The smallest spot light of the main colour can make: the radius of the
    /// first dark ring (G. Airy 1835).
    fn point_limit(&self) -> f64 {
        0.61 * self.asked.nm[0] * NM / self.sight.first.image_aperture
    }

    fn contrast_at(&self, field: usize, lines: f64, axis: usize) -> f64 {
        let (waves, rays) = (&self.seen.waves[field], &self.seen.bundles[field]);
        if waves.is_empty() {
            return f64::NAN;
        }
        contrast(waves, rays, self.seen.plane, lines, axis)
    }

    fn numbers(&self, spots: &[Option<Spot>]) -> FormValues {
        let first = &self.sight.first;
        let surfaces = &self.found.system.surfaces;
        let ahead = if self.found.comes_out_ahead() {
            1.0
        } else {
            -1.0
        };
        let start = surfaces[0].place;
        let last = surfaces[surfaces.len() - 1].place;
        let behind = |z: f64| ahead * (z - last);
        let worst = spots.iter().flatten().map(|s| s.radius);
        let axis = &self.seen.bundles[0];
        let light: f64 = axis.ends.iter().map(|e| e.light).sum();
        let mut out = FormValues::of(&LIGHT_PATH)
            .number("focal_length", first.focal)
            .number("image_place", behind(self.seen.plane))
            .number("back_focus", behind(first.back_focus))
            .number("front_principal", first.front_principal - start)
            .number("back_principal", behind(first.back_principal))
            .number("f_number", first.f_number)
            .number("pupil", 2.0 * first.pupil)
            .number("worst_spot", worst.fold(f64::NAN, f64::max))
            .number("point_limit", self.point_limit())
            .number("passes", 100.0 * light / axis.sent_light)
            .number("contrast", self.contrast_at(0, self.lines(), 0));
        if let Some(s) = &spots[0] {
            out = out.number("axis_spot", s.radius);
        }
        if let Some(w) = self.seen.waves[0].iter().find(|w| w.nm == self.asked.nm[0]) {
            out = out.number("wave_error", w.error).number("peak", w.peak);
        }
        if let Some(e) = self.errors {
            out = out.number("expected_spot", e.expected);
            out = out.number("ninety_spot", e.of_most().unwrap_or(f64::NAN));
        }
        out
    }

    fn surfaces(&self) -> Vec<Vec<FormCell>> {
        let system = &self.found.system;
        let main = &self.sight.colours[0];
        let row = |(i, s): (usize, &kangal_optics::lens::Surface)| {
            let next = system.surfaces.get(i + 1).map_or(f64::NAN, |n| n.place);
            let medium = &system.media[i + 1];
            let what = match (s.mirror, medium.is_air()) {
                (true, _) => "mirror",
                (false, true) => "air",
                _ => medium.name.as_str(),
            };
            vec![
                text(&self.found.met[i].name),
                cell(s.shape.radius()),
                cell((next - s.place).abs()),
                text(what),
                cell(main.indices[i + 1]),
                cell(2.0 * s.clear),
                cell(s.shape.conic),
                cell(self.found.met[i].fit),
            ]
        };
        system.surfaces.iter().enumerate().map(row).collect()
    }

    fn spot_rows(&self, spots: &[Option<Spot>]) -> Vec<Vec<FormCell>> {
        let row = |(k, spot): (usize, &Option<Spot>)| {
            let waves = &self.seen.waves[k];
            let wave = waves.iter().find(|w| w.nm == self.asked.nm[0]);
            let of = |f: fn(&Spot) -> f64| cell(spot.as_ref().map_or(f64::NAN, f));
            vec![
                cell(self.asked.angles[k]),
                of(|s| s.middle[1]),
                of(|s| s.radius),
                of(|s| s.farthest),
                cell(spot.as_ref().map_or(0.0, |s| 100.0 * s.through)),
                cell(wave.map_or(f64::NAN, |w| w.error)),
                cell(wave.map_or(f64::NAN, |w| w.peak)),
            ]
        };
        spots.iter().enumerate().map(row).collect()
    }

    /// The third-order sums, in wavelengths of the main colour.
    fn sums(&self) -> Option<Vec<Vec<FormCell>>> {
        let nm = &self.asked.nm;
        let short = nm.get(1).copied().unwrap_or(nm[0]);
        let long = nm.get(2).copied().unwrap_or(nm[0]);
        let angle = self.asked.angles.last().copied().unwrap_or(0.0);
        let (first, beam) = (&self.sight.first, &self.asked.beam);
        let colours = [nm[0], short, long];
        let all = third_order(&self.found.system, first, beam, angle, colours).ok()?;
        let row = |name: &str, sums: &[f64; 7]| {
            let numbers = sums.iter().map(|v| cell(v / (nm[0] * NM)));
            std::iter::once(text(name)).chain(numbers).collect()
        };
        let mut out: Vec<Vec<FormCell>> = (all.iter().zip(&self.found.met))
            .map(|(sums, met)| row(&met.name, sums))
            .collect();
        out.push(row("All", &total(&all)));
        Some(out)
    }

    /// The wave taken apart, on the axis and at the edge.
    fn parts(&self) -> Option<Vec<Vec<FormCell>>> {
        let of = |field: usize| self.seen.waves[field].first()?.parts();
        let axis = of(0)?;
        let last = self.seen.waves.len() - 1;
        let edge = (last > 0).then(|| of(last)).flatten();
        let row = |(k, name): (usize, &&str)| {
            let edge = edge.as_ref().and_then(|e| e.get(k)).copied();
            vec![
                text(*name),
                cell(axis.get(k).copied().unwrap_or(f64::NAN)),
                cell(edge.unwrap_or(f64::NAN)),
            ]
        };
        // The mean says nothing.
        Some(ZERNIKE_NAMES.iter().enumerate().skip(1).map(row).collect())
    }

    fn effects(&self, made: &Made) -> Vec<Vec<FormCell>> {
        let mut all: Vec<_> = made.effects.iter().collect();
        all.sort_by(|a, b| b.worse(made.sound).total_cmp(&a.worse(made.sound)));
        let row = |e: &&kangal_optics::lens::tolerance::Effect| {
            vec![
                text(&self.found.met[e.surface].name),
                text(e.what.name()),
                cell(e.radii[0]),
                cell(e.radii[1]),
            ]
        };
        all.iter().map(row).collect()
    }

    fn contrast_chart(&self) -> Vec<Line> {
        let most = 2.0 * self.lines();
        let at = |k: usize| most * k as f64 / POINTS as f64;
        let mut out: Vec<Line> = Vec::new();
        if let Some(w) = self.seen.waves[0].first() {
            let best = |k| [at(k), best_contrast(at(k) / w.limits[0])];
            let line = (0..=POINTS).map(best).collect();
            out.push(("as good as light allows".into(), line));
        }
        for (field, angle) in self.asked.angles.iter().enumerate() {
            if self.seen.waves[field].is_empty() {
                continue;
            }
            for (axis, name) in ["upright", "level"].into_iter().enumerate() {
                // Both are the same on the axis of a sound lens.
                if field == 0 && axis == 1 {
                    continue;
                }
                let of = |k| [at(k), self.contrast_at(field, at(k), axis)];
                let line = (0..=POINTS).map(of).collect();
                out.push((format!("{} {name}", degrees(*angle)), line));
            }
        }
        out
    }

    /// The fans of the main colour for each angle, and of the others on the
    /// axis: upright, level.
    fn fans(&self) -> [Vec<Line>; 2] {
        let mut out = [Vec::new(), Vec::new()];
        let last = self.asked.angles.len() - 1;
        for (field, angle) in self.asked.angles.iter().enumerate() {
            for (k, nm) in self.asked.nm.iter().enumerate() {
                if k > 0 && field != last {
                    continue;
                }
                let Ok(fan) = self.sight.fan(*angle, k, self.seen.plane, FAN) else {
                    continue;
                };
                let name = format!("{}, {nm:.0} nm", degrees(*angle));
                out[0].push((name.clone(), fan.upright));
                out[1].push((name, fan.level));
            }
        }
        out
    }

    fn gathered(&self) -> Vec<Line> {
        let all = self.asked.angles.iter().zip(&self.seen.bundles);
        let line = |(angle, b): (&f64, &kangal_optics::lens::Bundle)| {
            let own = b.gathered(self.seen.plane, POINTS).ok()?;
            Some((degrees(*angle), own))
        };
        all.filter_map(line).collect()
    }

    fn trials(made: &Made) -> Vec<Line> {
        let all = made.trials.iter().filter(|r| r.is_finite());
        let count = made.trials.len() as f64;
        let line = all.enumerate();
        let line = line.map(|(k, r)| [*r, (k + 1) as f64 / count]).collect();
        vec![("lenses by chance".into(), line)]
    }

    fn said(&self, mut out: FormValues, spots: &[Option<Spot>]) -> FormValues {
        let limit = self.point_limit();
        let axis = spots[0].as_ref().map_or(f64::NAN, |s| s.radius);
        let peak = out.numbers.get("peak").and_then(|v| v.first()).copied();
        out = match peak {
            Some(p) if p >= SHARP => out.say(
                Weight::Good,
                format!(
                    "On the axis the lens is as sharp as light allows: the peak of a point is {:.0} % of that of a lens without errors.",
                    100.0 * p
                ),
            ),
            _ if axis > limit => out.say(
                Weight::Note,
                format!(
                    "On the axis the errors of the lens make the spot {:.1} times as large as light alone would.",
                    axis / limit
                ),
            ),
            _ => out,
        };
        if let (Some(edge), true) = (spots.last(), spots.len() > 1) {
            let through = edge.as_ref().map_or(0.0, |s| s.through);
            if through < DIM {
                let text = format!(
                    "At the edge of the picture only {:.0} % of the light comes through: rims stand in its way.",
                    100.0 * through
                );
                out = out.say(Weight::Warning, text);
            }
        }
        let allowed = FAR_OFF * self.asked.nm[0] * NM;
        for m in self.found.met.iter().filter(|m| m.fit > allowed) {
            let text = format!(
                "{} is not exactly round about the axis, or its shape is not smooth: up to {:.1} nm lie between it and the shape computed with.",
                m.name,
                m.fit / NM
            );
            out = out.say(Weight::Warning, text);
        }
        if let Some(e) = self.errors {
            if let Some(most) = e.of_most() {
                let text = if most.is_finite() {
                    format!(
                        "With these errors nine of ten lenses have spots up to {:.1} times as large as the lens without any.",
                        most / e.sound
                    )
                } else {
                    "With these errors no light comes through more than one of ten lenses.".into()
                };
                out = out.say(Weight::Note, text);
            }
            if let Some(l) = &e.limits {
                let (weight, kept) = match l.of_most <= l.allowed {
                    true => (Weight::Good, "keep"),
                    false => (Weight::Warning, "do not keep"),
                };
                let text = format!(
                    "Lenses made within the limits {kept} the radius allowed: nine of ten have spots up to {:.4} mm, {:.4} mm are allowed.",
                    l.of_most, l.allowed
                );
                out = out.say(weight, text);
            }
        }
        out
    }

    fn notes(&self) -> Vec<String> {
        let mut out = self.found.notes.clone();
        let stop = &self.found.met[self.found.system.stop].name;
        out.push(format!("the beam is limited at {stop}"));
        let [warm, bent] = self.linked;
        if bent && !self.found.system.mounts.is_empty() {
            out.push("what stands beside the lenses is counted where it was drawn, not where it was moved to".into());
        }
        if warm || bent {
            out.push("stress in the glass changes its index too, which is not counted".into());
        }
        out
    }

    /// How steeply the light of the main colour on the axis meets the faces:
    /// for each surface by the distance from the axis.
    fn steepness(&self) -> Vec<Vec<[f64; 2]>> {
        let system = &self.found.system;
        let mut out = vec![vec![[0.0, 0.0]]; system.surfaces.len()];
        let colour = &self.sight.colours[0];
        for k in 1..=FAN {
            let up = k as f64 / FAN as f64;
            let Some(ray) = self.sight.ray(0.0, [0.0, up], colour) else {
                continue;
            };
            let Ok(path) = system.trace(&ray, colour) else {
                continue;
            };
            let mut before = ray.at;
            for (i, p) in path.points.iter().enumerate() {
                let r = p.x.hypot(p.y);
                let along = Ray::new(before, *p - before).along;
                before = *p;
                let Some((_, slope)) = system.surfaces[i].shape.height_and_slope(r) else {
                    continue;
                };
                let normal = DVec3::new(-slope * p.x, -slope * p.y, r).normalize_or(DVec3::Z);
                out[i].push([r, along.dot(normal).abs().min(1.0).acos()]);
            }
        }
        for own in &mut out {
            own.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        out
    }

    fn field(&self, on: &Drawn) -> Vec<f64> {
        let by_surface = self.steepness();
        let of = |(p, place): (&DVec3, &(usize, usize))| {
            let i = self.found.met.iter().position(|m| m.faces.contains(place));
            let Some(i) = i else { return 0.0 };
            let p = self.found.axis.local(*p);
            between(&by_surface[i], p.x.hypot(p.y))
        };
        on.skin.nodes.iter().zip(&on.on).map(of).collect()
    }

    fn ways(&self) -> Vec<Way> {
        let count = self.s.count("rays");
        let mut out = Vec::new();
        for (field, angle) in self.asked.angles.iter().enumerate() {
            for k in 0..count {
                let up = match count {
                    1 => 0.0,
                    n => 2.0 * k as f64 / (n - 1) as f64 - 1.0,
                };
                // Just inside the rim, or rounding stops it.
                let pupil = [0.0, 0.999 * up];
                let points = self.sight.drawn(*angle, pupil, 0, self.seen.plane);
                if points.len() > 1 {
                    let world = |p: DVec3| self.found.axis.world(p);
                    out.push(Way {
                        points: points.into_iter().map(world).collect(),
                        colour: INKS[field % INKS.len()],
                    });
                }
            }
        }
        out
    }

    pub(super) fn computed(&self) -> Result<Computed, AnalysisError> {
        let bodies = self.bodies;
        let field = OverField::of(self);
        let spots = self.spots();
        let [upright, level] = self.fans();
        let mut values = (self.numbers(&spots))
            .table("surfaces", self.surfaces())
            .table("spots", self.spot_rows(&spots))
            .chart("contrast", self.contrast_chart())
            .chart("upright", upright)
            .chart("level", level)
            .chart("gathered", self.gathered());
        if let Some(rows) = self.sums() {
            values = values.table("sums", rows);
        }
        if let Some(rows) = self.parts() {
            values = values.table("parts", rows);
        }
        if let Some(made) = self.errors {
            values = values
                .table("effects", self.effects(made))
                .chart("trials", Told::trials(made));
            if let Some(limits) = &made.limits {
                let name = |i: usize| self.found.met[i].name.clone();
                values = values
                    .table("limits", limits.rows(&name, self.asked.nm[0]))
                    .number("limited_spot", limits.of_most);
            }
        }
        let values = field.put(self, values);
        let values = self.by_laser(values).map_err(refused)?;
        let values = self.said(values, &spots);
        let on = drawn(bodies);
        let step = Step {
            forms: vec![FieldValues::plain(&LIGHT_ANGLE, self.field(&on))],
            ways: self.ways(),
            ..Step::default()
        };
        Ok(Computed {
            values: Values::Form(values),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts {
                bodies: on.bodies,
                joints: Vec::new(),
                notes: self.notes(),
            },
            fields: Fields {
                skin: Arc::new(on.skin),
                steps: vec![step],
            },
        })
    }
}

/// The value at `x` of a curve by rising x; 0 beyond its end.
fn between(curve: &[[f64; 2]], x: f64) -> f64 {
    let next = curve.partition_point(|p| p[0] < x);
    let Some(b) = curve.get(next) else {
        return 0.0;
    };
    let Some(a) = next.checked_sub(1).map(|i| curve[i]) else {
        return b[1];
    };
    a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_is_straight_between_its_points_and_ends() {
        let curve = [[0.0, 0.0], [1.0, 0.2], [2.0, 0.6]];
        assert_eq!(between(&curve, 0.0), 0.0);
        assert!((between(&curve, 1.5) - 0.4).abs() < 1e-12);
        assert_eq!(between(&curve, 2.0), 0.6);
        assert_eq!(between(&curve, 2.1), 0.0);
    }
}
