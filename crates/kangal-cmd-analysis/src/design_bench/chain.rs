// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies of an analysis one after the other, each with other settings and
//! with the results of those before it (docs/design/design-loop.md,
//! "Chains"). Every one is a copy of its study in the copy of the analysis,
//! so that one study can stand several times in a chain; what is computed
//! stays as long as the design is the same.

use super::placed::place;
use super::{in_words, lacking, Design, DesignBench, Unsolved};
use crate::analysis::{
    with_leaf, CourseForm, Feed, FeedChoice, Input, ItemId, LeafValue, Moment, OwnMaterial, Shared,
    Study,
};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_body_meshes::plan;
use crate::analysis_brought::{Brought, Travels};
use crate::analysis_fields::{Fields, Quantity};
use crate::analysis_run::compute;
use crate::analysis_source::Source;
use crate::analysis_state::{mesh_stamp, stamp};
use crate::chain_results::{ChainResults, ComputedStudy};
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::progress;
use crate::workspace::design_trial::DesignChange;
use kangal_analysis::Meshed;
use kangal_kernel::transform::Transform;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A study to compute, with what differs from the open one.
#[derive(Clone, Debug, Default)]
pub struct Linked {
    /// Its result is kept under this number.
    pub key: u64,
    /// The task it belongs to, and which of its states it is, from 0.
    pub task: u64,
    pub state: u32,
    pub study: ItemId,
    /// Of its kind, by the place of each value (`analysis::leaves`).
    pub settings: Vec<(String, LeafValue)>,
    /// Of its restraints and loads.
    pub conditions: Vec<(ItemId, String, LeafValue)>,
    /// The tables of loads over time, as the document has them.
    pub tables: Vec<(ItemId, Vec<[f64; 2]>)>,
    pub material: Option<Material>,
    pub curve: Option<Vec<[f64; 2]>>,
    /// Sizes over time a described kind asks for (`forms/courses.rs`).
    pub courses: Vec<(&'static CourseForm, Vec<[f64; 2]>)>,
    /// What it takes (`Feed::what`) and the numbers of the studies of this
    /// analysis it takes it from.
    pub inputs: Vec<(String, Vec<u64>)>,
    /// Of results over time in `inputs`, the moment, s.
    pub moment: Option<f64>,
    /// Where a body stands several times in another analysis, which one it
    /// is, from 1.
    pub place: Option<usize>,
    /// Results of other analyses.
    pub brought: Vec<Brought>,
}

struct Solved {
    study: ItemId,
    /// The study of the open analysis it is a copy of.
    of: ItemId,
    task: u64,
    state: u32,
    /// The volume meshes its fields stand on, when they do.
    meshes: Vec<Arc<Meshed>>,
}

/// The studies of one analysis in a chain.
pub struct ChainBench {
    bench: DesignBench,
    /// The design they were computed for.
    design: Option<Vec<DesignChange>>,
    solved: BTreeMap<u64, Solved>,
}

impl ChainBench {
    pub fn new(bench: DesignBench) -> ChainBench {
        ChainBench {
            bench,
            design: None,
            solved: BTreeMap::new(),
        }
    }

    /// Is the result of `key` at hand?
    pub fn keeps(&self, key: u64) -> bool {
        self.solved.contains_key(&key)
    }

    /// Makes the design with `changes`; what was computed for another one
    /// goes.
    fn begin(&mut self, changes: &[DesignChange], lang: Lang) -> Result<(), Unsolved> {
        if self.design.as_deref() == Some(changes) {
            return Ok(());
        }
        self.design = None;
        self.solved.clear();
        self.bench.put_in(changes, lang)?;
        self.design = Some(changes.to_vec());
        Ok(())
    }

    /// Computes `linked` for the design with `changes`. After a stop
    /// ([`progress::cancelled`]) the answer means nothing.
    pub fn solve(
        &mut self,
        changes: &[DesignChange],
        linked: &Linked,
        lang: Lang,
    ) -> Result<(Design<'_>, ItemId), Unsolved> {
        let id = progress::apart(|| {
            self.begin(changes, lang)?;
            self.compute(linked, lang).map_err(Unsolved::Study)
        })?;
        let cx = &self.bench.own.cx;
        let design = Design {
            analysis: cx.doc.analysis().unwrap_or(&self.bench.tried),
            sources: &cx.analysis,
            stamp: String::new(),
        };
        Ok((design, id))
    }

