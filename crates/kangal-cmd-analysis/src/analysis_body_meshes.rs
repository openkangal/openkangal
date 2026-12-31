// SPDX-License-Identifier: AGPL-3.0-or-later
//! The meshes of the bodies of an analysis (docs/design/analysis-bodies.md,
//! "Meshes"): one for each body and its settings, shared by the studies and
//! kept for the next run, so that a changed load meshes nothing.

use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_bodies::{is_structure, joining, mesh_of_body, taking, Joining, Taking};
use crate::analysis_case::mesh_spec_of;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::doc::FeatureId;
use crate::weld_sizes::refine_beside;
use kangal_analysis::{
    match_sizes, rigid_copy, same_faces, AnalysisError, Joined, Meeting, MeshSpec, Meshed, Method,
    Watch,
};
use kangal_kernel::brep::Solid;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The meshes by their stamps, as they are kept.
pub(crate) type Kept = BTreeMap<String, Arc<Meshed>>;

/// The mesh a body is to have.
#[derive(Clone, Debug)]
pub struct Planned<'a> {
    pub body: ItemId,
    pub shown: FeatureId,
    pub name: &'a str,
    pub solid: &'a Solid,
    pub(crate) shape: &'a Shape,
    pub spec: MeshSpec,
    /// The same as long as solid, place and settings are.
    pub stamp: String,
    /// The body it is meshed at once with.
    pair: Option<Pair>,
    /// What the notes of its mesh are to say besides.
    remark: Option<String>,
}

/// Two bodies whose shared faces get the same elements.
#[derive(Clone, Debug)]
struct Pair {
    /// Their numbers in the plan.
    bodies: [usize; 2],
    faces: Vec<[usize; 2]>,
}

impl Planned<'_> {
    /// About how many elements it will have; none: that cannot be told.
    pub(crate) fn elements(&self) -> Option<usize> {
        crate::worked_out::elements(self.shape, &self.spec)
    }
}

/// The meshes `study` is computed on, in the order of its bodies. Faces of
/// a connection that asks for it get the same size on both sides.
pub fn plan<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
) -> Result<Vec<Planned<'a>>, AnalysisError> {
    let on = taking(a, source);
    let mut specs: Vec<(&Solid, MeshSpec)> = (on.iter())
        .map(|t| {
            let mesh = mesh_of_body(a, study, t.entry);
            (
                &t.solid.solid,
                mesh_spec_of(a, study, &mesh, t.solid, source),
            )
        })
        .collect();
    let joined = joining(a, &on);
    let met: Vec<Meeting> = joined.iter().flat_map(meetings).collect();
    match_sizes(&mut specs, &met)?;
    // After it: what is fine beside a seam is not for the whole of its faces.
    refine_beside(&on, &joined, &mut specs);
    let made = on.iter().zip(specs);
    let mut plan: Vec<Planned> = made
        .map(|(t, (_, spec))| planned(t, spec, source))
        .collect();
    for j in joined.iter().filter(|j| j.connection.has_same_mesh()) {
        for m in meetings(j) {
            pair_up(&mut plan, m);
        }
    }
    Ok(plan)
}

/// Has the two bodies of `m` meshed at once, unless one of them is with another already.
fn pair_up(plan: &mut [Planned], m: Meeting) {
    let [a, b] = m.bodies;
    if a == b {
        return;
    }
    let apart = |x: &Planned, y: &Planned| {
        (x.pair.is_some() || y.pair.is_some()).then(|| {
            format!(
                "not meshed like {}: a body is meshed like one other only",
                y.name
            )
        })
    };
    if let Some(remark) = apart(&plan[a], &plan[b]) {
        let other = apart(&plan[b], &plan[a]);
        for (i, remark) in [(a, Some(remark)), (b, other)] {
            let stamp = format!("{} {remark:?}", plan[i].stamp);
            plan[i].stamp = crate::drawing::fingerprint(&stamp);
            plan[i].remark = remark;
        }
        return;
    }
    let size = plan[a].spec.size.min(plan[b].spec.size);
    let faces = [&m.faces[0][..], &m.faces[1][..]];
    let faces = same_faces([plan[a].solid, plan[b].solid], faces, size);
    let both = format!("{} {} {faces:?}", plan[a].stamp, plan[b].stamp);
    for (side, i) in [a, b].into_iter().enumerate() {
        plan[i].stamp = crate::drawing::fingerprint(&format!("{side} {both}"));
        plan[i].pair = Some(Pair {
            bodies: [a, b],
            faces: faces.clone(),
        });
    }
}

