// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the light did, as the numbers, tables, charts and pictures of the
//! study.

use super::super::given::name_of;
use super::picture;
use super::rooms::Looks;
use super::scene::Made;
use crate::analysis::{
    FieldValues, FormCell, FormValues, Line, SolvedBody, Values, Weight, LIGHTING, LIGHT_ERROR,
    LIGHT_ON_FACES, LIGHT_SEEN,
};
use crate::analysis_fields::{Fields, Skin, Step, Way};
use crate::engines::{BodyOf, Computed, Job, Parts};
use kangal_optics::lamp::{Lit, Pattern, Seen, Shape, Sheet, Source, Spectrum, ANGLES};
use std::f64::consts::PI;
use std::sync::Arc;

/// More than this part of the light given up is told of.
const LOST: f64 = 1e-3;
/// A brightest place less sure than this is told of.
const UNSURE: f64 = 0.1;
/// Farther than this from the nearest glowing body no light is white.
const NOT_WHITE: f64 = 0.0054;
/// The glare of lamps is known for sizes between these, sr.
const GLARE_KNOWN: [f64; 2] = [0.0003, 0.1];
/// A measured lamp sends this part of its light behind it at most before it
/// is told.
const BEHIND: f64 = 0.01;
/// And its lumens may be so much off those of its strengths.
const OTHER_LIGHT: f64 = 0.05;
/// A table has no more faces than this, the brightest.
const MOST_ROWS: usize = 200;

fn cell(v: f64) -> FormCell {
    if v.is_finite() {
        v.into()
    } else {
        "-".to_owned().into()
    }
}

/// The number of the largest value.
fn largest(all: &[f64]) -> Option<usize> {
    (0..all.len()).max_by(|a, b| all[*a].total_cmp(&all[*b]))
}

/// The middle of step `i` of the angle.
fn angle(i: usize) -> f64 {
    PI * (i as f64 + 0.5) / ANGLES as f64
}

/// The full angle within which the light is at least half as strong as on
/// the axis; `None` when it is strongest elsewhere or never falls so far.
fn beam_angle(candela: &[f64]) -> Option<f64> {
    let half = 0.5 * candela.first().filter(|v| **v > 0.0)?;
    if largest(candela)? > 1 {
        return None;
    }
    let next = candela.iter().position(|v| *v < half)?;
    let (a, b) = (candela[next - 1], candela[next]);
    let step = angle(next) - angle(next - 1);
    Some(2.0 * (angle(next - 1) + step * (a - half) / (a - b)))
}

/// What else there was, and came of it.
pub(super) struct More<'a> {
    pub(super) sources: &'a [Source],
    pub(super) sheets: &'a [Sheet],
    pub(super) seen: Vec<(&'a Looks, &'a Seen)>,
    /// The error asked for, a part of 1; 0: none was.
    pub(super) wanted: f64,
    /// Degrees over the ground.
    pub(super) sun: Option<f64>,
}

/// Mean, error, least and most on a plane, lx.
fn on_sheet(lit: &Lit, number: usize, sheet: &Sheet) -> [f64; 4] {
    let own = &lit.sheets[number];
    let counted = || (own.lux.iter().zip(&sheet.counts)).filter_map(|(v, on)| on.then_some(*v));
    let area = sheet.area() * counted().count() as f64;
    [
        own.all.value / area,
        own.all.error / area,
        counted().fold(f64::INFINITY, f64::min),
        counted().fold(0.0, kangal_field::larger),
    ]
}

