// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Layers study: a stack on a body or on a plate.

use super::super::given::{condition, refused};
use super::{asked, cell, colours, films, named, numbers, PERCENT, POINTS};
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight, LIGHT_LAYERS};
use crate::engines::{Job, Outcome};
use kangal_analysis::AnalysisError;
use kangal_optics::layers::{meet, Met, Plate, Swing};
use kangal_optics::surface::Film;
use kangal_optics::OpticsError;
use kangal_response::Complex;

/// A plate that swallows more than this is none light goes through; its faces
/// are taken without it.
const DARK: f64 = 1e-3;
/// Layers thicker than this, nm, throw stripes no eye sees.
const THICK: f64 = 20_000.0;
const DEGREES: u32 = 89;

struct Stack {
    films: Vec<Film>,
    before: f64,
    behind: Complex,
    plate: Option<Plate>,
}

impl Stack {
    fn of(s: &Settings, films: Vec<Film>) -> Result<Stack, AnalysisError> {
        let (before, index, loss) = (s.get("before"), s.get("behind"), s.get("behind_loss"));
        let is_plate = s.chosen("body") == "plate";
        if is_plate && loss > DARK {
            return Err(condition(
                "a plate that swallows so much lets nothing through: take the body as endless",
            ));
        }
        let rear = match s.chosen("rear") {
            "same" => films.iter().rev().copied().collect(),
            _ => Vec::new(),
        };
        let plate = is_plate.then(|| Plate {
            around: before,
            index,
            loss,
            thick: s.get("thick"),
            front: films.clone(),
            rear,
        });
        Ok(Stack {
            films,
            before,
            behind: Complex::new(index, loss),
            plate,
        })
    }

    fn one(&self, angle: f64, nm: f64, swing: Swing) -> Result<Met, OpticsError> {
        let ends = [Complex::from(self.before), self.behind];
        meet(&self.films, ends, self.before * angle.sin(), nm, swing)
    }

    /// The parts of the light thrown back and let through.
    fn shares(&self, angle: f64, nm: f64, swing: Swing) -> Result<[f64; 2], OpticsError> {
        match &self.plate {
            Some(p) => {
                let all = p.meet(self.before * angle.sin(), nm, swing)?;
                Ok([all.reflected, all.passed])
            }
            None => {
                let m = self.one(angle, nm, swing)?;
                Ok([m.reflected, m.passed])
            }
        }
    }

    /// Of both swings.
    fn both(&self, angle: f64, nm: f64) -> Result<[[f64; 2]; 2], OpticsError> {
        let [a, b] = Swing::BOTH;
        Ok([self.shares(angle, nm, a)?, self.shares(angle, nm, b)?])
    }

    /// Lines over what `at` names, an angle and a wavelength for each point.
    /// Where light cannot get in there is no point.
    fn lines(&self, at: impl Iterator<Item = (f64, f64, f64)>, split: bool) -> Vec<Line> {
        let mut back = [Vec::new(), Vec::new()];
        let (mut mean, mut on) = (Vec::new(), Vec::new());
        for (x, angle, nm) in at {
            let Ok([a, b]) = self.both(angle, nm) else {
                continue;
            };
            back[0].push([x, PERCENT * a[0]]);
            back[1].push([x, PERCENT * b[0]]);
            mean.push([x, 0.5 * PERCENT * (a[0] + b[0])]);
            on.push([x, 0.5 * PERCENT * (a[1] + b[1])]);
        }
        let [across, within] = back;
        let mut out = vec![("back".to_owned(), mean), ("through".to_owned(), on)];
        if split {
            out.push(("back, across the plane (s)".to_owned(), across));
            out.push(("back, in the plane (p)".to_owned(), within));
        }
        out
    }
}

fn layer_rows(stack: &Stack, mets: &[Met; 2], nm: f64) -> Vec<Vec<FormCell>> {
    let of = |(i, f): (usize, &Film)| {
        vec![
            ((i + 1) as f64).into(),
            f.index.into(),
            f.loss.into(),
            f.thick.into(),
            (f.index * f.thick / nm).into(),
            cell(PERCENT * mets[0].taken[i]),
            cell(PERCENT * mets[1].taken[i]),
        ]
    };
    stack.films.iter().enumerate().map(of).collect()
}

