// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a bent path does with light, as the numbers, tables and pictures of
//! the study.

use super::super::drawn::{drawn, INKS};
use super::super::given::Placed;
use super::beam::{across, spot};
use super::Known;
use crate::analysis::{FieldValues, FormCell, FormValues, Values, Weight, LIGHT_ANGLE, LIGHT_BENT};
use crate::analysis_fields::{Fields, Step, Way};
use crate::engines::{BodyOf, Computed, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_optics::path::{ghosts, swung, BentPath, Ghost, Walk};
use kangal_optics::surface::Ray;
use std::sync::Arc;

const PERCENT: f64 = 100.0;
/// The two foci count as one when they are no farther apart than this part
/// of their distance.
const ROUND: f64 = 1e-4;
/// More of the light than this on other ways is told as a warning.
const ASTRAY: f64 = 0.01;
/// A ghost brighter than this part of the picture is told in words.
const BRIGHT: f64 = 1e-3;
/// A face farther than this part of the wavelength from its shape is told of.
const FAR_OFF: f64 = 0.1;
const NM: f64 = 1e-6;

fn text(s: impl Into<String>) -> FormCell {
    FormCell::Text(s.into())
}

fn cell(v: f64) -> FormCell {
    if v.is_finite() {
        v.into()
    } else {
        text("-")
    }
}

fn between(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}

impl Known<'_> {
    fn faces(&self) -> Vec<Vec<FormCell>> {
        let bounces = &self.walk.bounces;
        let known = self.way.path.is_share_known();
        let of = |(i, m): (usize, &super::found::Met)| {
            let b = &bounces[i];
            let next = bounces.get(i + 1).map_or(f64::NAN, |n| n.at.distance(b.at));
            let medium = m.behind.and_then(|b| self.finder.media[b].as_ref());
            let index = m.behind.map_or(1.0, |b| self.finder.indices[b + 1]);
            let part = BentPath {
                faces: self.way.path.faces[..=i].to_vec(),
            };
            let left = part.trace(&self.base, &self.finder.light(), false);
            let left = left.map_or(f64::NAN, |w| PERCENT * w.light);
            vec![
                text(m.name.clone()),
                text(m.does),
                cell(between(-b.before, b.normal)),
                text(medium.map_or("air", |m| m.name.as_str())),
                index.into(),
                cell(next),
                cell(if known { left } else { f64::NAN }),
            ]
        };
        self.way.met.iter().enumerate().map(of).collect()
    }

    fn numbers(&self) -> FormValues {
        let foci = self.near.foci(self.beam.distance);
        let [long, short] = self.near.focal();
        let screen = (!foci.is_empty()).then_some(self.plane);
        let picture = self.near.picture(screen);
        let mut out = FormValues::of(&LIGHT_BENT)
            .number(
                "beam_turned",
                between(self.base.along, self.walk.ends.along),
            )
            .number("way", self.walk.way)
            .number("focal_long", long)
            .number("focal_short", short)
            .number("picture", picture.0)
            .number("plane", self.plane)
            .number("astray", PERCENT * self.astray);
        if let Some(first) = foci.first() {
            out = out.number("focus_near", *first);
        }
        if let [a, b] = foci[..] {
            out = out
                .number("focus_far", b)
                .number("focus_apart", (b - a).abs());
            if (b - a).abs() > ROUND * a.abs().max(b.abs()) {
                out = out.say(
                    Weight::Note,
                    "The light comes together in two short lines and not in one point: it is astigmatic.",
                );
            }
        }
        let turned = picture.0.to_degrees();
        let words = match picture.1 {
            true => format!("Seen along the light the picture is turned by {turned:.1} degrees, and left and right are swapped."),
            false => format!("Seen along the light the picture is turned by {turned:.1} degrees; left and right are kept."),
        };
        out.say(Weight::Note, words)
    }

    fn spots(&self) -> (Vec<Vec<FormCell>>, f64, f64) {
        let mut rows = Vec::new();
        let (mut radius, mut passes) = (f64::NAN, f64::NAN);
        for (k, from) in self.beam.from().iter().enumerate() {
            let ends = self.beam.ends(
                k,
                self.s.count("rings"),
                &self.way.path,
                &self.finder.light(),
                &self.walk.ends,
            );
            let own = spot(&ends.seen, self.plane);
            if k == 0 {
                radius = own.map_or(f64::NAN, |s| s.radius);
                passes = PERCENT * ends.through();
            }
            let of = |f: fn(&super::beam::Spot) -> f64| cell(own.as_ref().map_or(f64::NAN, f));
            rows.push(vec![
                text(*from),
                of(|s| s.at.x),
                of(|s| s.at.y),
                of(|s| s.radius),
                of(|s| s.farthest),
                cell(if self.way.path.is_share_known() {
                    PERCENT * ends.through()
                } else {
                    f64::NAN
                }),
            ]);
        }
        (rows, radius, passes)
    }

    fn swings(&self) -> Option<Vec<Vec<FormCell>>> {
        let both = swung(&self.way.path, &self.base, &self.walk, self.s.get("main"))?;
        let of = |(name, s): (&str, &kangal_optics::path::Swung)| {
            vec![
                text(name),
                cell(PERCENT * s.level),
                cell(PERCENT * s.upright),
                cell(s.ahead),
            ]
        };
        let names = ["level", "upright"];
        Some(names.into_iter().zip(&both).map(of).collect())
    }

    fn ghost_rows(&self, all: &[Ghost]) -> Vec<Vec<FormCell>> {
        let of = |g: &Ghost| {
            let [late, early] = g.at.map(|i| text(self.way.met[i].name.clone()));
            vec![
                late,
                early,
                cell(PERCENT * g.share),
                cell(g.foci.first().copied().unwrap_or(f64::NAN)),
                cell(PERCENT * g.bright),
            ]
        };
        all.iter().map(of).collect()
    }

    /// The points of a way, on to the place looked at.
    fn drawn(&self, ray: &Ray, walk: &Walk) -> Vec<DVec3> {
        // From before the first face.
        let start = walk.bounces.first().map_or(ray.at, |b| b.at);
        let before = start - ray.along * self.plane.abs().clamp(1.0, 50.0);
        let ahead = walk.ends.along.dot(self.walk.ends.along);
        let target = self.walk.ends.to(self.plane.max(0.0));
        let far = if ahead > 1e-3 {
            (target - walk.ends.at).dot(self.walk.ends.along) / ahead
        } else {
            self.plane.abs()
        };
        let mut out = vec![before];
        out.extend(walk.bounces.iter().map(|b| b.at));
        out.push(walk.ends.to(far.max(0.0)));
        out
    }

    fn ways(&self) -> Vec<Way> {
        let count = self.s.count("rays");
        let mut out = Vec::new();
        for k in 0..self.beam.from().len() {
            for i in 0..count {
                let up = match count {
                    1 => 0.0,
                    n => 2.0 * i as f64 / (n - 1) as f64 - 1.0,
                };
                // Just inside the rim, or rounding stops it.
                let ray = self.beam.ray(k, [0.0, 0.999 * up]);
                let walk = self.way.path.trace(&ray, &self.finder.light(), true);
                if let Ok(walk) = walk {
                    out.push(Way {
                        points: self.drawn(&ray, &walk),
                        colour: INKS[k % INKS.len()],
                    });
                }
            }
        }
        out
    }

    /// The beam at each angle of the turning mirror `mirror`, which is face
    /// `i` of the path; the ways are those of its base ray.
    fn turns(
        &self,
        mirror: &Placed,
        i: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Vec<Vec<FormCell>>, Vec<Way>), AnalysisError> {
        let s = &mirror.settings;
        let (from, to, steps) = (s.get("from"), s.get("to"), s.count("steps"));
        let about = match s.chosen("about") {
            "x" => DVec3::X,
            "y" => DVec3::Y,
            _ => DVec3::Z,
        };
        let at = self.walk.bounces[i].at;
        // Behind the face: the side its light does not come from.
        let at = at - self.walk.bounces[i].normal * s.get("behind");
        let light = self.finder.light();
        struct Turn {
            angle: f64,
            /// Of the beam right after the mirror, against that at 0.
            swept: f64,
            place: Option<glam::DVec2>,
            turned: f64,
            spot: f64,
        }
        let mut all = Vec::new();
        let mut ways = Vec::new();
        for k in 0..steps {
            if stopped() {
                return Err(AnalysisError::Stopped);
            }
            let angle = from + (to - from) * k as f64 / (steps - 1) as f64;
            let mut path = self.way.path.clone();
            path.faces[i] = path.faces[i].turned(at, about, angle);
            let walk = path.trace(&self.base, &light, true).ok();
            let seen = walk.as_ref().and_then(|w| across(&w.ends, &self.walk.ends));
            let place = seen.map(|(p, slope)| p + slope * self.plane);
            let ends = self
                .beam
                .ends(0, self.s.count("rings"), &path, &light, &self.walk.ends);
            let own = spot(&ends.seen, self.plane);
            let after = |w: &Walk| between(self.walk.bounces[i].after, w.bounces[i].after);
            let whole = |w: &Walk| between(self.walk.ends.along, w.ends.along);
            all.push(Turn {
                angle,
                swept: walk.as_ref().map_or(f64::NAN, after),
                place,
                turned: walk.as_ref().map_or(f64::NAN, whole),
                spot: own.map_or(f64::NAN, |s| s.radius),
            });
            if let Some(w) = &walk {
                ways.push(Way {
                    points: self.drawn(&self.base, w),
                    colour: INKS[INKS.len() - 1],
                });
            }
        }
        // The line the spot runs along, from the first place to the last.
        let mut places = all.iter().filter_map(|t| t.place);
        let first = places.next();
        let line = first.zip(places.next_back()).map(|(a, b)| b - a);
        let line = line.and_then(|l| l.try_normalize());
        let law = s.get("law");
        let off = |t: &Turn| {
            let (Some(line), Some(p), true) = (line, t.place, law > 0.0) else {
                return f64::NAN;
            };
            let side = if t.angle * (to - from) < 0.0 {
                -1.0
            } else {
                1.0
            };
            p.dot(line) - side * law * t.swept
        };
        let rows = all.iter().map(|t| {
            vec![
                cell(t.angle),
                cell(t.turned),
                cell(t.place.map_or(f64::NAN, |p| p.x)),
                cell(t.place.map_or(f64::NAN, |p| p.y)),
                cell(off(t)),
                cell(t.spot),
            ]
        });
        Ok((rows.collect(), ways))
    }

    fn notes(&self) -> Vec<String> {
        let mut out = self.notes.clone();
        let far = FAR_OFF * NM * self.s.get("main");
        for m in self.way.met.iter().filter(|m| m.fit > far) {
            out.push(format!(
                "{} lies up to {:.2e} mm beside the shape it is taken as",
                m.name, m.fit
            ));
        }
        out
    }
}