impl More<'_> {
    fn planes(&self, lit: &Lit) -> Vec<Vec<FormCell>> {
        let row = |(i, sheet): (usize, &Sheet)| {
            let [mean, error, least, most] = on_sheet(lit, i, sheet);
            vec![
                sheet.name.clone().into(),
                cell(mean),
                cell(error),
                cell(least),
                cell(most),
                cell(least / mean),
                cell(least / most),
            ]
        };
        self.sheets.iter().enumerate().map(row).collect()
    }

    /// Each lamp alone: dimmed, it counts by its part.
    fn lamps(&self, lit: &Lit) -> Vec<Vec<FormCell>> {
        let mut out = Vec::new();
        for (sheet, own) in self.sheets.iter().zip(&lit.sheets) {
            let cells = sheet.counts.iter().filter(|c| **c).count();
            let area = sheet.area() * cells as f64;
            for (source, light) in self.sources.iter().zip(&own.by_source) {
                out.push(vec![
                    sheet.name.clone().into(),
                    source.name.clone().into(),
                    cell(light / area),
                ]);
            }
        }
        out
    }

    fn eyes(&self) -> Vec<Vec<FormCell>> {
        let has_sky = self.has_sky();
        let row = |(looks, seen): &(&Looks, &Seen)| {
            vec![
                looks.name.clone().into(),
                cell(seen.lux),
                cell(seen.background),
                cell(seen.brightest),
                cell(seen.glaring.len() as f64),
                cell(seen.unified.unwrap_or(f64::NAN)),
                cell(if has_sky { seen.daylight } else { f64::NAN }),
            ]
        };
        self.seen.iter().map(row).collect()
    }

    fn has_sky(&self) -> bool {
        let is_sky = |s: &Source| matches!(s.shape, Shape::Into(_));
        self.sources.iter().any(is_sky)
    }

    fn numbers(&self, lit: &Lit, mut out: FormValues) -> FormValues {
        if let Some(sheet) = self.sheets.first() {
            let [mean, _, least, _] = on_sheet(lit, 0, sheet);
            out = out
                .number("plane_mean", mean)
                .number("plane_evenness", least / mean);
        }
        let glare = self.seen.iter().filter_map(|(_, s)| s.unified);
        let glare = glare.fold(f64::NAN, f64::max);
        out.number("glare", glare)
    }

    fn said(&self, lit: &Lit, mut out: FormValues) -> FormValues {
        if self.wanted > 0.0 {
            let (rays, sure) = (lit.rays / 1000, 100.0 * lit.unsure);
            let weight = match lit.unsure <= self.wanted {
                true => Weight::Note,
                false => Weight::Warning,
            };
            let text = format!(
                "{rays} thousand rays were sent: the sums are known to {sure:.2} %, {:.2} % were asked for.",
                100.0 * self.wanted
            );
            out = out.say(weight, text);
        }
        if let Some([_, far]) = lit.colour.like_glow().filter(|g| g[1] > NOT_WHITE) {
            let text = format!(
                "What comes out is not white: {far:.4} from the colour of a glowing body, of {NOT_WHITE} that still count as white."
            );
            out = out.say(Weight::Note, text);
        }
        if let Some(height) = self.sun {
            out = out.say(
                Weight::Note,
                format!("The sun stands {height:.1}\u{b0} over the ground."),
            );
        }
        for s in self.sources {
            if let Pattern::Measured { table, .. } = &s.pattern {
                let (own, sent) = (table.lumens(), s.lumens);
                if (own / sent - 1.0).abs() > OTHER_LIGHT {
                    let text = format!(
                        "{} sends {sent:.0} lm, but its strengths make {own:.0} lm: they are taken in proportion.",
                        s.name
                    );
                    out = out.say(Weight::Note, text);
                }
                let behind = table.behind();
                if behind > BEHIND && matches!(s.shape, Shape::Faces(_)) {
                    let text = format!(
                        "{} sends {:.0} % of its light backwards, into the body its faces are on: let it come from a point before them.",
                        s.name,
                        100.0 * behind
                    );
                    out = out.say(Weight::Warning, text);
                }
            }
        }
        if self.seen.is_empty() {
            return out;
        }
        let is_point = |s: &&Source| matches!(s.shape, Shape::Point { .. });
        let points: Vec<&str> = (self.sources.iter().filter(is_point))
            .map(|s| s.name.as_str())
            .collect();
        if !points.is_empty() {
            let text = format!(
                "An eye does not see {}, a point without size, and its glare is not counted: let the light come from whole faces.",
                points.join(", ")
            );
            out = out.say(Weight::Warning, text);
        }
        if self.sun.is_some() {
            let text = "An eye does not see the sun itself: its glare is not counted.";
            out = out.say(Weight::Note, text);
        }
        let [low, high] = GLARE_KNOWN;
        for (looks, seen) in &self.seen {
            let Some(glare) = seen.unified else { continue };
            let mut text = format!("{}: glare (UGR) {glare:.1}.", looks.name);
            if seen
                .glaring
                .iter()
                .any(|b| !(low..=high).contains(&b.angle))
            {
                text += " A bright place is smaller or larger than those the rating is made for.";
            }
            out = out.say(Weight::Note, text);
        }
        out
    }
}

