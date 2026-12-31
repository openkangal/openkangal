// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forming study and Blank Estimate (docs/design/sheet-forming.md): what the
//! document says is turned into a study of `kangal-forming`. What they ask for
//! and give is `kangal_model::analysis::{FORMING, BLANK_ESTIMATE}`.

mod blank;
mod outcome;
mod place;
mod shell;
mod tools;
mod window;
mod words;

pub(super) use window::{BLANK_WINDOW, WINDOW};

use crate::analysis::{Settings, Study};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use crate::material::Material;
use kangal_analysis::{AnalysisError, Watch};
use kangal_forming::{
    bead_hold, correct, follow, Course, Directions, FormingError, Metal, Plan, Wish, YieldLaw,
};
use outcome::{Found, Tuned};
use place::refused;
use tools::{set_up, Setup};

const STAGES: usize = 50;
/// The blank gets about so many triangles without a size of its own.
const TRIANGLES: f64 = 2500.0;
/// Points through the thickness: enough for the springback.
const LAYERS: usize = 7;
/// The tools leave their faces by at most this part of the thickness.
const SAG: f64 = 0.02;
/// A part that comes this near is good enough without another word, mm.
const LEAST_OFF: f64 = 0.1;

/// The settings of the study of this form.
fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().map(|f| f.settings);
    own.ok_or(AnalysisError::BadInput("the settings of the forming"))
}

fn failed(e: FormingError) -> AnalysisError {
    match e {
        FormingError::Stopped => AnalysisError::Stopped,
        e => refused(e.to_string()),
    }
}

/// The metal of a sheet, and what has to be said of it.
fn metal(
    m: &Material,
    yields: YieldLaw,
    kelvin: f64,
) -> Result<(Metal, Option<String>), AnalysisError> {
    let name = &m.name;
    if !(m.young_modulus > 0.0 && m.density > 0.0) {
        return Err(refused(format!(
            "{name} lacks its density or Young's modulus"
        )));
    }
    let (curve, note) = match m.full_data().hardening_at(kelvin) {
        Ok(h) => (h.points, None),
        Err(why) if m.yield_strength > 0.0 => {
            let note = format!(
                "{name} gives no hardening curve ({why}): it yields at its yield strength and \
                 never carries more. Sheets thin far too much then"
            );
            (vec![[0.0, m.yield_strength]], Some(note))
        }
        Err(why) => {
            return Err(refused(format!(
                "forming needs the stress-strain curve of {name}: {why}"
            )))
        }
    };
    let own = Metal {
        young: m.young_modulus,
        poisson: m.poisson_ratio,
        // kg to t.
        density: 1e-3 * m.density_per_mm3(),
        curve,
        yields,
    };
    Ok((own, note))
}

/// How the sheet yields, and its mean r-value.
fn law(s: &Settings) -> Result<(YieldLaw, f64), AnalysisError> {
    let mut d = Directions {
        r: ["r0", "r45", "r90"].map(|id| s.get(id)),
        ..Directions::default()
    };
    let law = match s.chosen("law") {
        "even" => return Ok((YieldLaw::even(), 1.0)),
        "hill" => YieldLaw::hill(&d),
        _ => {
            d.strength = [1.0, s.get("s45"), s.get("s90")];
            d.both = [s.get("both"), s.get("r_both")];
            let exponent = match s.chosen("lattice") {
                "body" => 6.0,
                _ => 8.0,
            };
            YieldLaw::barlat(&d, exponent)
        }
    };
    Ok((law.map_err(|e| failed(e.into()))?, d.mean_r()))
}

/// Size of a triangle that divides `area` as usual.
fn usual_size(area: f64) -> f64 {
    // An even triangle of side 1 has an area of 0.433.
    (area / (0.433 * TRIANGLES)).sqrt()
}

struct FormingEngine;

impl OnBodies for FormingEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = settings(job.study)?;
        let mut setup = set_up(job, bodies, &s, watch.stopped)?;
        let (yields, mean_r) = law(&s)?;
        let own = &bodies[setup.body];
        let material = own.material.as_deref();
        let material = material.ok_or_else(|| refused("the blank has no material"))?;
        let (metal, note) = metal(material, yields, job.kelvin())?;
        let held = round_beads(&mut setup, &metal, s.get("friction"));
        let trim = s.get("trim");
        let plan = Plan {
            friction: s.get("friction"),
            // m/s to mm/s.
            speed: 1e3 * s.get("speed"),
            layers: LAYERS,
            shapes: s.count("shapes"),
            release: s.is_on("release"),
            trim: (trim > 0.0).then_some(trim),
            // Each press has its own stroke and holder.
            ..Plan::default()
        };
        let stopped = watch.stopped;
        let mut go_on = |done: f64| !stopped() && job.telling.part(done, STAGES);
        let (blank, course) = (&setup.blank, &setup.course);
        let (formed, tuned) = if s.is_on("release") && s.is_on("correct") {
            let wish = Wish {
                rounds: s.count("rounds"),
                tolerance: match s.get("off") {
                    v if v > 0.0 => v,
                    _ => f64::max(LEAST_OFF, 0.1 * blank.thickness),
                },
            };
            let done = correct(blank, &metal, course, &plan, wish, &mut go_on);
            let (formed, tuned) = Tuned::of(done.map_err(failed)?, wish.tolerance);
            (formed, Some(tuned))
        } else {
            let done = follow(blank, &metal, course, &plan, &mut go_on);
            (done.map_err(failed)?, None)
        };
        let given = s.get("limit");
        let found = Found {
            formed,
            tuned,
            limit: if given > 0.0 { given } else { metal.necking() },
            measured: given > 0.0,
            mean_r,
            setup,
        };
        Ok(found.computed(bodies, note.into_iter().chain(held).collect()))
    }
}

/// Works out what round beads hold, and tells it.
fn round_beads(setup: &mut Setup, metal: &Metal, friction: f64) -> Vec<String> {
    let thick = setup.blank.thickness;
    let Course { stages, .. } = &mut setup.course;
    let mut out = Vec::new();
    for bead in stages.iter_mut().flat_map(|s| &mut s.beads) {
        if let Some(radius) = bead.radius {
            bead.hold = bead_hold(metal, thick, radius, friction);
            out.push(format!(
                "A round bead of radius {radius:.3} mm is taken to hold the sheet with {:.0} N \
                 on each mm, from bending it six times and from friction. A detailed bead \
                 computation gives about a seventh less.",
                bead.hold
            ));
        }
    }
    out
}
