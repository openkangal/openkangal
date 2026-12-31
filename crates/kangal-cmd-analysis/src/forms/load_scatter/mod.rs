// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Scatter study (docs/design/load-scatter.md): parts are drawn whose
//! loads are a little larger or smaller, their stresses are the sums of the
//! cases times these factors, and every place keeps mean, spread and how often
//! it was above the limit. Nothing is solved.

mod window;

pub(super) use window::WINDOW;

use super::on_voxels::refuse;
use crate::analysis::{
    FieldValues, FormCell, FormValues, Values, Weight, LOAD_SCATTER, SCATTERED, SCATTER_ABOVE,
    SCATTER_MEAN, SCATTER_MOVED, SCATTER_MOVED_SPREAD, SCATTER_SPREAD,
};
use crate::analysis_fields::{Fields, Step};
use crate::analysis_stress::von_mises;
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_field::larger;
use kangal_optimize::scatter::{counted, drawn, Law, NoShare};
use kangal_optimize::Moments;

const SEED: u64 = 1;

/// A case at the nodes of the skin, with the spread of its load as a part of
/// it.
struct Case<'a> {
    stress: &'a [[f64; 6]],
    moved: &'a [DVec3],
    spread: f64,
}

/// What the parts have at every node.
struct Seen {
    stress: Vec<Moments>,
    moved: Vec<Moments>,
    above: Vec<usize>,
    /// Parts that are above the limit at some node.
    failed: usize,
    parts: usize,
}

/// The factor of each case in every part.
fn factors(cases: &[Case], parts: usize) -> Result<Vec<Vec<f64>>, NoShare> {
    let law = |c: &Case| match c.spread > 0.0 {
        true => Law::Normal {
            mean: 1.0,
            spread: c.spread,
        },
        false => Law::Fixed(1.0),
    };
    let laws: Vec<Law> = cases.iter().map(law).collect();
    drawn(&laws, parts, SEED)
}

/// Looks at every node of every part; none when it was stopped.
fn looked(
    cases: &[Case],
    factors: &[Vec<f64>],
    limit: Option<f64>,
    stopped: &dyn Fn() -> bool,
) -> Option<Seen> {
    let nodes = cases.first().map_or(0, |c| c.stress.len());
    let mut out = Seen {
        stress: vec![Moments::default(); nodes],
        moved: vec![Moments::default(); nodes],
        above: vec![0; nodes],
        failed: 0,
        parts: factors.len(),
    };
    for own in factors {
        if stopped() {
            return None;
        }
        let mut is_failed = false;
        for n in 0..nodes {
            let mut s = [0.0; 6];
            let mut u = DVec3::ZERO;
            for (c, f) in cases.iter().zip(own) {
                for (s, v) in s.iter_mut().zip(&c.stress[n]) {
                    *s += f * v;
                }
                u += *f * c.moved[n];
            }
            // The equivalent stress is taken in each part and then averaged:
            // that of the mean components is another one.
            let v = von_mises(&s);
            out.stress[n].take(v);
            out.moved[n].take(u.length());
            if limit.is_some_and(|l| v > l) {
                out.above[n] += 1;
                is_failed = true;
            }
        }
        out.failed += usize::from(is_failed);
    }
    Some(out)
}

fn most(all: &[Moments], of: impl Fn(&Moments) -> f64) -> (usize, f64) {
    let all = all.iter().map(of).enumerate();
    all.fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a })
}

fn values(seen: &Seen, limit: Option<f64>, place: &dyn Fn(usize) -> String) -> FormValues {
    let (at, stress) = most(&seen.stress, Moments::mean);
    let (wide_at, spread) = most(&seen.stress, Moments::spread);
    let (_, moved) = most(&seen.moved, Moments::mean);
    let mut out = FormValues::of(&LOAD_SCATTER)
        .number("stress", stress)
        .number("spread", spread)
        .number("moved", moved)
        .say(
            Weight::Note,
            format!(
                "The largest mean stress, {stress:.4} MPa, lies at {} mm; it scatters most, by \
                 {spread:.4} MPa, at {} mm.",
                place(at),
                place(wide_at)
            ),
        );
    if let (Some(limit), Ok(own)) = (limit, counted(seen.failed, seen.parts)) {
        let percent = |v: f64| crate::command::number_text(100.0 * v, 3);
        let text = format!(
            "{} of {} parts are above {limit:.4} MPa somewhere: {} %, the true share lies \
             between {} and {} %.",
            own.failed,
            own.parts,
            percent(own.share),
            percent(own.bounds[0]),
            percent(own.bounds[1])
        );
        out = out.number("failing", 100.0 * own.share);
        out = match own.failed {
            0 => out.say_good("the stress", stress, text),
            _ => out.say(Weight::Warning, text),
        };
    }
    out.say(
        Weight::Note,
        "Only the loads scatter, each case by itself. Dimensions and materials change the mesh or \
         the way the part carries: Parameter Study scatters those.",
    )
}

