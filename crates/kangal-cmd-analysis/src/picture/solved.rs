// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known of the solution of a study that is up to date: the
//! fields, and while they are at hand the mesh, the solids and their materials.

use super::inside::Inside;
use super::values::Frame;
use crate::analysis::{
    bends_far, Analysis, ItemId, Load, SolvedBody, StaticValues, StressPeaks, Study, Support,
    SupportAxes, SystemAxes, RESIDUAL, SOLUTION, TEMPERATURE,
};
use crate::analysis_bodies::{has_values_by_place, material_of_body};
use crate::analysis_body_meshes::{plan, Planned};
use crate::analysis_case::axes_of;
use crate::analysis_fields::{Fields, Step};
use crate::analysis_reference::ReferenceGeometry;
use crate::analysis_sensors::safety;
use crate::analysis_source::Sources;
use crate::analysis_state::{current_fields, current_solution, material, mesh_stamp};
use crate::analysis_structure::load_of_mass;
use crate::build::Shape;
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::{structure, Meshed, VolumePull};
use std::sync::Arc;

/// The deformed shape is drawn with its largest displacement this part of
/// the part's diagonal, unless the user says otherwise.
const SHOWN_PART: f64 = 0.08;

/// A body of a solved study.
#[derive(Clone)]
pub(crate) struct Part {
    /// The analysed body; `None`: the only solid.
    pub(crate) body: Option<ItemId>,
    pub(crate) name: String,
    /// Its nodes and skin triangles: the first one and the one after the
    /// last.
    pub(crate) nodes: [usize; 2],
    pub(crate) skin: [usize; 2],
    /// While the document is at hand.
    pub(crate) solid: Option<Shape>,
    /// The strength of its material, MPa; 0 without one, or when it follows the
    /// temperature of the place.
    pub(crate) yields: f64,
    /// Its mesh, while this session has it.
    pub(crate) inside: Option<Inside>,
}

/// A solved study as its pictures and tables read it.
#[derive(Clone, Default)]
pub(crate) struct Solved {
    pub(crate) fields: Arc<Fields>,
    /// Its bodies; a single solid is one.
    pub(crate) parts: Vec<Part>,
    /// The axis systems and sketches of the part.
    pub(crate) reference: Arc<ReferenceGeometry>,
    /// Its bodies fly or bend far: how far they went and how they deform are one
    /// displacement, so it is shown as large as it is.
    pub(crate) flies: bool,
    /// The highest stresses kept with the solution.
    pub(crate) high: Option<StressPeaks>,
    /// Why the stresses of single elements are not known, only their means at
    /// the nodes: a text key.
    pub(crate) means_alone: Option<&'static str>,
}

/// Why the stresses of single elements do not follow from the displacements
/// `fields` of `study` and what is kept beside them.
fn means_alone(
    a: &Analysis,
    study: &Study,
    fields: &Fields,
    by_place: bool,
) -> Option<&'static str> {
    let strained = fields.steps.iter().any(|s| !s.free_strain.is_empty());
    if by_place || (study.kind.is_on_sector() && a.takes_in(study, TEMPERATURE)) {
        return Some("ana_means_by_place");
    }
    if a.takes_in(study, RESIDUAL) {
        return Some("ana_means_residual");
    }
    // Before it was kept, the strain was left out here.
    (a.takes_in(study, TEMPERATURE) && !strained).then_some("ana_means_earlier")
}