fn planned<'a>(t: &Taking<'a>, spec: MeshSpec, source: &Source) -> Planned<'a> {
    let shown = t.solid.feature;
    let print = source.placed_as(shown).map(|p| &p.fingerprint);
    // Settings that join nothing are written as before there were any.
    let none = format!(", joined: {:?}", Joined::default());
    let settings = format!("{spec:?}").replace(&none, "");
    // The same for bodies filled with tetrahedra.
    let usual = format!(", method: {:?}", Method::default());
    let settings = settings.replace(&usual, "");
    // The same for sizes in other bodies.
    let settings = settings.replace(", bodies: []", "");
    let settings = settings.replace(", in_any_case: None", "");
    let settings = settings.replace(", rings: []", "");
    Planned {
        body: t.entry.id,
        shown,
        name: &t.entry.name,
        solid: &t.solid.solid,
        shape: t.solid,
        stamp: crate::drawing::fingerprint(&format!("{shown:?} {print:?} {settings}")),
        spec,
        pair: None,
        remark: None,
    }
}

/// Where the sides of `j` are to have the same size: each body of the one
/// with each of the other.
fn meetings(j: &Joining) -> Vec<Meeting> {
    if !j.connection.has_same_size() {
        return Vec::new();
    }
    let by_body = |side: &[(usize, usize)]| {
        let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (body, face) in side {
            out.entry(*body).or_default().push(*face);
        }
        out
    };
    let [first, second] = [&j.sides[0], &j.sides[1]].map(|s| by_body(s));
    let pair = |(a, on_a): (&usize, &Vec<usize>), (b, on_b): (&usize, &Vec<usize>)| Meeting {
        bodies: [*a, *b],
        faces: [on_a.clone(), on_b.clone()],
    };
    let mut out = Vec::new();
    for one in &first {
        out.extend(second.iter().map(|other| pair(one, other)));
    }
    out
}

/// The bodies of `study` whose mesh settings are `mesh`.
pub(crate) fn solids_with<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
    mesh: ItemId,
) -> Vec<&'a Shape> {
    let shared = a.mesh_of(study).id;
    let on = taking(a, source).into_iter();
    on.filter(|t| t.entry.mesh.unwrap_or(shared) == mesh)
        .map(|t| t.solid)
        .collect()
}

/// About how many elements the bodies whose mesh settings are `mesh` get.
pub(crate) fn estimated(
    a: &Analysis,
    study: &Study,
    source: &Source,
    mesh: ItemId,
) -> Option<usize> {
    let on = solids_with(a, study, source, mesh);
    let plan = plan(a, study, source).ok()?.into_iter();
    plan.filter(|p| on.iter().any(|s| s.feature == p.shown))
        .map(|p| p.elements())
        .sum()
}

type Outcome = Result<Arc<Meshed>, AnalysisError>;

/// The meshes of a run: what the studies need, and what is made. One that
/// failed is not tried again in the same run.
#[derive(Default)]
pub(crate) struct BodyMeshes<'a> {
    /// By the mesh settings of the studies; those with the same ones share
    /// their meshes.
    plans: BTreeMap<ItemId, Result<Vec<Planned<'a>>, AnalysisError>>,
    made: BTreeMap<String, Outcome>,
    /// By study: the meshes its refinement is at, which stand for those of its
    /// plan.
    instead: BTreeMap<ItemId, Vec<Arc<Meshed>>>,
}

