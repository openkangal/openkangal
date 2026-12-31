// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld Fatigue study (docs/design/weld-fatigue.md): the life of the toes of
//! welds, from the stress of the plate beside them, and of their roots, from
//! the force in the throat. What it asks for and
//! gives is `kangal_model::analysis::WELD_FATIGUE`.

mod outcome;
mod place;
mod root;
mod warm;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Load, Settings, SECOND, SOLUTION, WELD_ROOT};
use crate::engines::fatigue::stresses;
use crate::engines::{Fed, Job, Outcome};
use crate::progress;
use kangal_analysis::fatigue::weld::{Along, HotSpot, Rules, Weld};
use kangal_analysis::fatigue::{FatigueError, Loading};
use kangal_analysis::AnalysisError;
use outcome::{Found, Judging, Line, Node};
use place::Welded;

fn why(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

/// How the stress is carried on to the toe, and the distance it goes by.
pub(super) struct Reading {
    pub(super) spot: HotSpot,
    /// mm.
    pub(super) thickness: f64,
}

impl Reading {
    fn of(s: &Settings) -> Reading {
        let thickness = s.get("thickness");
        let spot = match s.chosen("read") {
            "quadratic" => HotSpot::Quadratic,
            "coarse" => HotSpot::Coarse,
            "edge" => HotSpot::Edge,
            _ => HotSpot::Linear,
        };
        Reading { spot, thickness }
    }

    /// The largest elements beside the toe the way of reading is made for,
    /// mm.
    pub(super) fn largest(&self) -> f64 {
        match self.spot {
            HotSpot::Coarse => self.thickness,
            HotSpot::Edge => 4.0,
            _ => 0.4 * self.thickness,
        }
    }

    /// How far beside the toe a picture shows it, mm.
    fn wide(&self) -> f64 {
        let places = self.spot.places(self.thickness);
        places.last().copied().unwrap_or(0.0)
    }
}

/// The class of shear along the toe that is proposed, MPa.
const SHEAR_CLASS: f64 = 80.0;

/// The class of a weld toe, MPa.
fn class(toe: &Settings) -> f64 {
    match toe.chosen("class") {
        "own" => toe.get("own_class"),
        "full" => 100.0,
        _ => 90.0,
    }
}

/// The curve and the loads of one root: no plate counts, its throat does.
fn along_root(study: &Settings, own: &Settings, loading: &Loading) -> Along {
    let shear = own.get("shear_class");
    Along {
        weld: Weld {
            class: root::class(own),
            ..base(study)
        },
        shear: (shear > 0.0).then_some(shear),
        loading: loading.clone(),
        raised: own.get("raised"),
        wanted: study.get("wanted"),
    }
}

/// What the study says of all its welds.
fn base(study: &Settings) -> Weld {
    Weld {
        rules: match study.chosen("rules") {
            "institute" => Rules::Institute,
            _ => Rules::Eurocode,
        },
        varying: study.chosen("comes") == "table",
        safety: study.get("safety"),
        ..Weld::new(1.0)
    }
}

/// The curve and the loads of one toe.
fn along(study: &Settings, toe: &Settings, loading: &Loading) -> Along {
    let on_a_plate = toe.chosen("read") != "edge";
    let thickness = (toe.get("thickness"), toe.get("weaker"));
    let shear = toe.get("shear_class");
    Along {
        weld: Weld {
            class: class(toe),
            thickness: on_a_plate.then_some(thickness),
            ..base(study)
        },
        shear: (shear > 0.0).then_some(shear),
        loading: loading.clone(),
        raised: toe.get("raised"),
        wanted: study.get("wanted"),
    }
}

/// How the loads come: of one case, or from it to a second one.
fn loading(job: &Job, study: &Settings, two: bool) -> Result<Loading, AnalysisError> {
    let table = || job.study.course("comes").iter().map(|p| p[1]);
    Ok(match (study.chosen("comes"), two) {
        ("zero", false) => Loading::ZeroToMax,
        ("zero", true) => Loading::between_two(),
        ("reversed", false) => Loading::Reversed,
        ("table", false) => Loading::History(table().collect()),
        _ => {
            return Err(why(
                "between two cases the loads only go from one to the other and back: choose that, or no second case",
            ))
        }
    })
}

/// Judges the toe at `place` and puts its lines into `found`.
fn weld(
    found: &mut Found,
    place: &Welded,
    toe: &Settings,
    along: &Along,
    cases: &[&[[f64; 6]]],
) -> Result<(), AnalysisError> {
    let failed = |e| match e {
        FatigueError::Stopped => AnalysisError::Stopped,
        other => why(format!("{}: {other}", place.name)),
    };
    let reading = Reading::of(toe);
    for (i, line) in place.lines.iter().enumerate() {
        if progress::cancelled() {
            return Err(AnalysisError::Stopped);
        }
        let mut nodes = Vec::new();
        for t in line {
            let read = |f: &&[[f64; 6]]| {
                place
                    .plate
                    .structural(t, f, reading.spot, reading.thickness)
            };
            let Some(read) = cases.iter().map(read).collect::<Option<Vec<_>>>() else {
                found.beside_the_plate += 1;
                continue;
            };
            let judged = along.judge(t, &read).map_err(failed)?;
            nodes.push(Node {
                toe: *t,
                judged,
                stress: read,
                at: Some(place.plate.nodes[t.node as usize]),
            });
        }
        if nodes.is_empty() {
            continue;
        }
        let name = match place.lines.len() {
            1 => place.name.clone(),
            _ => format!("{}, line {}", place.name, i + 1),
        };
        found.note_mesh(&name, &reading, line);
        found.lines.push(Line::new(name, nodes, line));
        found.paint(place, &reading);
    }
    Ok(())
}

fn compute(job: &Job) -> Outcome {
    const GONE: AnalysisError = AnalysisError::BadInput("the stresses of the other case");
    let study = job.study.kind.form().ok_or(GONE)?.settings;
    let fed: &Fed = (job.fed.iter().find(|f| f.input.what == SOLUTION)).ok_or(GONE)?;
    let own = &fed.fields.steps.first().ok_or(GONE)?.stress;
    let factor = fed.input.factor;
    let own: Vec<[f64; 6]> = own.iter().map(|s| s.map(|v| factor * v)).collect();
    let second = stresses(job, SECOND, fed)?;
    let loading = loading(job, &study, second.is_some())?;
    let mut found = Found::new(job, fed, &study);
    let mut worst: Option<Judging> = None;
    let mut reserve = (f64::INFINITY, 0);
    for l in &job.study.loads {
        let Load::Form(form) = l.what else { continue };
        let before = found.lines.len();
        let along = if l.what.is_form(WELD_ROOT.id) {
            let along = along_root(&study, &form.settings, &loading);
            let other = job.fed.iter().find(|f| f.input.what == SECOND);
            root::judge(job, (fed, other), (l, &form.settings), &along, &mut found)?;
            along
        } else {
            let place = Welded::of(job, fed, l)?;
            let along = along(&study, &form.settings, &loading);
            let all = [Some(own.as_slice()), second];
            let cases: Option<Vec<_>> = (all.into_iter().flatten())
                .map(|c| c.get(place.nodes.clone()))
                .collect();
            weld(
                &mut found,
                &place,
                &form.settings,
                &along,
                &cases.ok_or(GONE)?,
            )?;
            found.weaker |= along.weld.thickness.is_some_and(|t| t.0 > 25.0);
            along
        };
        found.classes.insert(form.settings.chosen("class"));
        found.shear_as_proposed |= along.shear == Some(SHEAR_CLASS);
        if along.shear.is_none() {
            found.without_shear.push(l.name.clone());
        }
        for (i, line) in found.lines.iter().enumerate().skip(before) {
            let node = line.worst();
            if worst.as_ref().is_none_or(|w| node.judged.used() > w.used()) {
                worst = Some(Judging::of(i, node));
            }
            // The least reserve can stand elsewhere, and where nothing is
            // used it alone tells the weakest place.
            for node in &line.nodes {
                let own = along.reserve_below(reserve.0, &node.toe, &node.stress);
                if let Some(own) = own.map_err(|e| why(e.to_string()))? {
                    reserve = (own, i);
                    if worst.as_ref().is_none_or(|w| w.used() == 0.0) {
                        worst = Some(Judging::of(i, node));
                    }
                }
            }
        }
    }
    let mut worst = worst.ok_or_else(|| {
        why("the plate ends too close to the weld to read the stress beside it: check the thickness, or read it at an edge")
    })?;
    worst.reserve = reserve;
    found.computed(&worst)
}