    fn compute(&mut self, linked: &Linked, lang: Lang) -> Result<ItemId, String> {
        let study = self.adjusted(linked, lang)?;
        let cx = &mut self.bench.own.cx;
        let a = cx.doc.analysis_mut().ok_or(GONE)?;
        let id = a.new_id();
        let name = study.name.clone();
        let mut study = Study { id, ..study };
        if let Some(m) = &linked.material {
            let own = a.new_id();
            a.materials.push(OwnMaterial {
                id: own,
                material: m.clone(),
            });
            study.material = Some(own);
            study.open.retain(|w| *w != Shared::Material);
        }
        a.studies.push(study);
        if a.links_hold().is_err() {
            a.studies.pop();
            return Err(format!("{name} cannot take what is led into it"));
        }
        if !linked.brought.is_empty() {
            cx.analysis.brought.insert(id, linked.brought.clone());
        }
        let wanted = self.lacking(id);
        let cx = &mut self.bench.own.cx;
        let tried = cx.doc.analysis().ok_or(GONE)?;
        // One made of solutions says itself what it lacks: they may be brought.
        let of_bodies = |id: &ItemId| tried.study(*id).is_some_and(|s| s.needs_bodies());
        let checked: Vec<ItemId> = wanted.iter().copied().filter(of_bodies).collect();
        if let Some((study, lacks)) = lacking(tried, &checked, &cx.analysis) {
            return Err(in_words(study, &lacks, lang));
        }
        self.bench.bring_meshes(&wanted);
        let cx = &mut self.bench.own.cx;
        let ran = compute(cx, &wanted);
        if let Some((_, why)) = wanted.iter().find_map(|id| cx.analysis.failed.get(id)) {
            return Err(why.clone());
        }
        ran.map_err(|why| tr(lang, why).to_owned())?;
        let meshes = self.meshes_of(id);
        let own = Solved {
            study: id,
            of: linked.study,
            task: linked.task,
            state: linked.state,
            meshes,
        };
        self.solved.insert(linked.key, own);
        Ok(id)
    }

    /// The study with everything `linked` gives it, still under its own id.
    fn adjusted(&self, linked: &Linked, lang: Lang) -> Result<Study, String> {
        let base = self.bench.tried.study(linked.study).ok_or(GONE)?;
        let mut out = base.clone();
        out.solution = None;
        for (path, v) in &linked.settings {
            out.kind = with_leaf(&out.kind, path, v)?;
        }
        for (item, path, v) in &linked.conditions {
            set_condition(&mut out, *item, path, v)?;
        }
        for (item, rows) in &linked.tables {
            let own = out.loads.iter_mut().find(|l| l.id == *item);
            let l = own.ok_or_else(|| not_its_own(&base.name))?;
            if !l.what.takes_table(rows) {
                return Err(format!("{} cannot follow the table led into it", l.name));
            }
            l.over_time.clone_from(rows);
        }
        if let Some(curve) = &linked.curve {
            out.curve.clone_from(curve);
        }
        for (of, course) in &linked.courses {
            if !out.follow(of, course) {
                return Err(format!(
                    "{} cannot follow the course led into it",
                    base.name
                ));
            }
        }
        for (what, keys) in &linked.inputs {
            self.link(&mut out, (what, keys), linked.moment, lang)?;
            out.heed(what);
        }
        if let Err(name) = out.values_hold() {
            return Err(format!("a value led into {name} is outside its limits"));
        }
        Ok(out)
    }

    /// Lets `out` take `what` from the results of `keys`. What else is said
    /// of an input, such as its factor, stays from the study.
    fn link(
        &self,
        out: &mut Study,
        (what, keys): (&str, &[u64]),
        moment: Option<f64>,
        lang: Lang,
    ) -> Result<(), String> {
        let feeds = out.kind.about().feeds;
        let feed = feeds.iter().find(|f| f.what == what).ok_or(GONE)?;
        let mut led = Vec::new();
        for key in keys {
            led.push(self.fitting(out, feed, *key, lang)?);
        }
        let now = |own: Input, from: ItemId| {
            let moment = match (moment, feed.choice) {
                (Some(t), FeedChoice::Moment) => Moment::At(t),
                _ => own.moment,
            };
            Input {
                from,
                moment,
                ..own
            }
        };
        if feed.is_placed() {
            let led: Vec<_> = led.iter().map(|s| (s.of, s.study)).collect();
            return place(out, feed, &led, now);
        }
        let before = out.inputs.iter().filter(|i| i.what == what);
        let before: Vec<Input> = before.cloned().collect();
        out.inputs.retain(|i| i.what != what);
        for (i, solved) in led.into_iter().enumerate() {
            let own = before.get(i).or(before.last()).cloned();
            let own = own.unwrap_or_else(|| feed.input(solved.study));
            out.inputs.push(now(own, solved.study));
        }
        Ok(())
    }

