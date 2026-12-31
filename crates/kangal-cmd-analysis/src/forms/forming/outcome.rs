// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the forming gave, as the numbers, curves and pictures of the study.

use super::shell::{both, front, largest, smallest, Drawn};
use super::Setup;
use crate::analysis::{
    FieldValues, FormCell, FormValues, SolvedBody, Values, Weight, FORMING, NECKING_USED,
    SHEET_PRESSED, SHEET_THICKNESS, SHEET_THINNING, TOOL_MOVED,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::{BodyOf, Computed, Parts};
use glam::DVec3;
use kangal_forming::{limits, Corrected, Formed, Round, Shape};
use std::sync::Arc;

/// Above this share of its limit a place is close to necking.
const CLOSE: f64 = 0.8;
/// More pressing than this makes a sheet that is free to move wrinkle.
const PRESSED: f64 = 0.02;
/// The most the moving masses may take part.
const KINETIC: f64 = 0.1;

pub(super) struct Found {
    pub formed: Formed,
    pub setup: Setup,
    pub mean_r: f64,
    /// Largest strain where the sheet cannot get narrower.
    pub limit: f64,
    /// Was that limit given?
    pub measured: bool,
    pub tuned: Option<Tuned>,
}

/// What came of correcting the tools.
pub(super) struct Tuned {
    rounds: Vec<Round>,
    best: usize,
    moved: Vec<[f64; 3]>,
    noise: f64,
    reached: bool,
    undercut: bool,
    tolerance: f64,
}

impl Tuned {
    pub fn of(c: Corrected, tolerance: f64) -> (Formed, Tuned) {
        let own = Tuned {
            rounds: c.rounds,
            best: c.best,
            moved: c.moved,
            noise: c.noise,
            reached: c.reached,
            undercut: c.undercut,
            tolerance,
        };
        (c.formed, own)
    }

    fn told(&self, out: FormValues) -> FormValues {
        let row = |(k, r): (usize, &Round)| {
            let factor = match r.factor > 0.0 {
                true => FormCell::from(r.factor),
                false => FormCell::from(String::new()),
            };
            let [k, off, mean] = [k as f64, r.off, r.mean].map(FormCell::from);
            vec![k, off, mean, factor]
        };
        let off = self.rounds[self.best].off;
        let far = self.moved.iter().map(|m| DVec3::from(*m).length());
        let mut out = out
            .number("off", off)
            .number("first_off", self.rounds[0].off)
            .number("tools_moved", largest(far))
            .table("rounds", self.rounds.iter().enumerate().map(row).collect());
        out = match (self.reached, off <= 2.0 * self.noise) {
            (true, _) => out.say(
                Weight::Good,
                format!(
                    "Out of the corrected tools the part lies within {off:.3} mm of its shape \
                     (wanted: {:.3} mm). The picture Tool Correction shows how far their faces \
                     move.",
                    self.tolerance
                ),
            ),
            (false, true) => out.say(
                Weight::Note,
                format!(
                    "The part lies within {off:.3} mm of its shape. Two runs at other speeds \
                     differ by {:.3} mm, so the wanted {:.3} mm cannot be told from that: a lower \
                     speed of the computation can.",
                    self.noise, self.tolerance
                ),
            ),
            (false, false) => out.say(
                Weight::Warning,
                format!(
                    "After {} rounds the part still lies {off:.3} mm off its shape (wanted: {:.3} \
                     mm). More rounds may help; else the part needs more stretching or stiffer \
                     walls.",
                    self.rounds.len() - 1,
                    self.tolerance
                ),
            ),
        };
        if self.undercut {
            out = out.say(
                Weight::Warning,
                "Corrected, a face of the tools looks away from the stroke: the part would be \
                 caught. Turn it in the press or finish that wall in another one.",
            );
        }
        out
    }
}

/// Limit used at the points of `s`.
fn used(limit: f64, s: &Shape) -> Vec<f64> {
    let all = s.major.iter().zip(&s.minor);
    all.map(|(a, b)| limits::used(limit, *a, *b)).collect()
}

impl Found {
    fn thick(&self) -> f64 {
        self.setup.blank.thickness
    }

    fn step(&self, s: &Shape, drawn: &Drawn, skin: &Skin) -> Step {
        let thick = self.thick();
        let thinning: Vec<f64> = s.thickness.iter().map(|t| 1.0 - t / thick).collect();
        let strains = s.major.iter().zip(&s.minor);
        let pressed: Vec<f64> = strains
            .map(|(a, b)| limits::pressed(self.mean_r, *a, *b))
            .collect();
        let mut forms = vec![
            FieldValues::plain(&SHEET_THICKNESS, both(&s.thickness)),
            FieldValues::plain(&SHEET_THINNING, both(&thinning)),
            FieldValues::plain(&NECKING_USED, both(&used(self.limit, s))),
            FieldValues::plain(&SHEET_PRESSED, both(&pressed)),
        ];
        if let Some(t) = &self.tuned {
            let axes = drawn.frame.axes;
            let way = |m: &[f64; 3]| -> DVec3 { axes.iter().zip(m).map(|(a, v)| *v * *a).sum() };
            let ways = t.moved.iter().chain(&t.moved).map(way);
            forms.push(FieldValues::directed(&TOOL_MOVED, ways.collect()));
        }
        Step {
            at: s.depth,
            displacement: drawn.moved(skin, &s.points, &s.thickness),
            von_mises: both(&s.stress),
            plastic_strain: both(&s.plastic),
            forms,
            ..Step::default()
        }
    }

    /// Depth, thinnest, thickest, limit used.
    fn row(&self, s: &Shape) -> Vec<FormCell> {
        [
            s.depth,
            smallest(s.thickness.iter().copied()),
            largest(s.thickness.iter().copied()),
            largest(used(self.limit, s)),
        ]
        .map(FormCell::from)
        .into()
    }

    fn values(&self, rows: Vec<Vec<FormCell>>) -> FormValues {
        let last = self.formed.last();
        let necking = largest(used(self.limit, last));
        let hardest = self.formed.hardest();
        let mut out = FormValues::of(&FORMING)
            .number("thinnest", smallest(last.thickness.iter().copied()))
            .number("thickest", largest(last.thickness.iter().copied()))
            .number("necking", necking)
            .number("punch_force", hardest[1])
            .number("kinetic", self.formed.kinetic)
            .table("depths", rows)
            .chart(
                "force",
                vec![("Punch".to_owned(), self.formed.force.clone())],
            )
            .chart("limits", limit_lines(self.limit, &last.major, &last.minor))
            .first_shown(self.formed.shapes.len() - 1);
        out = judge_necking(out, necking, self.limit, self.measured);
        let pressed = last.major.iter().zip(&last.minor);
        let pressed = largest(pressed.map(|(a, b)| limits::pressed(self.mean_r, *a, *b)));
        if pressed > PRESSED {
            out = out.say(
                Weight::Note,
                format!(
                    "The sheet is pressed together by up to {:.1} % more than pulling explains. \
                     Where no tool holds it there it wrinkles; look at the picture of the pressed \
                     places. Waves shorter than a few triangles are not found.",
                    100.0 * pressed
                ),
            );
        }
        if self.formed.kinetic > KINETIC {
            out = out.say(
                Weight::Warning,
                format!(
                    "The moving masses held {:.0} % of the work of the punch: a lower speed of \
                     the computation gives a truer force.",
                    100.0 * self.formed.kinetic
                ),
            );
        }
        out = self.told_by_press(out);
        if let Some(sunk) = &self.formed.sunk {
            out = out.number("sunk", sunk.most);
            if sunk.yields {
                out = out.say(
                    Weight::Warning,
                    "The blank would bend for good under its own weight before the press comes; \
                     its sag was computed as if it did not. Support it nearer.",
                );
            }
        }
        if let Some(t) = &self.tuned {
            out = t.told(out);
        }
        if let Some(r) = &self.formed.released {
            // The yield surface grows and does not move (docs/design/sheet-forming.md), and
            // where the sheet was bent both ways is not looked for: said each time.
            out = out.number("sprung", r.most).say(
                Weight::Note,
                "Where the sheet is bent there and back, as over the edge of a die, the springback \
                 comes out too large for many steels. Take it there as the most to expect, and \
                 try a first part before the tools are cut to it.",
            );
            if !r.rested {
                out = out.say(
                    Weight::Warning,
                    "The sheet did not come to rest out of its tools: the springback is not \
                     final.",
                );
            }
        }
        out
    }

    /// What is to say of single presses.
    fn told_by_press(&self, mut out: FormValues) -> FormValues {
        let all = &self.formed.stages;
        if all.len() > 1 {
            let row = |(k, d): (usize, &kangal_forming::Done)| {
                let sprung = match d.sprung {
                    Some((most, _)) => FormCell::from(most),
                    None => FormCell::from(String::new()),
                };
                let own = [(k + 1) as f64, d.stroke, d.force, d.kinetic];
                own.map(FormCell::from)
                    .into_iter()
                    .chain([sprung])
                    .collect()
            };
            out = out.table("stages", all.iter().enumerate().map(row).collect());
        }
        for (k, d) in all.iter().enumerate() {
            let press = k + 1;
            if d.lifted {
                out = out.say(
                    Weight::Warning,
                    format!(
                        "In press {press} the beads push the blank holder away: it needs more \
                         force."
                    ),
                );
            }
            if d.sprung.is_some_and(|(_, rested)| !rested) {
                out = out.say(
                    Weight::Warning,
                    format!("The sheet did not come to rest before press {press}."),
                );
            }
        }
        out
    }

    pub(super) fn computed(self, bodies: &[BodyOf], mut notes: Vec<String>) -> Computed {
        let drawn = Drawn {
            frame: &self.setup.frame,
            triangles: &self.formed.triangles,
        };
        let first = &self.formed.shapes[0];
        let skin = drawn.skin(&first.points, &first.thickness);
        let released = self.formed.released.as_ref().map(|r| &r.shape);
        let shapes: Vec<&Shape> = self.formed.shapes.iter().chain(released).collect();
        let steps = shapes.iter().map(|s| self.step(s, &drawn, &skin));
        let mut steps: Vec<Step> = steps.collect();
        let gone = &self.formed.gone_at;
        for (k, step) in steps.iter_mut().enumerate() {
            if gone.iter().any(|g| *g <= k) {
                step.hidden = drawn.without(|n| gone[n] > k);
            }
        }
        let mut rows: Vec<Vec<FormCell>> = shapes.iter().map(|s| self.row(s)).collect();
        if let (Some(_), Some(row)) = (released, rows.last_mut()) {
            row[0] = FormCell::from("let go".to_owned());
        }
        let values = Values::Form(self.values(rows));
        if let Some(r) = &self.formed.released {
            notes.push(format!(
                "The last step at {:.3} mm is the sheet out of its tools.",
                r.shape.depth
            ));
        }
        let solved = bodies[self.setup.body].id.map(|body| SolvedBody {
            body,
            nodes: [0, skin.nodes.len()],
            skin: [0, skin.triangles.len()],
        });
        Computed {
            values,
            elements: self.formed.triangles.len(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved.into_iter().collect(),
                joints: Vec::new(),
                notes,
            },
            fields: Fields {
                skin: Arc::new(skin),
                steps,
            },
        }
    }
}

/// The limit and what of the sheet lies nearest to it.
pub(super) fn limit_lines(
    limit: f64,
    major: &[f64],
    minor: &[f64],
) -> Vec<(String, Vec<[f64; 2]>)> {
    let mut out = vec![("Sheet".to_owned(), front(major, minor))];
    if limit > 0.0 {
        out.insert(0, ("Necking limit".to_owned(), limits::curve(limit)));
    }
    out
}

pub(super) fn judge_necking(out: FormValues, used: f64, limit: f64, measured: bool) -> FormValues {
    if limit <= 0.0 {
        return out.say(
            Weight::Warning,
            "The material does not harden, so there is no limit of necking to hold the strains \
             against: give its curve or the measured limit.",
        );
    }
    let share = 100.0 * used;
    let out = match used {
        u if u >= 1.0 => out.say(
            Weight::Critical,
            format!("The sheet necks and tears: {share:.0} % of the limit are used."),
        ),
        u if u >= CLOSE => out.say(
            Weight::Warning,
            format!("The sheet is close to necking: {share:.0} % of the limit are used."),
        ),
        _ => out.say(
            Weight::Good,
            format!("{share:.0} % of the necking limit are used."),
        ),
    };
    match measured {
        true => out,
        false => out.say(
            Weight::Note,
            format!(
                "The limit is estimated from the hardening of the material ({limit:.3} where the \
                 sheet cannot get narrower). A measured one is better: type it in the case."
            ),
        ),
    }
}