pub(super) fn computed(
    known: &Known,
    mirrors: &[Placed],
    bodies: &[BodyOf],
    stopped: &dyn Fn() -> bool,
) -> Outcome {
    let (spots, radius, passes) = known.spots();
    let mut values = known
        .numbers()
        .number("spot", radius)
        .table("faces", known.faces())
        .table("spots", spots);
    if known.way.path.is_share_known() {
        values = values.number("passes", passes);
    } else {
        values = values.say(
            Weight::Note,
            "How much light goes into the order of the lines is not told here: Grating Orders reckons it from their outline.",
        );
    }
    if known.astray > ASTRAY {
        let part = PERCENT * known.astray;
        values = values.say(
            Weight::Warning,
            format!("{part:.0} % of the rays meet other faces than the middle one: they are stray light, and the spot leaves them out or takes them wrongly."),
        );
    }
    match known.swings() {
        Some(rows) => values = values.table("swings", rows),
        None => {
            let text = "What becomes of the direction the light swings in is not told: a coating given by its shares alone, or ruled lines, do not say it.";
            values = values.say(Weight::Note, text);
        }
    }
    let most = known.s.count("ghosts");
    if most > 0 {
        let light = known.finder.light();
        let mut all = ghosts(
            &known.way.path,
            &known.base,
            &light,
            known.beam.distance,
            known.plane,
        );
        all.truncate(most);
        if let Some(g) = all.iter().find(|g| g.bright > BRIGHT) {
            let [late, early] = g.at.map(|i| &known.way.met[i].name);
            values = values.say(
                Weight::Note,
                format!("A ghost thrown back at {late} and {early} is as bright as {:.2} % of the picture.", PERCENT * g.bright),
            );
        }
        if !all.is_empty() {
            values = values.table("ghosts", known.ghost_rows(&all));
        }
    }
    let mut ways = known.ways();
    let turning = mirrors.iter().find_map(|m| {
        let on = |met: &super::found::Met| m.faces.contains(&met.face);
        known.way.met.iter().position(on).map(|i| (m, i))
    });
    match turning {
        Some((m, i)) => {
            let (rows, own) = known.turns(m, i, stopped)?;
            values = values.table("turns", rows);
            ways.extend(own);
        }
        None if !mirrors.is_empty() => {
            values = values.say(
                Weight::Warning,
                "The turning mirror is not on the way of the light.",
            );
        }
        None => {}
    }
    let on = drawn(bodies);
    let angle = |place: &(usize, usize)| {
        let i = known.way.met.iter().position(|m| m.face == *place);
        let b = i.map(|i| &known.walk.bounces[i]);
        b.map_or(0.0, |b| between(-b.before, b.normal))
    };
    let angles = on.on.iter().map(angle).collect();
    let step = Step {
        forms: vec![FieldValues::plain(&LIGHT_ANGLE, angles)],
        ways,
        ..Step::default()
    };
    Ok(Computed {
        values: Values::Form(values),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts {
            bodies: on.bodies,
            joints: Vec::new(),
            notes: known.notes(),
        },
        fields: Fields {
            skin: Arc::new(on.skin),
            steps: vec![step],
        },
    })
}