    /// The result of `key`, when `into` can take it as `feed`.
    fn fitting(&self, into: &Study, feed: &Feed, key: u64, lang: Lang) -> Result<&Solved, String> {
        let solved = self.solved.get(&key).ok_or(LOST)?;
        let a = self.bench.own.cx.doc.analysis().ok_or(GONE)?;
        let from = a.study(solved.study).ok_or(LOST)?;
        if feed.fits(from, into.mesh) {
            return Ok(solved);
        }
        let name = tr(lang, feed.name);
        Err(match (feed.from)(from) {
            true => format!(
                "{} and {} need the same mesh for {name}",
                from.name, into.name
            ),
            false => format!("{} gives no {name} that {} can take", from.name, into.name),
        })
    }

    /// `id` and what goes into it and has no solution of this design yet.
    fn lacking(&self, id: ItemId) -> Vec<ItemId> {
        let cx = &self.bench.own.cx;
        let (Some(a), Some(source)) = (cx.doc.analysis(), &cx.analysis.source) else {
            return vec![id];
        };
        let is_new = |id: &ItemId| {
            a.study(*id).is_some_and(|s| {
                let now = stamp(a, s, source);
                let solved = s.solution.as_ref().is_some_and(|own| own.stamp == now);
                !solved || cx.analysis.fields(s.id, &now).is_none()
            })
        };
        let mut out = a.with_inputs(&[id]);
        out.retain(is_new);
        out
    }

    /// The meshes the fields of study `id` stand on, each body with its own.
    fn meshes_of(&self, id: ItemId) -> Vec<Arc<Meshed>> {
        let cx = &self.bench.own.cx;
        let own = || {
            let (a, source) = (cx.doc.analysis()?, cx.analysis.source.as_ref()?);
            let study = a.study(id)?;
            if let Some((_, refined)) = cx.analysis.refined.get(&id) {
                return Some(refined.clone());
            }
            if !study.needs_mesh() {
                return None;
            }
            if is_structure(a) {
                let of = |stamp: &String| cx.analysis.body_meshes.get(stamp).cloned();
                let plan = plan(a, study, source).ok()?;
                return plan.iter().map(|p| of(&p.stamp)).collect();
            }
            let (of, mesh) = cx.analysis.mesh.as_ref()?;
            (*of == mesh_stamp(a, study, source)).then(|| vec![mesh.clone()])
        };
        own().unwrap_or_default()
    }

    /// The result of `key` for a study of another analysis: `moment` is a
    /// time (s), else the end, and `place` leads from its bodies to those of
    /// this one ([`moved`]).
    pub fn brings(
        &self,
        key: u64,
        what: Travels,
        moment: Option<f64>,
        place: Transform,
    ) -> Result<Brought, String> {
        let solved = self.solved.get(&key).ok_or(LOST)?;
        let cx = &self.bench.own.cx;
        let a = cx.doc.analysis().ok_or(GONE)?;
        let of = a.study(solved.study).map_or("", |s| &s.name).to_owned();
        let (_, fields) = cx.analysis.results.get(&solved.study).ok_or(LOST)?;
        let values = values_of(fields, what, moment);
        Ok(Brought {
            what,
            values: values.ok_or_else(|| format!("{of} has no {}", carried(what)))?,
            of: format!("{}\\{of}", cx.doc.state.name),
            fields: fields.clone(),
            meshes: solved.meshes.clone(),
            place,
        })
    }

    /// The bodies computed in study `study` as the design has them: those of
    /// the open one before anything was computed.
    pub fn stands(
        &mut self,
        changes: &[DesignChange],
        study: ItemId,
        lang: Lang,
    ) -> Result<Vec<Standing>, Unsolved> {
        progress::apart(|| self.begin(changes, lang))?;
        let cx = &self.bench.own.cx;
        let gone = || Unsolved::Study(GONE.to_owned());
        let (Some(a), Some(source)) = (cx.doc.analysis(), &cx.analysis.source) else {
            return Err(gone());
        };
        let study = a.study(study).ok_or_else(gone)?;
        Ok(standing(a, study, source))
    }

