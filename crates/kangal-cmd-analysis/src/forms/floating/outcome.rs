// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a craft floats, as numbers, tables, curves, sentences and a picture.

use super::aboard::Aboard;
use super::heel::Side;
use crate::analysis::{
    FieldValues, FormCell, FormValues, Line, SolvedBody, Values, Weight, FLOATING, FLOAT_DEPTH,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::{BodyOf, Computed, Outcome, Parts};
use glam::{DQuat, DVec3};
use kangal_float::{bending, Craft, Rest, Station};
use std::sync::Arc;

/// N for a kg.
const G: f64 = 9.806_65;
const METRE: f64 = 1e3;
/// Cuts along the craft.
const CUTS: usize = 200;
/// How full a tank is tried, percent.
const FILLS: [f64; 11] = [
    2.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 98.0,
];

pub(super) struct Found<'a> {
    pub aboard: &'a Aboard,
    /// Does it tip over from the place next to upright?
    pub tips: bool,
    pub rest: Rest,
    /// To one side when both are alike.
    pub sides: Vec<Side>,
}

fn text(t: impl Into<String>) -> FormCell {
    FormCell::Text(t.into())
}

fn or_dash(v: Option<f64>) -> FormCell {
    v.map_or_else(|| text("-"), FormCell::Number)
}

/// How a tank takes from what holds the craft.
struct Loose {
    /// mm
    lost: f64,
    /// The percent at which least is left, and that, mm.
    worst: Option<[f64; 2]>,
}