pub(super) fn compute(job: &Job) -> Outcome {
    let s = asked(job, &LIGHT_LAYERS)?;
    let stack = Stack::of(&s, films(job))?;
    let (nm, angle) = (s.get("main"), s.get("angle"));
    let [a, b] = stack.both(angle, nm).map_err(refused)?;
    let mean = |i: usize| 0.5 * PERCENT * (a[i] + b[i]);
    let mut mets = None;
    if stack.plate.is_none() {
        let [x, y] = Swing::BOTH.map(|w| stack.one(angle, nm, w));
        mets = Some([x.map_err(refused)?, y.map_err(refused)?]);
    }
    let swings = Swing::BOTH.into_iter().zip([a, b]).enumerate();
    let swings = swings.map(|(i, (swing, [back, on]))| {
        let phase = mets.as_ref().map_or(f64::NAN, |m| m[i].back.phase());
        vec![
            FormCell::Text(named(swing).to_owned()),
            cell(PERCENT * back),
            cell(PERCENT * on),
            cell(PERCENT * (1.0 - back - on)),
            cell(phase),
        ]
    });
    let swings = swings.collect();
    let over = colours(&s, POINTS + 1)?;
    let over_colours = stack.lines(over.iter().map(|nm| (*nm, angle, *nm)), angle > 0.0);
    let by_angle = (0..=DEGREES).map(|d| f64::from(d).to_radians());
    let over_angles = stack.lines(by_angle.map(|a| (a, a, nm)), true);
    let own = &over_colours[0].1;
    let least = own.iter().min_by(|p, q| p[1].total_cmp(&q[1]));
    let most = own.iter().max_by(|p, q| p[1].total_cmp(&q[1]));
    let place = |p: Option<&[f64; 2]>| p.map_or(f64::NAN, |p| p[0]);
    let mut out = FormValues::of(&LIGHT_LAYERS)
        .number("reflected", mean(0))
        .number("passed", mean(1))
        .number("taken", PERCENT - mean(0) - mean(1))
        .number("least", place(least))
        .number("most", place(most))
        .table("swings", swings);
    if let Some(m) = &mets {
        if !stack.films.is_empty() {
            out = out.table("layers", layer_rows(&stack, m, nm));
        }
    } else {
        let text = "In the plate light is added as light and not as waves: it shows no stripes, and the phase is not told.";
        out = out.say(Weight::Note, text);
    }
    if stack.films.is_empty() {
        out = out.say(
            Weight::Note,
            "No layers are typed: this is the bare face. Add a Stack of Layers.",
        );
    }
    if stack.films.iter().any(|f| f.thick > THICK) {
        let text = "A layer is thicker than 20 000 nm: the many narrow stripes over the colours are not seen with light that is not that of a laser.";
        out = out.say(Weight::Warning, text);
    }
    out = out
        .say(
            Weight::Note,
            "The indices are taken as the same for all colours of the diagram.",
        )
        .chart("colours", over_colours)
        .chart("angles", over_angles);
    numbers(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_bare_plate_throws_back_what_both_faces_do() {
        let plate = Filled::usual(&LIGHT_LAYERS).with("body", 1.0).unwrap();
        let plate = plate.with("behind", 1.5168).unwrap().settings;
        let stack = Stack::of(&plate, Vec::new()).unwrap();
        let [a, b] = stack.both(0.0, 550.0).unwrap();
        assert!((a[0] - 0.080_917_3).abs() < 1e-7 && (a[0] - b[0]).abs() < 1e-12);
        let lines = stack.lines([(550.0, 0.0, 550.0)].into_iter(), false);
        assert_eq!(lines.len(), 2);
        assert!((lines[0].1[0][1] + lines[1].1[0][1] - 100.0).abs() < 1e-9);
        let dark = Filled::usual(&LIGHT_LAYERS).with("body", 1.0).unwrap();
        let dark = dark.with("behind_loss", 3.0).unwrap().settings;
        assert!(Stack::of(&dark, Vec::new()).is_err());
    }
}