struct Told<'a> {
    lit: &'a Lit,
    /// The body and the face of each face of the run.
    on: Vec<(usize, usize)>,
}

impl Told<'_> {
    fn numbers(&self) -> FormValues {
        let lit = self.lit;
        let candela: Vec<f64> = lit.candela.iter().map(|c| c.value).collect();
        let [x, y] = lit.colour.chart().unwrap_or([f64::NAN; 2]);
        let most = |all: &[f64]| largest(all).map_or(f64::NAN, |i| all[i]);
        FormValues::of(&LIGHTING)
            .number("efficiency", 100.0 * lit.leaves.value / lit.sent)
            .number("sent", lit.sent)
            .number("leaves", lit.leaves.value)
            .number("leaves_error", lit.leaves.error)
            .number("lost", lit.lost.value)
            .number("brightest", most(&lit.lux))
            .number("peak_intensity", most(&candela))
            .number("beam_angle", beam_angle(&candela).unwrap_or(f64::NAN))
            .number("colour_x", x)
            .number("colour_y", y)
            .number("colour_kelvin", lit.colour.kelvin().unwrap_or(f64::NAN))
    }

    fn faces(&self, job: &Job, bodies: &[BodyOf]) -> Vec<Vec<FormCell>> {
        let lit = self.lit;
        let mut lit_ones: Vec<usize> = (0..self.on.len())
            .filter(|i| lit.falls[*i].value > 0.0)
            .collect();
        if lit_ones.len() > MOST_ROWS {
            lit_ones.sort_by(|a, b| lit.falls[*b].value.total_cmp(&lit.falls[*a].value));
            lit_ones.truncate(MOST_ROWS);
            lit_ones.sort_unstable();
        }
        let row = |i: usize| {
            let places = lit.first_node[i]..lit.first_node[i + 1];
            // mm² in m².
            let area = 1e-6 * lit.grid.areas[places.clone()].iter().sum::<f64>();
            let mean = lit.falls[i].value / area;
            let least = lit.lux[places]
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            let [x, y] = lit.colours[i].chart().unwrap_or([f64::NAN; 2]);
            let (b, _) = self.on[i];
            vec![
                bodies[b].name.to_owned().into(),
                name_of(job, bodies, self.on[i]).into(),
                cell(lit.falls[i].value),
                cell(lit.falls[i].error),
                cell(mean),
                cell(least / mean),
                cell(x),
                cell(y),
            ]
        };
        lit_ones.into_iter().map(row).collect()
    }

    fn bodies(&self, bodies: &[BodyOf]) -> Vec<Vec<FormCell>> {
        let row = |(b, body): (usize, &BodyOf)| {
            vec![
                body.name.to_owned().into(),
                cell(self.lit.kept[b].value),
                cell(self.lit.watts[b]),
            ]
        };
        bodies.iter().enumerate().map(row).collect()
    }

    fn chart(&self) -> Vec<Line> {
        let lit = self.lit;
        let mean = lit.candela.iter().enumerate();
        let mut out = vec![(
            "all around".to_owned(),
            mean.map(|(i, c)| [angle(i), c.value]).collect(),
        )];
        for (k, name) in ["0\u{b0}", "90\u{b0}", "180\u{b0}", "270\u{b0}"]
            .iter()
            .enumerate()
        {
            let own = lit.candela_around.iter().enumerate();
            let line = own.map(|(i, c)| [angle(i), c[k]]).collect();
            out.push((format!("quarter about {name}"), line));
        }
        out
    }

    fn said(&self, mut out: FormValues, made: &Made) -> FormValues {
        let lit = self.lit;
        let part = |v: f64| 100.0 * v / lit.sent;
        let text = format!(
            "{:.1} % of the light leaves the bodies (\u{b1} {:.1}).",
            part(lit.leaves.value),
            part(lit.leaves.error)
        );
        out = out.say(Weight::Note, text);
        if let Some(i) = largest(&lit.lux).filter(|i| lit.lux[*i] > 0.0) {
            let unsure = lit.lux_error[i] / lit.lux[i];
            if unsure > UNSURE {
                let text = format!(
                    "The brightest place is only known to \u{b1} {:.0} %: send more rays, or look at larger places.",
                    100.0 * unsure
                );
                out = out.say(Weight::Warning, text);
            }
        }
        if lit.lost.value > LOST * lit.sent {
            let text = format!(
                "{:.1} % of the light was given up inside: it met too many faces.",
                part(lit.lost.value)
            );
            out = out.say(Weight::Warning, text);
        }
        let dark: Vec<&str> = (made.bodies.iter().zip(&made.dark))
            .filter(|(b, dark)| **dark && !b.faces.is_empty())
            .map(|(b, _)| b.name.as_str())
            .collect();
        if !dark.is_empty() {
            let text = format!(
                "No light goes into {}. Say it with Clear Body when it should.",
                dark.join(", ")
            );
            out = out.say(Weight::Note, text);
        }
        out
    }
}