/// The bodies the solution of `study` has values of.
fn parts_of(a: &Analysis, study: &Study, sources: &Sources, fields: &Fields) -> Vec<Part> {
    let source = sources.source.as_ref();
    let solution = study.solution.as_ref();
    let bodies = solution.map_or(&[][..], |s| &s.bodies);
    let rise = warmed(a, study);
    let by_place = has_values_by_place(a, study, source);
    let means_alone = means_alone(a, study, fields, by_place).is_some();
    let strength = |m: Option<&Material>| match by_place {
        true => 0.0,
        false => m.map_or(0.0, |m| m.yield_strength),
    };
    let first = source.and_then(|s| {
        let body = bodies.first().and_then(|b| Some(a.body(b.body)?.shown()));
        s.solid(body.or(a.mesh_of(study).body))
    });
    let mut pulls = Vec::new();
    if let Some(solid) = first.filter(|_| study.gives_stress()) {
        pulls_of(a, study, solid, 1.0, &mut pulls);
    }
    let inside = |mesh: Option<Arc<Meshed>>, m: Option<&Material>| {
        let (mesh, material) = mesh.zip(m)?;
        let mut own = Inside::new(mesh, material, rise);
        if study.gives_stress() {
            let add = |sum: VolumePull, (times, load): &(f64, structure::Load)| match VolumePull::of(
                load,
                material.density,
            ) {
                Some(one) => sum.with(one, *times),
                None => sum,
            };
            own = own.standing(pulls.iter().fold(VolumePull::default(), add));
        }
        Some(match means_alone {
            true => own.with_means_alone(),
            false => own,
        })
    };
    if bodies.is_empty() {
        let own = source.and_then(|s| material(a, study, s));
        return vec![Part {
            body: None,
            name: String::new(),
            nodes: [0, fields.skin.nodes.len()],
            skin: [0, fields.skin.triangles.len()],
            solid: source.and_then(|s| s.solid(a.mesh_of(study).body)).cloned(),
            yields: strength(own.as_deref()),
            inside: inside(mesh_of(a, study, sources), own.as_deref()),
        }];
    }
    // The meshes the study has now; a part that cannot be planned has none.
    let plans = source.and_then(|s| plan(a, study, s).ok());
    let plans = plans.unwrap_or_default();
    let finer = refined(a, study, sources).unwrap_or_default();
    let part = |(i, b): (usize, &SolvedBody)| {
        let entry = a.body(b.body)?;
        let own = source.and_then(|s| material_of_body(a, study, s, entry));
        Some(Part {
            body: Some(b.body),
            name: entry.name.clone(),
            nodes: b.nodes,
            skin: b.skin,
            solid: source.and_then(|s| s.solid(Some(entry.shown()))).cloned(),
            yields: strength(own.as_deref()),
            inside: inside(
                (finer.get(i).cloned()).or_else(|| mesh_of_body(&plans, sources, b)),
                own.as_deref(),
            ),
        })
    };
    bodies.iter().enumerate().filter_map(part).collect()
}

/// The meshes the refinement of `study` ended with, if they are at hand.
fn refined<'a>(a: &Analysis, study: &Study, sources: &'a Sources) -> Option<&'a [Arc<Meshed>]> {
    let solution = current_solution(a, study, sources)?;
    let (stamp, meshes) = sources.refined.get(&study.id)?;
    (*stamp == solution.stamp).then_some(meshes.as_slice())
}

/// The mesh the solution of `study` on a single solid was computed on, if
/// it is at hand.
fn mesh_of(a: &Analysis, study: &Study, sources: &Sources) -> Option<Arc<Meshed>> {
    let solution = current_solution(a, study, sources)?;
    if let Some([mesh]) = refined(a, study, sources) {
        return Some(mesh.clone());
    }
    let (stamp, mesh) = sources.mesh.as_ref()?;
    let same = *stamp == mesh_stamp(a, study, sources.source.as_ref()?);
    // A refinement may have gone on from this mesh in another session.
    (same && mesh.nodes() == solution.nodes).then(|| mesh.clone())
}

/// The mesh `plans` ask for body `b`, if it is at hand.
fn mesh_of_body(plans: &[Planned], sources: &Sources, b: &SolvedBody) -> Option<Arc<Meshed>> {
    let own = plans.iter().find(|p| p.body == b.body)?;
    let mesh = sources.body_meshes.get(&own.stamp)?;
    (mesh.nodes() == b.nodes[1] - b.nodes[0]).then(|| mesh.clone())
}

/// How much warmer the part is, K: in a combined case that of its cases. A
/// motion about a warm state carries none of its warmth.
pub(crate) fn warmed(a: &Analysis, study: &Study) -> f64 {
    let heat = |l: &Load| match l {
        Load::Temperature(rise) => *rise,
        _ => 0.0,
    };
    let own: f64 = study.loads.iter().map(|l| heat(&l.what)).sum();
    let inputs = study.inputs.iter().filter(|i| i.what == SOLUTION);
    let from = inputs.filter_map(|i| Some(i.factor * warmed(a, a.study(i.from)?)));
    own + from.sum::<f64>()
}

/// What pulls at the volume of the bodies in `study`, each so many times: in a
/// combined case that of its cases. `solid` is the first body.
fn pulls_of(
    a: &Analysis,
    study: &Study,
    solid: &Shape,
    times: f64,
    out: &mut Vec<(f64, structure::Load)>,
) {
    for l in study.acting_loads() {
        if matches!(l.what, Load::Acceleration(_) | Load::Rotation { .. }) {
            let supports = a.with_groups(&l.supports, &l.groups);
            out.push((times, load_of_mass(&l.what, solid, &supports)));
        }
    }
    for i in study.inputs.iter().filter(|i| i.what == SOLUTION) {
        if let Some(from) = a.study(i.from) {
            pulls_of(a, from, solid, times * i.factor, out);
        }
    }
}

