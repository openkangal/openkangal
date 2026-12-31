// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gate Search study (docs/design/moulding.md, "The best gate"): many places
//! are looked at by how far the melt has to go, the best ones are filled.

use super::{failed, melt_of, on_faces_of, why, Asked, STAGES};
use crate::analysis::{FieldValues, FormCell, FormValues, Item, ItemId, Load, Settings, Study};
use crate::analysis::{Values, Weight, GATE_FACES, GATE_SEARCH};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::faces;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::build::Shape;
use crate::engines::{on_faces, BodyOf, Computed, Engine, Job, OnMesh, Outcome, Parts};
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use kangal_analysis::structure::skin_of;
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_mould::{gate_places, Cavity, GatePlaces};
use std::sync::Arc;

struct GateEngine;

fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    const NONE: AnalysisError = AnalysisError::BadInput("the settings of the search");
    let own = study.kind.form().filter(|f| f.of.id == GATE_SEARCH.id);
    Ok(own.ok_or(NONE)?.settings)
}

/// The nodes a gate may stand at; none: the whole skin.
fn allowed(job: &Job, solid: &Shape, meshed: &Meshed) -> Result<Vec<u32>, AnalysisError> {
    let own = |l: &&Item<Load>| l.what.is_form(GATE_FACES.id);
    let mut out = Vec::new();
    for item in job.study.loads.iter().filter(own) {
        let on = faces(solid, &job.a.with_groups(&item.supports, &item.groups));
        if on.is_empty() {
            return Err(why(format!("{} is on no face of the body", item.name)));
        }
        out.extend(on_faces_of(meshed, &on));
    }
    Ok(out)
}

fn searched(job: &Job, body: &BodyOf, meshed: &Meshed, watch: &mut Watch) -> Outcome {
    let s = settings(job.study)?;
    let asked = Asked::to_fill(&s);
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let (m, melt) = melt_of(job, body)?;
    let cavity = Cavity::new(meshed.mesh()).map_err(failed)?;
    let allowed = allowed(job, body.solid, meshed)?;
    let process = asked.process(cavity.volume());
    let ask = watch.stopped;
    let stopped = || ask();
    let mut told = |part: f64| {
        job.telling.part(part, STAGES);
    };
    let found = gate_places(
        &cavity,
        &melt,
        &process,
        &allowed,
        0.5 * s.get("width"),
        s.count("tries"),
        &mut told,
        &stopped,
    )
    .map_err(failed)?;
    Ok(computed(job, &found, meshed, body.id, &m.name))
}

fn values(found: &GatePlaces, meshed: &Meshed, plastic: &str) -> FormValues {
    let at = meshed.places();
    let row = |r: &kangal_mould::Ranked| {
        let p = at[r.node as usize];
        let own = [p.x, p.y, p.z, r.pressure, r.force, r.full];
        own.map(FormCell::from).to_vec()
    };
    let mut out =
        FormValues::of(&GATE_SEARCH).table("places", found.ranked.iter().map(row).collect());
    let Some(best) = found.ranked.first() else {
        return out;
    };
    let p = at[best.node as usize];
    out = out
        .number("pressure", best.pressure)
        .number("force", best.force)
        .number("x", p.x)
        .number("y", p.y)
        .number("z", p.z);
    let (weight, text) = match best.full > 1.0 - 1e-6 {
        true => (
            Weight::Good,
            format!(
                "Of the places tried, ({:.1}, {:.1}, {:.1}) fills the part with the least \
                 pressure: {:.1} MPa.",
                p.x, p.y, p.z, best.pressure
            ),
        ),
        false => (
            Weight::Critical,
            "From no place tried does the part fill: use more gates, more pressure, a warmer \
             melt or thicker walls."
                .to_owned(),
        ),
    };
    out.say(weight, text).say(
        Weight::Note,
        format!(
            "For one gate and {plastic}, by pressure alone. Whether a mark may be there, where \
             fronts meet and whether the mould can have a runner there is for you to judge: fill \
             the part from the chosen place in a Mould Filling study."
        ),
    )
}

fn computed(
    job: &Job,
    found: &GatePlaces,
    meshed: &Meshed,
    id: Option<ItemId>,
    plastic: &str,
) -> Computed {
    let drawn = skin_of(&[meshed]);
    let reach = super::outcome::to_all(&[meshed], &found.reach);
    let step = Step {
        forms: vec![FieldValues::plain(GATE_SEARCH.fields[0], reach)],
        ..Step::default()
    };
    let skin = Skin {
        nodes: drawn.nodes,
        triangles: drawn.triangles,
        parabolic: job.parabolic(),
        faces: Vec::new(),
    };
    let fields = Fields {
        skin: Arc::new(skin),
        steps: vec![step],
    };
    let ids: Vec<ItemId> = id.into_iter().collect();
    Computed {
        values: Values::Form(values(found, meshed, plastic)),
        elements: meshed.elements(),
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(&ids, &drawn.bodies),
            joints: Vec::new(),
            notes: Vec::new(),
        },
        fields: on_faces(fields, &[meshed]),
    }
}