impl<'a> BodyMeshes<'a> {
    /// For all studies of `a`, starting from the meshes `kept` by the last
    /// run. Without several bodies there is nothing to do.
    pub(crate) fn new(a: &'a Analysis, source: &'a Source, kept: &Kept) -> BodyMeshes<'a> {
        let mut plans = BTreeMap::new();
        let studies = a.studies.iter().filter(|s| s.needs_mesh());
        for study in studies.filter(|_| is_structure(a)) {
            let of = || plan(a, study, source);
            plans.entry(a.mesh_of(study).id).or_insert_with(of);
        }
        let made = kept.iter().map(|(k, m)| (k.clone(), Ok(m.clone())));
        BodyMeshes {
            plans,
            made: made.collect(),
            instead: BTreeMap::new(),
        }
    }

    /// The meshes `study` needs.
    pub(crate) fn plan(
        &self,
        a: &Analysis,
        study: &Study,
    ) -> Result<&[Planned<'a>], AnalysisError> {
        match self.plans.get(&a.mesh_of(study).id) {
            Some(Ok(plan)) => Ok(plan),
            Some(Err(why)) => Err(why.clone()),
            None => Ok(&[]),
        }
    }

    /// How many meshes `studies` still need.
    pub(crate) fn lacking<'s>(
        &self,
        a: &Analysis,
        studies: impl Iterator<Item = &'s Study>,
    ) -> usize {
        let needed = studies.filter(|s| s.needs_mesh());
        let plans = needed.filter_map(|s| self.plan(a, s).ok());
        let stamps = plans.flatten().map(|p| &p.stamp);
        let mut new: Vec<_> = stamps.filter(|s| !self.made.contains_key(*s)).collect();
        new.sort_unstable();
        new.dedup();
        new.len()
    }

    /// The meshes of `study`, or of its body `only`; those that are not
    /// there yet are made.
    pub(crate) fn make(
        &mut self,
        a: &Analysis,
        study: &Study,
        only: Option<ItemId>,
        watch: &mut Watch,
    ) -> Result<Vec<Arc<Meshed>>, AnalysisError> {
        let plan = self.plan(a, study)?.to_vec();
        if let Some(own) = self.instead.get(&study.id) {
            let pairs = plan.iter().zip(own);
            let wanted = pairs.filter(|(p, _)| only.is_none_or(|id| p.body == id));
            return Ok(wanted.map(|(_, m)| m.clone()).collect());
        }
        let wanted = plan.iter().filter(|p| only.is_none_or(|id| p.body == id));
        let of = |p: &Planned| {
            if let Some(made) = self.made.get(&p.stamp) {
                return made.clone();
            }
            match &p.pair {
                Some(pair) => self.make_pair(&plan, pair, watch),
                None => self.make_one(&plan, p, p.remark.clone(), watch),
            }
            self.made[&p.stamp].clone()
        };
        wanted.map(of).collect()
    }

    /// Meshes `p` by itself, or takes the mesh of an equal body.
    fn make_one(
        &mut self,
        plan: &[Planned],
        p: &Planned,
        remark: Option<String>,
        watch: &mut Watch,
    ) {
        let made = match self.copied(plan, p) {
            Some(mesh) => Ok(mesh),
            None => kangal_analysis::mesh(p.solid, &p.spec, watch),
        };
        let told = |mesh: Meshed| match remark {
            Some(remark) => mesh.with_note(remark),
            None => mesh,
        };
        self.made
            .insert(p.stamp.clone(), made.map(|mesh| Arc::new(told(mesh))));
    }

    /// Meshes both bodies of `pair`; each by itself, with a note, when they cannot be
    /// meshed at once.
    fn make_pair(&mut self, plan: &[Planned], pair: &Pair, watch: &mut Watch) {
        let both = pair.bodies.map(|i| &plan[i]);
        let solids = both.map(|p| p.solid);
        let specs = both.map(|p| &p.spec);
        let why = match kangal_analysis::mesh_pair(solids, specs, &pair.faces, watch) {
            Ok(made) => {
                for (p, mesh) in both.into_iter().zip(made) {
                    let mesh = match &p.remark {
                        Some(remark) => mesh.with_note(remark.clone()),
                        None => mesh,
                    };
                    self.made.insert(p.stamp.clone(), Ok(Arc::new(mesh)));
                }
                return;
            }
            Err(AnalysisError::Stopped) => {
                for p in both {
                    self.made
                        .insert(p.stamp.clone(), Err(AnalysisError::Stopped));
                }
                return;
            }
            Err(why) => why,
        };
        for (p, other) in both.into_iter().zip([both[1], both[0]]) {
            let remark = format!("not meshed like {}: {why}", other.name);
            self.make_one(plan, p, Some(remark), watch);
        }
    }

    /// The mesh of an equal body of `plan` with the same settings, brought to `p`.
    fn copied(&self, plan: &[Planned], p: &Planned) -> Option<Meshed> {
        if !p.spec.is_of_the_body_alone() {
            return None;
        }
        let equal = plan.iter().filter(|q| q.body != p.body && q.spec == p.spec);
        equal.into_iter().find_map(|q| {
            let made = self.made.get(&q.stamp)?.as_ref().ok()?;
            made.moved(&rigid_copy(q.solid, p.solid)?, q.name)
        })
    }

    /// From now on `study` has these meshes, one for each body of its plan;
    /// none: those of its plan.
    pub(crate) fn put_instead(&mut self, study: ItemId, meshes: Vec<Arc<Meshed>>) {
        match meshes.is_empty() {
            true => self.instead.remove(&study),
            false => self.instead.insert(study, meshes),
        };
    }

    /// The first body of `study` that could not be meshed.
    pub(crate) fn failed(&self, a: &Analysis, study: &Study) -> Option<&Planned<'a>> {
        let failed = |p: &&Planned| matches!(self.made.get(&p.stamp), Some(Err(_)));
        self.plan(a, study).ok()?.iter().find(failed)
    }

    /// The meshes of `study` that are there, with their stamps.
    pub(crate) fn ready(&self, a: &Analysis, study: &Study) -> Vec<(String, Arc<Meshed>)> {
        let plan = self.plan(a, study).unwrap_or_default().iter();
        plan.filter_map(|p| {
            let made = self.made.get(&p.stamp)?.as_ref().ok()?;
            Some((p.stamp.clone(), made.clone()))
        })
        .collect()
    }

    /// Takes over a mesh that was made elsewhere.
    pub(crate) fn put(&mut self, stamp: String, mesh: Arc<Meshed>) {
        self.made.insert(stamp, Ok(mesh));
    }

    /// The meshes to keep: those the studies have now.
    pub(crate) fn kept(self) -> Kept {
        let plans = self.plans.values().filter_map(|p| p.as_ref().ok());
        let now: Vec<&String> = plans.flatten().map(|p| &p.stamp).collect();
        let made = self.made.into_iter().filter(|(k, _)| now.contains(&k));
        made.filter_map(|(k, m)| Some((k, m.ok()?))).collect()
    }
}