impl Solved {
    /// `None` while there is no solution that is up to date, or its fields
    /// are not at hand.
    pub(crate) fn of(a: &Analysis, study: &Study, sources: &Sources) -> Option<Solved> {
        // Some kinds have numbers and tables alone.
        let fields = current_fields(a, study, sources).filter(|f| !f.steps.is_empty())?;
        Some(Solved {
            parts: parts_of(a, study, sources, &fields),
            reference: (sources.source.as_ref()).map_or_else(Arc::default, |s| s.reference.clone()),
            means_alone: means_alone(
                a,
                study,
                &fields,
                has_values_by_place(a, study, sources.source.as_ref()),
            ),
            fields,
            flies: study.kind.blow().is_some()
                || study.kind.form().is_some_and(|f| bends_far(&f.settings)),
            high: study.peaks().cloned(),
        })
    }

    /// The amplification proposed for the deformed shape of `step`: 1, 2 or
    /// 5 times a power of ten.
    pub(crate) fn proposed_scale(&self, step: usize) -> f64 {
        if self.flies {
            return 1.0;
        }
        proposed_scale(&self.fields, step)
    }

    /// The smallest strength of its materials, MPa; 0 when one has none.
    pub(crate) fn yields(&self) -> f64 {
        let least = self.parts.iter().map(|p| p.yields).reduce(f64::min);
        least.unwrap_or(0.0)
    }

    /// The strength at every node, MPa.
    pub(super) fn strengths(&self) -> Vec<f64> {
        let mut out = vec![0.0; self.fields.skin.nodes.len()];
        for p in &self.parts {
            if let Some(own) = out.get_mut(p.nodes[0]..p.nodes[1]) {
                own.fill(p.yields);
            }
        }
        out
    }

    /// The largest displacement and von Mises stress of `part` in `step`.
    pub(crate) fn largest(&self, part: &Part, step: &Step) -> [f64; 2] {
        let nodes = part.nodes[0]..part.nodes[1];
        let moved = step.displacement.get(nodes.clone()).unwrap_or_default();
        let stress = step.von_mises.get(nodes).unwrap_or_default();
        [
            moved
                .iter()
                .map(|d| d.length())
                .fold(0.0, kangal_field::larger),
            stress.iter().copied().fold(0.0, kangal_field::larger),
        ]
    }

    /// How many times larger the stresses could be before the first body
    /// yields; `v` are the numbers of the study.
    pub(crate) fn safety(&self, v: &StaticValues) -> Option<f64> {
        if v.safety.is_some() {
            return v.safety;
        }
        let (true, Some(step)) = (self.parts.len() > 1, self.fields.steps.first()) else {
            return safety(self.yields(), v.max_von_mises);
        };
        if self.yields() <= 0.0 {
            return None;
        }
        let of = |p: &Part| safety(p.yields, self.largest(p, step)[1]);
        self.parts.iter().filter_map(of).reduce(f64::min)
    }

    /// The solid `on` stands on.
    pub(crate) fn solid_of(&self, on: &Support) -> Option<&Shape> {
        self.part_of(on)?.solid.as_ref()
    }

    /// The body `on` stands on.
    pub(crate) fn part_of(&self, on: &Support) -> Option<&Part> {
        let holds = |p: &&Part| {
            let solid = p.solid.as_ref();
            solid.is_some_and(|s| s.feature == on.shown())
        };
        self.parts.iter().find(holds)
    }

    /// The directions components are along: those of the face `of`, else
    /// those of `system`, else those of the part.
    pub(crate) fn frame(&self, of: Option<&Support>, system: Option<SystemAxes>) -> Frame {
        let own = of.and_then(|on| {
            let solid = self.solid_of(on)?;
            axes_of(solid, SupportAxes::Face, std::slice::from_ref(on))
        });
        let system = || system.map(|s| Frame::of_system(s, &self.reference));
        own.map(Frame::from).or_else(system).unwrap_or(Frame::Part)
    }

    /// The edges of the shown bodies as designed.
    pub(super) fn outline(&self, shown: &[ItemId]) -> Vec<[DVec3; 2]> {
        let parts = self.parts.iter().filter(|p| p.is_among(shown));
        let solids = parts.filter_map(|p| p.solid.as_ref());
        solids.flat_map(|s| s.mesh.edges.clone()).collect()
    }
}

impl Part {
    /// Is it one of `shown`? None named: all are.
    pub(crate) fn is_among(&self, shown: &[ItemId]) -> bool {
        shown.is_empty() || self.body.is_some_and(|b| shown.contains(&b))
    }
}

fn proposed_scale(f: &Fields, step: usize) -> f64 {
    let (lo, hi) = f.skin.bounds();
    let largest = f.steps.get(step).map_or(0.0, Step::largest);
    let raw = SHOWN_PART * lo.distance(hi) / largest;
    if !(raw.is_finite() && raw > 0.0) {
        return 1.0;
    }
    let decade = 10f64.powf(raw.log10().floor());
    let step = [5.0, 2.0, 1.0]
        .into_iter()
        .find(|s| s * decade <= raw)
        .unwrap_or(1.0);
    step * decade
}