    /// Everything computed for the last design; none when nothing was.
    pub fn results(&self) -> Option<ChainResults> {
        let cx = &self.bench.own.cx;
        let a = cx.doc.analysis().filter(|_| !self.solved.is_empty())?;
        let brought = |s: &Study| {
            let from = a.with_inputs(&[s.id]);
            from.iter().any(|id| cx.analysis.brought.contains_key(id))
        };
        let of = |s: &Study| ComputedStudy {
            study: s.clone(),
            material: (s.material)
                .and_then(|id| a.materials.iter().find(|m| m.id == id))
                .map(|m| m.material.clone()),
            fields: cx.analysis.results.get(&s.id).map(|r| r.1.clone()),
            brought: brought(s),
        };
        let solved = a.studies.iter().filter(|s| s.solution.is_some());
        let mut tasks: Vec<_> = (self.solved.values())
            .map(|s| (s.task, s.state, s.study))
            .collect();
        tasks.sort_unstable();
        Some(ChainResults {
            document: cx.doc.meta.id.clone(),
            tasks,
            studies: solved.map(of).collect(),
        })
    }

    /// The bodies of the analysis `key` was computed in.
    pub fn stood(&self, key: u64) -> Vec<Standing> {
        let cx = &self.bench.own.cx;
        let own = || {
            let (a, source) = (cx.doc.analysis()?, cx.analysis.source.as_ref()?);
            let study = a.study(self.solved.get(&key)?.study)?;
            Some(standing(a, study, source))
        };
        own().unwrap_or_default()
    }
}

const GONE: &str = "the study is no longer in its analysis";
const LOST: &str = "the result led into it is not at hand: run the graph again";

/// What travels, in words.
fn carried(what: Travels) -> &'static str {
    match what {
        Travels::Temperature => "temperatures",
        Travels::Pressure => "pressure on its walls",
    }
}

fn not_its_own(study: &str) -> String {
    format!("a condition led into {study} is not one of its own")
}

fn set_condition(s: &mut Study, item: ItemId, path: &str, v: &LeafValue) -> Result<(), String> {
    if let Some(r) = s.restraints.iter_mut().find(|r| r.id == item) {
        r.what = with_leaf(&r.what, path, v).map_err(|why| format!("{}: {why}", r.name))?;
        return Ok(());
    }
    let own = s.loads.iter_mut().find(|l| l.id == item);
    let l = own.ok_or_else(|| not_its_own(&s.name))?;
    l.what = with_leaf(&l.what, path, v).map_err(|why| format!("{}: {why}", l.name))?;
    Ok(())
}

/// Pa in a MPa.
const PA: f64 = 1e-6;

/// The values of `what` at the nodes, at `moment` (s) or at the end; between
/// two kept moments in proportion to the time.
fn values_of(fields: &Fields, what: Travels, moment: Option<f64>) -> Option<Vec<f64>> {
    let (of, factor) = match what {
        Travels::Temperature => (Quantity::Temperature, 1.0),
        Travels::Pressure => (Quantity::FlowPressure, PA),
    };
    let steps = fields.moments();
    let last = steps.len().checked_sub(1)?;
    let after = match moment {
        Some(t) => steps.partition_point(|s| s.at < t).min(last),
        None => last,
    };
    let mut values = steps[after].values(of)?;
    if let (Some(t), Some(before)) = (moment, after.checked_sub(1).map(|i| &steps[i])) {
        let way = steps[after].at - before.at;
        let part = ((t - before.at) / way).clamp(0.0, 1.0);
        let earlier = before.values(of)?;
        if way > 0.0 {
            let both = values.iter_mut().zip(earlier);
            both.for_each(|(v, b)| *v = b + part * (*v - b));
        }
    }
    values.iter_mut().for_each(|v| *v *= factor);
    let fits = values.len() == fields.skin.nodes.len() && values.iter().all(|v| v.is_finite());
    fits.then_some(values)
}

/// A body of a study: which one it is of all parts, and where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    part: String,
    body: crate::doc::FeatureId,
    at: Transform,
}