impl OnMesh for GateEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn on_solid(&self, job: &Job, _solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        searched(job, &job.bodies()?[0], meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let bodies = job.bodies()?;
        let [body] = bodies.as_slice() else {
            return Err(why(
                "a gate is sought for one body: leave the others out of the analysis",
            ));
        };
        let made = meshes.make(job.a, job.study, None, watch)?;
        searched(job, body, &made[0], watch)
    }
}

pub(in crate::forms) static WINDOW: Window = Window {
    form: &GATE_SEARCH,
    engine: Engine::Mesh(&GateEngine),
    entries: None,
    create: |_| study(&GATE_SEARCH),
    loads: &[|_| load(GATE_SEARCH.loads[0])],
    group: "tb_ana_gate_search",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_gate_search", CASE), ("ana_gate_faces", FACES)],
};

/// A nozzle over a wall, and the places beside it that were tried.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.06, 0.74), (0.94, 0.74)]),
    Stroke::Line(Plain, &[(0.06, 0.9), (0.94, 0.9)]),
    Stroke::Dot(Plain, (0.18, 0.62), 0.04),
    Stroke::Dot(Plain, (0.82, 0.62), 0.04),
    Stroke::Arrow(Accent, (0.5, 0.1), (0.5, 0.7)),
];

/// The part of a wall where one may be.
const FACES: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.08, 0.3), (0.92, 0.3), (0.92, 0.8), (0.08, 0.8)]),
    Stroke::Closed(
        Accent,
        &[(0.3, 0.42), (0.7, 0.42), (0.7, 0.68), (0.3, 0.68)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_gate_search", "Gate Search", ""),
    (
        "prompt_ana_case_gate_search",
        "Say how the mould is filled, then OK",
        "",
    ),
    (
        "map_ask_gate_search",
        "From which place does a plastic part fill with the least pressure?",
        "",
    ),
    ("tb_ana_gate_search", "GATE SEARCH", ""),
    ("ana_gate_faces", "Faces for Gates", ""),
    (
        "err_ana_no_gate_search",
        "Add a Gate Search study first",
        "",
    ),
    ("f_ana_gate_tries", "Places filled from to compare", ""),
    ("f_ana_gate_places", "The best places", ""),
    (
        "ana_gate_reach",
        "Farthest way of the melt, times that of the best place",
        "",
    ),
    ("ana_gate_best_pressure", "Pressure at the best gate", ""),
    ("ana_gate_best_x", "Best gate, X", ""),
    ("ana_gate_best_y", "Best gate, Y", ""),
    ("ana_gate_best_z", "Best gate, Z", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/gate_search.rs",
    "crates/kangal-cmd-analysis/src/forms/moulding/gate_search.rs",
    "crates/kangal-mould/src/gates.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_gate_search",
        summary: en("Adds a case that finds the place of a gate from which a plastic part fills with the least pressure."),
        when: en("Before a Mould Filling study, when it is open where the melt comes in."),
        steps: &[
            en("Click Gate Search, say how warm the melt and the mould are and how fast it is filled, and click OK."),
            en("If a mark may only be on some faces, click Faces for Gates and pick them."),
            en("Click Compute. The table lists the best places; the picture shows how good each place of the skin is."),
        ],
        inputs: &[
            en("Melt, Mould, Filled in, Highest pressure, Contact, Mould opens along: as in Mould Filling."),
            en("Diameter: of the gate."),
            en("Places filled from to compare: each takes as long as a Mould Filling study."),
        ],
        creates: en("Gate Search.n with its solution and a sensor; one undo step."),
        shortcuts: NONE,
        tips: en("About 80 places are looked at by the way to the farthest corner, longer through thin walls. The best that do not lie beside each other are then filled. One gate only, judged by pressure alone."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, GATE_SEARCH); forms::moulding::gate_search -> kangal_mould::gate_places", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_gate_faces",
        summary: en("Says on which faces the gate may be that Gate Search looks for."),
        when: en("When the faces that are seen must stay without a mark. Without it the whole skin counts."),
        steps: &[en("Click the faces, and click OK.")],
        inputs: &[
            en("Case: which search it goes into; asked for only when there are several."),
            en("Faces: a gate may be anywhere on them."),
        ],
        creates: en("Faces for Gates.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The back of a cover and the foot of a housing are the usual ones."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