impl Found<'_> {
    /// What holds it against leaning across and along, mm.
    fn holds(&self, rest: &Rest) -> [f64; 2] {
        let side = self.aboard.up.cross(self.aboard.along);
        match rest.ways[0].dot(side).abs() >= rest.ways[1].dot(side).abs() {
            true => rest.holds,
            false => [rest.holds[1], rest.holds[0]],
        }
    }

    /// Heel and trim of the way up as the craft sees it, rad.
    fn leans(&self) -> [f64; 2] {
        let (up, along) = (self.aboard.up, self.aboard.along);
        let side = up.cross(along);
        let own = self.rest.up;
        [
            (-own.dot(side)).atan2(own.dot(up)),
            own.dot(along).clamp(-1.0, 1.0).asin(),
        ]
    }

    /// What tank `n` does at rest.
    fn loose(&self, n: usize) -> Loose {
        let craft = &self.aboard.craft;
        let tank = &craft.tanks[n];
        let across = |c: &Craft| c.rest(self.rest.up).ok().map(|r| self.holds(&r)[0]);
        // The same with the liquid of this one frozen where it lies.
        let mut stiff = craft.clone();
        let own = stiff.tanks.remove(n);
        let frozen = own.skin.level(self.rest.up, own.volume).map(|level| {
            let mass = own.volume * own.density;
            let middle = own.skin.below(self.rest.up, level).middle;
            stiff.middle = (stiff.middle * stiff.mass + middle * mass) / (stiff.mass + mass);
            stiff.mass += mass;
        });
        let now = self.holds(&self.rest)[0];
        let lost = frozen
            .and_then(|()| across(&stiff))
            .map_or(0.0, |v| v - now);
        let room = tank.skin.volume();
        let at = |fill: f64| {
            let mut c = craft.clone();
            c.tanks[n].volume = room * fill / 100.0;
            Some([fill, across(&c)?])
        };
        let all = FILLS.iter().filter_map(|f| at(*f));
        Loose {
            lost,
            worst: all.min_by(|a, b| a[1].total_cmp(&b[1])),
        }
    }

    fn cuts(&self) -> Option<Vec<Station>> {
        if self.aboard.typed {
            return None;
        }
        let a = self.aboard;
        bending(&a.craft, &self.rest, &a.loaded(), a.along, CUTS)
    }

    /// The side that turns back less.
    fn worse(&self) -> &Side {
        let least = |a: &&Side, b: &&Side| a.largest[0].total_cmp(&b.largest[0]);
        (self.sides.iter().min_by(least)).expect("a curve to one side at least")
    }

    fn said(&self, mut out: FormValues, loose: &[Loose]) -> FormValues {
        let degrees = |v: f64| v.to_degrees();
        let [heel, trim] = self.leans();
        let leans = match heel.abs().max(trim.abs()) < 1e-4 {
            true => "level".to_owned(),
            false => format!(
                "with {:.2}° of heel and {:.2}° of trim",
                degrees(heel),
                degrees(trim)
            ),
        };
        let side = self.worse();
        out = match (self.tips, side.largest[0] > 0.0) {
            (true, _) => out.say(
                Weight::Critical,
                format!(
                    "It does not stand upright: let go it tips and comes to rest {leans}. Bring \
                     the weight lower, or make it wider at the water."
                ),
            ),
            (false, false) => out.say(
                Weight::Critical,
                format!("It floats {leans}, but nothing turns it back when it heels."),
            ),
            (false, true) => out.say(
                Weight::Good,
                format!(
                    "It floats {leans} and turns back when it heels, most at {:.0}°.",
                    degrees(side.largest[1])
                ),
            ),
        };
        if let Some(gone) = side.gone {
            out = out.say(
                Weight::Note,
                format!("Past {:.1}° of heel it turns over.", degrees(gone)),
            );
        }
        let places = self.aboard.dry.iter().enumerate();
        let first = places
            .filter_map(|(i, d)| {
                let own = self.sides.iter().filter_map(|s| s.wet[i]);
                Some((own.min_by(f64::total_cmp)?, &d.name))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((at, name)) = first {
            let (weight, text) = match at > 0.0 {
                true => (
                    Weight::Warning,
                    format!(
                        "Water comes in at {name} from {:.1}° of heel on: the curve past that \
                         does not hold.",
                        degrees(at)
                    ),
                ),
                false => (
                    Weight::Critical,
                    format!("{name} lies under water when it stands upright."),
                ),
            };
            out = out.say(weight, text);
        }
        for (name, l) in self.aboard.tanks.iter().zip(loose) {
            if let Some([fill, left]) = l.worst.filter(|w| w[1] <= 0.0) {
                out = out.say(
                    Weight::Warning,
                    format!(
                        "With {name} {fill:.0} % full it would not stand upright: {:.0} mm are \
                         missing.",
                        -left
                    ),
                );
            }
        }
        if self.sides.len() > 1 {
            out = out.say(
                Weight::Note,
                "The two sides are not alike; the numbers are those of the one that turns back \
                 less.",
            );
        }
        if self.sides.iter().any(|s| s.ends_early) {
            out = out.say(
                Weight::Note,
                "The curve ends where no trim balances the craft any more.",
            );
        }
        if self.aboard.has_room && self.aboard.dry.is_empty() {
            out = out.say(
                Weight::Note,
                "A body keeps water out where the parts are open: mark the rim as a Place To Keep \
                 Dry to be told when water comes over it.",
            );
        }
        if self.aboard.typed {
            out = out.say(
                Weight::Note,
                "With a typed mass nobody knows where it lies along the craft: its bending is \
                 left out.",
            );
        }
        out.say(
            Weight::Note,
            "Still water, no wind, no waves. Whether a craft is safe is judged by the rules for \
             its kind; this is no approval.",
        )
    }

    fn values(&self) -> FormValues {
        let (a, rest) = (self.aboard, &self.rest);
        let [heel, trim] = self.leans();
        let [across, along] = self.holds(rest);
        let side = self.worse();
        let deepest = rest.level - a.craft.hull.reach(rest.up)[0];
        let mut out = FormValues::of(&FLOATING)
            .number("draught", deepest)
            .number("heel", heel)
            .number("trim", trim)
            .number("mass", a.craft.weight())
            .number("holds", across)
            .number("holds_along", along)
            .number("largest", side.largest[0])
            .number("largest_at", side.largest[1]);
        if let Some(gone) = side.gone {
            out = out.number("gone", gone);
        }
        if let Some(area) = side.area {
            out = out.number("area", area / METRE);
        }
        let wet = self.sides.iter().flat_map(|s| &s.wet).flatten().copied();
        if let Some(at) = wet.min_by(f64::total_cmp) {
            out = out.number("wet_at", at);
        }

        // From the one side over upright to the other.
        let mut arms: Vec<&kangal_float::Arm> = Vec::new();
        if let [_, other] = &self.sides[..] {
            arms.extend(other.arms.iter().skip(1).rev());
        }
        arms.extend(self.sides[0].arms.iter());
        let rows = (arms.iter())
            .map(|m| vec![m.heel.into(), m.arm.into(), m.trim.into()])
            .collect();
        let mut lines: Vec<Line> = vec![(
            "arm".to_owned(),
            arms.iter().map(|m| [m.heel, m.arm]).collect(),
        )];
        // What a small heel says, for as long as it is near the curve.
        let slope = |heel: f64| [heel, across * heel.sin()];
        let heels = arms.iter().map(|m| m.heel);
        let straight: Vec<[f64; 2]> = heels.filter(|h| h.abs() < 0.35).map(slope).collect();
        if heel.abs() < 1e-4 && !self.tips {
            lines.push(("by the metacentric height alone".to_owned(), straight));
        }
        out = out.table("arms", rows).chart("arm", lines);

        let tanks = a.craft.tanks.iter().zip(&a.tanks);
        let mut weights: Vec<Vec<FormCell>> = (a.weights.iter())
            .map(|w| {
                let [x, y, z] = w.middle.to_array();
                vec![
                    text(w.name.as_str()),
                    w.mass.into(),
                    x.into(),
                    y.into(),
                    z.into(),
                ]
            })
            .collect();
        for (t, name) in tanks.clone() {
            let at = t.skin.level(rest.up, t.volume);
            let middle = at.map(|level| t.skin.below(rest.up, level).middle);
            let [x, y, z] = middle.unwrap_or(DVec3::ZERO).to_array();
            let mass = t.volume * t.density;
            weights.push(vec![
                text(name.as_str()),
                mass.into(),
                x.into(),
                y.into(),
                z.into(),
            ]);
        }
        out = out.table("weights", weights);

        let dry = (a.dry.iter().enumerate())
            .map(|(i, d)| {
                let first = self.sides.iter().filter_map(|s| s.wet[i]);
                vec![
                    text(d.name.as_str()),
                    (-d.depth(|p| rest.depth(p))).into(),
                    or_dash(first.min_by(f64::total_cmp)),
                ]
            })
            .collect();
        out = out.table("dry", dry);

        let loose: Vec<Loose> = (0..a.tanks.len()).map(|n| self.loose(n)).collect();
        let rows = tanks.zip(&loose).map(|((t, name), l)| {
            vec![
                text(name.as_str()),
                (100.0 * t.volume / t.skin.volume()).into(),
                l.lost.into(),
                or_dash(l.worst.map(|w| w[0])),
                or_dash(l.worst.map(|w| w[1])),
            ]
        });
        out = out.table("tanks", rows.collect());

        if let Some(cuts) = self.cuts() {
            let first = cuts[0].at;
            let most = |of: &dyn Fn(&Station) -> f64| {
                kangal_field::largest(cuts.iter().map(|c| of(c).abs()))
            };
            let shear = |c: &Station| c.shear * G;
            let moment = |c: &Station| c.moment * G / METRE;
            let line = |of: &dyn Fn(&Station) -> f64| -> Vec<[f64; 2]> {
                cuts.iter().map(|c| [c.at - first, of(c)]).collect()
            };
            out = out
                .number("shear", most(&shear))
                .number("moment", most(&moment))
                .chart("shear", vec![("shear".to_owned(), line(&shear))])
                .chart("moment", vec![("moment".to_owned(), line(&moment))]);
        }
        self.said(out, &loose)
    }

    /// The bodies turned to where they lie, with the depth of every place.
    fn drawn(&self, bodies: &[BodyOf]) -> (Skin, Step, Vec<SolvedBody>) {
        let mut skin = Skin::default();
        let mut solved = Vec::new();
        for b in bodies {
            let from = [skin.nodes.len(), skin.triangles.len()];
            for t in &b.solid.mesh.tris {
                let first = skin.nodes.len() as u32;
                skin.nodes.extend(t.p);
                skin.triangles.push([first, first + 1, first + 2]);
            }
            if let Some(body) = b.id {
                solved.push(SolvedBody {
                    body,
                    nodes: [from[0], skin.nodes.len()],
                    skin: [from[1], skin.triangles.len()],
                });
            }
        }
        let turn = DQuat::from_rotation_arc(self.rest.up, self.aboard.up);
        let about = self.rest.middle;
        let step = Step {
            displacement: (skin.nodes.iter())
                .map(|p| turn * (*p - about) + about - *p)
                .collect(),
            forms: vec![FieldValues::plain(
                &FLOAT_DEPTH,
                skin.nodes.iter().map(|p| self.rest.depth(*p)).collect(),
            )],
            ..Step::default()
        };
        (skin, step, solved)
    }

    pub fn computed(&self, bodies: &[BodyOf]) -> Outcome {
        let (skin, step, solved) = self.drawn(bodies);
        Ok(Computed {
            values: Values::Form(self.values()),
            elements: self.aboard.craft.hull.triangles.len(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved,
                ..Parts::default()
            },
            fields: Fields {
                skin: Arc::new(skin),
                steps: vec![step],
            },
        })
    }
}