fn standing(a: &crate::analysis::Analysis, study: &Study, source: &Source) -> Vec<Standing> {
    let shown: Vec<_> = match is_structure(a) {
        true => taking(a, source).iter().map(|t| t.solid.feature).collect(),
        false => {
            let own = source.solid(a.mesh_of(study).body);
            own.map(|s| s.feature).into_iter().collect()
        }
    };
    let placed = shown.into_iter().filter_map(|id| source.placed_as(id));
    let of = |p: &crate::analysis_placed::PlacedBody| Standing {
        part: p.part.clone(),
        body: p.body,
        at: p.at,
    };
    placed.map(of).collect()
}

/// How far two places may differ and be the same, mm and parts of a turn.
const SAME: f64 = 1e-6;

fn is_same(a: &Transform, b: &Transform) -> bool {
    let turned = (a.rot - b.rot).to_cols_array();
    (a.translation - b.translation).length() < SAME && turned.iter().all(|v| v.abs() < SAME)
}

/// How to come from where the bodies `to` stand to where the same ones stand
/// among `from`; where they stand several times, at number `which` from 1. In
/// a hollow of a part a flow has the part itself.
pub fn moved(
    to: &[Standing],
    from: &[Standing],
    which: Option<usize>,
) -> Result<Transform, String> {
    let mut ways: Vec<Transform> = Vec::new();
    for own in to {
        for other in from
            .iter()
            .filter(|f| (&f.part, f.body) == (&own.part, own.body))
        {
            let way = own.at.inverse().then(&other.at);
            if ways.iter().all(|w| !is_same(w, &way)) {
                ways.push(way);
            }
        }
    }
    if let Some(n) = which {
        let own = n.checked_sub(1).and_then(|i| ways.get(i)).copied();
        return own.ok_or_else(|| format!("there is no place {n}: the body has {}", ways.len()));
    }
    let as_it_is = Transform::identity();
    if ways.iter().any(|w| is_same(w, &as_it_is)) {
        return Ok(as_it_is);
    }
    match ways.as_slice() {
        [one] => Ok(*one),
        [] => Err("no body is in both analyses".into()),
        more => Err(format!(
            "the body stands at {0} places in the other analysis: give 'place' a number from 1 to \
             {0}, or all of them for a state each",
            more.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_fields::{Skin, Step};
    use glam::DVec3;

    fn at(part: &str, x: f64) -> Standing {
        Standing {
            part: part.into(),
            body: crate::doc::FeatureId(1),
            at: Transform::translation(DVec3::new(x, 0.0, 0.0)),
        }
    }

    #[test]
    fn a_part_is_found_where_the_product_has_it() {
        let way = moved(&[at("a", 0.0)], &[at("b", 9.0), at("a", 40.0)], None).unwrap();
        assert_eq!(way.point(DVec3::ZERO), DVec3::new(40.0, 0.0, 0.0));
        assert!(moved(&[at("a", 0.0)], &[at("b", 0.0)], None).is_err());
        let twice = [at("a", 40.0), at("a", 80.0)];
        assert!(moved(&[at("a", 0.0)], &twice, None)
            .unwrap_err()
            .contains('2'));
        let second = moved(&[at("a", 0.0)], &twice, Some(2)).unwrap();
        assert_eq!(second.point(DVec3::ZERO).x, 80.0);
        assert!(moved(&[at("a", 0.0)], &twice, Some(3)).is_err());
        // The same product: each stands where it is.
        assert_eq!(moved(&twice, &twice, None), Ok(Transform::identity()));
    }

    #[test]
    fn a_moment_between_two_steps_is_read_between_them() {
        let step = |at: f64, k: f64| Step {
            at,
            temperature: vec![k],
            ..Step::default()
        };
        let skin = Skin {
            nodes: vec![DVec3::ZERO],
            ..Skin::default()
        };
        let fields = Fields {
            skin: Arc::new(skin),
            steps: vec![step(0.0, 300.0), step(10.0, 400.0)],
        };
        let read = |t| values_of(&fields, Travels::Temperature, t).unwrap()[0];
        assert_eq!(read(None), 400.0);
        assert!((read(Some(2.5)) - 325.0).abs() < 1e-9);
        assert_eq!(read(Some(99.0)), 400.0);
        assert_eq!(values_of(&fields, Travels::Pressure, None), None);
    }
}