pub(super) fn computed(
    job: &Job,
    bodies: &[BodyOf],
    made: Made,
    lit: Lit,
    more: &More,
) -> Computed {
    let of = |(b, body): (usize, &kangal_optics::lamp::Body)| {
        (0..body.faces.len())
            .map(move |f| (b, f))
            .collect::<Vec<_>>()
    };
    let told = Told {
        lit: &lit,
        on: made.bodies.iter().enumerate().flat_map(of).collect(),
    };
    let values = more
        .numbers(&lit, told.numbers())
        .table("faces", told.faces(job, bodies))
        .table("bodies", told.bodies(bodies))
        .chart("intensity", told.chart());
    let mut values = more.said(&lit, told.said(values, &made));
    for (id, rows) in [
        ("planes", more.planes(&lit)),
        ("lamps", more.lamps(&lit)),
        ("eyes", more.eyes()),
    ] {
        if !rows.is_empty() {
            values = values.table(id, rows);
        }
    }
    if let Some(text) = picture::drawn(&more.seen) {
        values = values.with_file("svg", text);
    }

    let mut faces = vec![0_u32; lit.grid.triangles.len()];
    let mut solved = Vec::new();
    let (mut face, mut from) = (0, 0);
    for (b, body) in made.bodies.iter().enumerate() {
        let (first_face, start) = (face, from);
        for f in 0..body.faces.len() {
            let end = lit.grid.triangles_until(face);
            faces[from..end].fill(f as u32);
            (from, face) = (end, face + 1);
        }
        if let Some(id) = bodies[b].id {
            solved.push(SolvedBody {
                body: id,
                nodes: [lit.first_node[first_face], lit.first_node[face]],
                skin: [start, from],
            });
        }
    }
    let error = lit.lux.iter().zip(&lit.lux_error);
    let error = error.map(|(v, e)| if *v > 0.0 { 100.0 * e / v } else { 0.0 });
    let forms = vec![
        FieldValues::plain(&LIGHT_ERROR, error.collect()),
        FieldValues::plain(&LIGHT_SEEN, lit.thrown.iter().map(|v| v / PI).collect()),
        FieldValues::plain(&LIGHT_ON_FACES, lit.lux),
    ];
    let ways = lit.ways.into_iter().map(|w| Way {
        points: w.points,
        colour: Spectrum::Line(w.nm).colouring().on_screen(),
    });
    Computed {
        values: Values::Form(values),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved,
            joints: Vec::new(),
            notes: vec![
                "the error is the scatter of equal parts of the rays, twenty at least".into(),
            ],
        },
        fields: Fields {
            skin: Arc::new(Skin {
                nodes: lit.grid.nodes,
                triangles: lit.grid.triangles,
                parabolic: false,
                faces,
            }),
            steps: vec![Step {
                forms,
                ways: ways.collect(),
                ..Step::default()
            }],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_beam_ends_where_half_is_left() {
        // As the cosine: half of it at 60 degrees.
        let matt: Vec<f64> = (0..ANGLES).map(|i| angle(i).cos().max(0.0)).collect();
        let beam = beam_angle(&matt).unwrap();
        assert!((beam.to_degrees() - 120.0).abs() < 1.0, "{beam}");
        assert_eq!(beam_angle(&[0.0; ANGLES]), None);
        let mut ring = matt;
        ring[8] = 3.0;
        assert_eq!(beam_angle(&ring), None);
    }
}