fn compute(job: &Job) -> Outcome {
    const GONE: AnalysisError =
        AnalysisError::BadInput("a case it is made of has no fields: compute that one again");
    let own = job.study.kind.form();
    let own = own.filter(|f| f.of.id == LOAD_SCATTER.id);
    let settings = own.ok_or(AnalysisError::BadInput("the settings of the scatter"))?;
    let settings = &settings.settings;
    let mut fed: Vec<(&Fed, f64)> = Vec::new();
    for (what, spread) in SCATTERED.iter().zip(LOAD_SCATTER.settings) {
        if let Some(f) = job.fed.iter().find(|f| f.input.what == *what) {
            fed.push((f, 0.01 * settings.get(spread.id)));
        }
    }
    let (first, _) = fed.first().ok_or(GONE)?;
    let skin = &first.fields.skin;
    let nodes = skin.nodes.len();
    let mut cases = Vec::new();
    for (f, spread) in &fed {
        let step = f.fields.steps.last().ok_or(GONE)?;
        let fits = step.stress.len() == nodes && step.displacement.len() == nodes;
        if !fits || f.fields.skin != *skin {
            return Err(GONE);
        }
        cases.push(Case {
            stress: &step.stress,
            moved: &step.displacement,
            spread: *spread,
        });
    }
    let limit = Some(settings.get("limit")).filter(|l| *l > 0.0);
    let factors = factors(&cases, settings.count("parts"))
        .map_err(|_| refuse("no load scatters: give one of the cases a spread above 0"))?;
    let seen = looked(&cases, &factors, limit, &crate::progress::cancelled);
    let seen = seen.ok_or(AnalysisError::Stopped)?;
    let place = |n: usize| {
        let at = skin.nodes[n].to_array().map(|v| format!("{v:.1}"));
        at.join(", ")
    };
    let rows = fed.iter().zip(&cases).map(|((f, spread), case)| {
        let name = job.a.study(f.input.from).map_or("", |s| s.name.as_str());
        let largest = case.stress.iter().map(von_mises).fold(0.0, larger);
        vec![
            FormCell::Text(name.to_owned()),
            (100.0 * spread).into(),
            largest.into(),
        ]
    });
    let values = values(&seen, limit, &place).table("cases", rows.collect());
    let of = |all: &[Moments], f: fn(&Moments) -> f64| all.iter().map(f).collect::<Vec<f64>>();
    let share = |c: &usize| 100.0 * *c as f64 / seen.parts.max(1) as f64;
    let mut forms = vec![
        FieldValues::plain(&SCATTER_MEAN, of(&seen.stress, Moments::mean)),
        FieldValues::plain(&SCATTER_SPREAD, of(&seen.stress, Moments::spread)),
        FieldValues::plain(&SCATTER_MOVED, of(&seen.moved, Moments::mean)),
        FieldValues::plain(&SCATTER_MOVED_SPREAD, of(&seen.moved, Moments::spread)),
    ];
    if limit.is_some() {
        let above = seen.above.iter().map(share).collect();
        forms.push(FieldValues::plain(&SCATTER_ABOVE, above));
    }
    Ok(Computed {
        values: Values::Form(values),
        elements: first.solution.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: first.solution.bodies.clone(),
            ..Parts::default()
        },
        fields: Fields {
            skin: skin.clone(),
            steps: vec![Step {
                forms,
                ..Step::default()
            }],
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two pulls along one axis, 100 MPa by 10 % and 50 MPa by 20 %: their sum
    /// has the mean 150 and the spread sqrt(10² + 10²).
    #[test]
    fn pulls_along_one_axis_have_a_closed_spread() {
        let [a, b] = [100.0, 50.0].map(|v| [[v, 0.0, 0.0, 0.0, 0.0, 0.0]]);
        let moved = [DVec3::X];
        let case = |stress, spread| Case {
            stress,
            moved: &moved,
            spread,
        };
        let cases = [case(&a[..], 0.1), case(&b[..], 0.2)];
        let factors = factors(&cases, 20_000).unwrap();
        let known = 200f64.sqrt();
        let limit = 150.0 + 2.0 * known;
        let seen = looked(&cases, &factors, Some(limit), &|| false).unwrap();
        let own = &seen.stress[0];
        // Of n parts the mean is known to 1 / sqrt(n) spreads.
        assert!((own.mean() - 150.0).abs() < 4.0 * known / 20_000f64.sqrt());
        assert!(
            (own.spread() / known - 1.0).abs() < 0.03,
            "{}",
            own.spread()
        );
        // Beyond two spreads lie 2.275 %.
        let share = seen.failed as f64 / seen.parts as f64;
        assert!((share - 0.022_75).abs() < 0.005, "{share}");
        assert_eq!(seen.above[0], seen.failed);
        let v = values(&seen, Some(limit), &|_| String::new());
        assert!(v.fits(&LOAD_SCATTER) && v.numbers.contains_key("failing"));
        assert!(looked(&cases, &factors, None, &|| true).is_none());
    }

    #[test]
    fn without_a_spread_there_is_nothing_to_draw() {
        let still = Case {
            stress: &[],
            moved: &[],
            spread: 0.0,
        };
        assert_eq!(factors(&[still], 100), Err(NoShare::NoInput));
    }
}
