// SPDX-License-Identifier: AGPL-3.0-or-later
//! The world of a design graph (`kangal_loop::World`): the open designs and
//! their analyses, computed in copies.

use crate::analysis::{ItemId, ParameterStudy, Study};
use crate::analysis_source::Source;
use crate::blocks::{offered, MASS, SAFETY, SAFETY_AWAY, USUAL};
use crate::chain::perform::Chains;
use crate::chain_results::ChainResults;
use crate::design_loop::{
    DesignLoop, DimensionRef, Same, StudyRef, NUMBER, OF, RESULT, STUDY, VALUE,
};
use crate::graph_source::Sources;
use crate::i18n::Lang;
use crate::material::Library;
use crate::options::Options;
use crate::params::{ParamKind, ParamRef};
use crate::progress;
use crate::workspace::design_trial::DesignChange;
use kangal_artisan::hash::Fnv;
use kangal_artisan::{CancelToken, Handle, Node, Value};
use kangal_cmd_analysis::design_bench::{Design, DesignBench, Unsolved};
use kangal_loop::{Answers, Ask, Outputs, Refusal, Setting, Slopes, Task, World, FOLLOW, SEARCH};
use std::collections::BTreeMap;

pub(crate) struct Documents<'a> {
    sources: &'a Sources,
    options: &'a Options,
    /// By analysis, the studies the blocks ask for.
    studies: BTreeMap<String, Vec<ItemId>>,
    /// By analysis, the values of its design they ask for.
    values: BTreeMap<String, Vec<String>>,
    /// Made with the first design.
    benches: BTreeMap<String, DesignBench>,
    /// What the last design lacked and every other one would.
    never: Option<String>,
    /// Why the last design was not finished, when it was a limit or a stop.
    unfinished: Option<String>,
    /// The design each bench solved last.
    at: BTreeMap<String, Vec<Setting>>,
    /// Does a block ask for a study on a mesh of the bodies, or compute one?
    /// Only that one comes out otherwise on a finer one.
    has_meshes: bool,
    /// Its meshes are finer than those of the analyses.
    is_finer: bool,
    /// Its meshes follow the shape, as long as they keep this part of their quality.
    follow: Option<f64>,
    /// Which states of the documents are designs of the same series.
    pub(crate) same: Same,
    chains: Chains<'a>,
}

/// How many of the units of a graph one kept unit is: a graph has degrees.
pub(crate) fn factor(kind: ParamKind) -> f64 {
    match kind {
        ParamKind::Angle => 1f64.to_degrees(),
        _ => 1.0,
    }
}

/// `changes` of a graph in the units of the documents of `source`.
pub(crate) fn in_their_units(changes: &mut [DesignChange], source: &Source) {
    for c in changes {
        let document = source.designs.iter().find(|d| d.meta.id == c.document);
        let kind = document.and_then(|d| Some(d.param_value(&c.parameter)?.1));
        c.value /= kind.map_or(1.0, factor);
    }
}

/// What part of its quality a mesh that follows has to keep, when Goal Search asks for
/// such meshes.
fn follow(graph: &DesignLoop) -> Option<f64> {
    let mut nodes = graph.graph.graph().nodes.iter();
    let is_on = |n: &Node| n.options.get(FOLLOW) == Some(&Value::Bool(true));
    let asked = nodes.any(|n| n.ty == SEARCH && is_on(n));
    asked.then_some(ParameterStudy::KEPT)
}

/// Does a block of `graph` name a study that is computed on a mesh?
fn has_meshes(graph: &DesignLoop, sources: &Sources) -> bool {
    let nodes = graph.graph.graph().nodes.iter();
    let mut named = nodes.filter_map(|n| n.options.get(STUDY).map(Value::to_string));
    named.any(|of| (sources.study(&of)).is_some_and(|(_, study)| study.needs_mesh()))
}

fn text(ask: &Ask, name: &str) -> String {
    ask.options
        .get(name)
        .map_or_else(String::new, Value::to_string)
}

impl<'a> Documents<'a> {
    pub(crate) fn of(
        graph: &DesignLoop,
        sources: &'a Sources,
        options: &'a Options,
        library: &'a Library,
    ) -> Self {
        let mut studies: BTreeMap<String, Vec<ItemId>> = BTreeMap::new();
        for n in graph.graph.graph().nodes.iter().filter(|n| n.ty == RESULT) {
            let study = n.options.get(STUDY).map(Value::to_string);
            let Some(of) = study.and_then(|s| StudyRef::parse(&s)) else {
                continue;
            };
            let own = studies.entry(of.document).or_default();
            if !own.contains(&of.study) {
                own.push(of.study);
            }
        }
        studies.values_mut().for_each(|s| s.sort());
        let mut values: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for n in graph.graph.graph().nodes.iter().filter(|n| n.ty == VALUE) {
            let of = n.options.get(OF).map(Value::to_string).unwrap_or_default();
            let document = DimensionRef::parse(&of).map(|d| d.document);
            let named = document.and_then(|d| sources.analysis_with(&d));
            let Some(named) = named else { continue };
            // Its design is made even when no study of it is asked for.
            studies.entry(named.id().to_owned()).or_default();
            let own = values.entry(named.id().to_owned()).or_default();
            if !own.contains(&of) {
                own.push(of);
            }
        }
        let follow = follow(graph);
        let mut out = Documents {
            sources,
            options,
            studies,
            values,
            benches: BTreeMap::new(),
            at: BTreeMap::new(),
            never: None,
            unfinished: None,
            has_meshes: has_meshes(graph, sources),
            is_finer: false,
            follow,
            same: graph.same.clone(),
            chains: Chains::new(sources, options, library, follow),
        };
        let variables = graph.graph.graph().nodes.iter();
        let variables = variables.filter(|n| n.ty == kangal_loop::VARIABLE);
        let mut varied: Vec<String> = variables
            .map(|n| {
                n.options
                    .get("of")
                    .map_or_else(String::new, Value::to_string)
            })
            .collect();
        varied.sort();
        out.same.begin(out.as_they_are(&varied));
        out
    }

    /// The studies its chain solved.
    pub(crate) fn results(&self) -> impl Iterator<Item = ChainResults> + '_ {
        self.chains.results()
    }

    /// The stamp of the open documents when `varied` are the variables.
    fn as_they_are(&self, varied: &[String]) -> u64 {
        let stamps = self.studies.iter().map(|(id, studies)| {
            let named = self.sources.named(id);
            let own = named.and_then(|n| Some((n.document.analysis()?, n.source.as_ref()?)));
            own.map_or_else(String::new, |(a, source)| {
                let stamp = crate::analysis_state::design_stamp(a, studies, source);
                with_values(stamp, self.values.get(id), Some(source))
            })
        });
        stamp_of(varied, stamps.chain(self.way()))
    }

    /// What the way the designs are meshed adds to their stamp.
    fn way(&self) -> Option<String> {
        self.follow.map(|least| format!("follow {least}"))
    }

    fn lang(&self) -> Lang {
        self.options.language
    }

    /// Computes the studies of analysis `id`, and all their numbers. The
    /// error says why there is no such design; none for a stamp: a study
    /// failed, which its numbers say.
    fn solve(
        &mut self,
        id: &str,
        design: &[Setting],
        answers: &mut Answers,
    ) -> Result<Option<String>, String> {
        let lang = self.lang();
        let named = self.sources.named(id);
        let named = named.ok_or("an analysis of the graph is not open")?;
        let source = named.source.as_ref();
        let source = source.ok_or_else(|| format!("the design of {} is not open", named.name()))?;
        let studies = self.studies.get(id).cloned().unwrap_or_default();
        let known: Vec<&Study> = (studies.iter())
            .filter_map(|s| named.studies().iter().find(|k| k.id == *s))
            .collect();
        if known.len() < studies.len() {
            return Err(format!(
                "{} has no longer the study a block names",
                named.name()
            ));
        }
        let settings = design.iter().map(|s| (s.of.as_str(), s.value));
        let mut changes = self.sources.changes(settings)?;
        in_their_units(&mut changes, source);
        if !self.benches.contains_key(id) {
            let made = DesignBench::new(&named.document, source, self.options);
            let made = made.map_err(|why| crate::i18n::tr(lang, why).to_owned())?;
            let made = match self.is_finer {
                true => made.on_finer_meshes(),
                false => made,
            };
            let made = made.following(self.follow);
            self.benches.insert(id.to_owned(), made);
        }
        let bench = self.benches.get_mut(id).ok_or("an analysis has no copy")?;
        let failed = bench.solve(&changes, &studies, lang).err();
        match &failed {
            None => self.at.insert(id.to_owned(), design.to_vec()),
            Some(_) => self.at.remove(id),
        };
        if failed.is_some() {
            let own = bench.unfinished().map(str::to_owned);
            self.unfinished = self.unfinished.take().or(own);
        }
        let solved = match failed {
            None => Ok(bench.solved(&studies)),
            Some(Unsolved::Design(why)) => return Err(why),
            Some(Unsolved::Study(why)) => {
                self.never = self.never.take().or(bench.never().map(str::to_owned));
                Err(why)
            }
        };
        let design = bench.solved(&studies);
        let asked = self.values.get(id);
        for of in asked.into_iter().flatten() {
            let options = [(OF.to_owned(), Value::Text(of.clone()))];
            let ask = Ask {
                block: VALUE.to_owned(),
                options: options.into(),
            };
            answers.push((ask, value_of(design.source(), of, lang)));
        }
        for study in known {
            let of = StudyRef {
                document: id.to_owned(),
                study: study.id,
            };
            for number in offered(study) {
                let options = [(STUDY, of.to_string()), (NUMBER, number.id.to_owned())];
                let options = options.map(|(k, v)| (k.to_owned(), Value::Text(v)));
                let ask = Ask {
                    block: RESULT.to_owned(),
                    options: options.into(),
                };
                let numbers = solved.as_ref().map_err(String::clone);
                let found = numbers.and_then(|s| given(s, study, number.id));
                answers.push((ask, found));
            }
        }
        let stamp = solved.ok().map(|s| s.stamp);
        Ok(stamp.map(|s| with_values(s, asked, design.source())))
    }
}

/// `stamp` with the parameters of the design, when values of it are asked for:
/// these follow from them and from the shape, which a cost has a stamp of.
fn with_values(stamp: String, asked: Option<&Vec<String>>, source: Option<&Source>) -> String {
    let Some((_, source)) = asked.zip(source) else {
        return stamp;
    };
    let mut h = Fnv::new();
    h.str(&stamp);
    for d in &source.designs {
        h.str(&format!("{:?}", d.state.parameters));
    }
    format!("{:016x}", h.finish())
}

/// The value kept as `of` in the design of `source`.
fn value_of(source: Option<&Source>, of: &str, lang: Lang) -> Result<Vec<Value>, String> {
    let of = DimensionRef::parse(of).ok_or("no value is chosen")?;
    let mut designs = source.iter().flat_map(|s| &s.designs);
    let document = designs.find(|d| d.meta.id == of.document);
    let document = document.ok_or("the document of the value is not open")?;
    let known = document.known_value(&of.parameter);
    let (value, kind) = known.map_err(|why| why.text(lang))?;
    Ok(vec![Value::Number(value * factor(kind))])
}

impl Documents<'_> {
    /// How the number `ask` names changes for 1 more of each of `by`, in the
    /// units of the graph.
    fn followed(
        &mut self,
        design: &[Setting],
        ask: &Ask,
        by: &[String],
    ) -> Result<Vec<f64>, String> {
        let of = StudyRef::parse(&text(ask, STUDY)).ok_or("no study is chosen")?;
        if self.at.get(&of.document).is_none_or(|at| at != design) {
            // Its numbers were known before: the study is solved again.
            let state = (self.never.take(), self.unfinished.take());
            let solved = self.solve(&of.document, design, &mut Answers::new());
            (self.never, self.unfinished) = state;
            solved?;
        }
        let dimensions = self.sources.changes(by.iter().map(|b| (b.as_str(), 0.0)))?;
        let dimensions: Vec<(String, ParamRef)> = (dimensions.into_iter())
            .map(|d| (d.document, d.parameter))
            .collect();
        let number = Some(text(ask, NUMBER)).filter(|n| !n.is_empty());
        let number = number.unwrap_or_else(|| USUAL.to_owned());
        let bench = self.benches.get(&of.document);
        let bench = bench.ok_or("the study was not computed")?;
        let found = bench.slopes(of.study, &number, &dimensions, self.lang())?;
        // The graph has degrees where the design has radians.
        let kind = |b: &String| {
            let (doc, d) = self.sources.dimension(b)?;
            Some(doc.param_value(&d.parameter)?.1)
        };
        let unit = by.iter().map(|b| kind(b).map_or(1.0, factor));
        Ok(found.iter().zip(unit).map(|(s, u)| s / u).collect())
    }
}

fn stamp_of(varied: &[String], stamps: impl Iterator<Item = String>) -> u64 {
    let mut h = Fnv::new();
    varied.iter().for_each(|v| h.str(v));
    stamps.for_each(|s| h.str(&s));
    h.finish()
}

/// Number `id` of `study` for a design.
fn given(design: &Design, study: &Study, id: &str) -> Result<Vec<Value>, String> {
    let values = design.given(study.id, id).or_else(|| match id {
        SAFETY => Some(vec![design.numbers(study.id).safety?]),
        SAFETY_AWAY => Some(vec![design.safety_away(study.id)?]),
        MASS => Some(vec![design.mass(&[study.id])?]),
        _ => None,
    });
    let values = values.filter(|v| v.iter().all(|x| x.is_finite()));
    let values = values.ok_or_else(|| format!("{} has no {id} for this design", study.name))?;
    Ok(values.into_iter().map(Value::Number).collect())
}

/// The answer to `ask` among those of its study, whatever settings it leaves
/// to their defaults.
fn answer(ask: &Ask, known: &Answers) -> Result<Vec<Value>, String> {
    if ask.block == VALUE {
        let of = text(ask, OF);
        let found = known
            .iter()
            .find(|(k, _)| k.block == VALUE && text(k, OF) == of);
        return match found {
            Some((_, found)) => found.clone(),
            None if of.is_empty() => Err("no value is chosen".into()),
            None => Err("the document of the value is not open".into()),
        };
    }
    let study = text(ask, STUDY);
    if study.is_empty() {
        return Err("no study is chosen".into());
    }
    let number = Some(text(ask, NUMBER)).filter(|n| !n.is_empty());
    let number = number.unwrap_or_else(|| USUAL.to_owned());
    let of_study = || known.iter().filter(|(k, _)| text(k, STUDY) == study);
    if let Some((_, found)) = of_study().find(|(k, _)| text(k, NUMBER) == number) {
        return found.clone();
    }
    let all: Vec<String> = of_study().map(|(k, _)| text(k, NUMBER)).collect();
    Err(format!(
        "the study gives no '{number}': it gives {}",
        all.join(", ")
    ))
}

impl World for Documents<'_> {
    fn now(&self, of: &str) -> Result<f64, String> {
        let found = self.sources.dimension(of);
        let (doc, dimension) = found.ok_or("the document of its dimension is not open")?;
        let value = doc.param_value(&dimension.parameter);
        let (value, kind) = value.ok_or("its dimension is no longer in the design")?;
        Ok(value * factor(kind))
    }

    fn stamp(&self, varied: &[String]) -> u64 {
        self.same.stamp_of(self.as_they_are(varied))
    }

    fn compute(
        &mut self,
        design: &[Setting],
        asks: &[Ask],
        cancel: &CancelToken,
    ) -> Result<Answers, String> {
        // All studies of the graph: a design that is asked for more later,
        // in the same studies, has it already.
        (self.never, self.unfinished) = (None, None);
        let ids: Vec<String> = self.studies.keys().cloned().collect();
        let (mut answers, mut stamps) = (Answers::new(), Vec::new());
        for id in ids {
            let solved = self.solve(&id, design, &mut answers);
            if progress::cancelled() {
                cancel.cancel();
                return Err("stopped".into());
            }
            stamps.push(solved?);
        }
        let mut varied: Vec<String> = design.iter().map(|s| s.of.clone()).collect();
        varied.sort();
        let stamps: Option<Vec<String>> = stamps.into_iter().collect();
        if let Some(stamps) = stamps {
            let stamps = stamps.into_iter().chain(self.way());
            self.same.add(stamp_of(&varied, stamps));
        }
        let own: Answers = asks
            .iter()
            .map(|a| (a.clone(), answer(a, &answers)))
            .collect();
        answers.retain(|(k, _)| asks.iter().all(|a| a != k));
        answers.extend(own);
        Ok(answers)
    }

    fn slopes(
        &mut self,
        design: &[Setting],
        asks: &[Ask],
        by: &[String],
        cancel: &CancelToken,
    ) -> Slopes {
        let mut out = Slopes::new();
        for ask in asks {
            let found = self.followed(design, ask, by);
            if progress::cancelled() {
                cancel.cancel();
                return out;
            }
            out.push((ask.clone(), found));
        }
        out
    }

    fn finer(&self) -> Option<Box<dyn World + '_>> {
        self.has_meshes.then(|| {
            let world = Documents {
                sources: self.sources,
                options: self.options,
                studies: self.studies.clone(),
                values: self.values.clone(),
                benches: BTreeMap::new(),
                at: BTreeMap::new(),
                has_meshes: true,
                never: None,
                unfinished: None,
                is_finer: true,
                follow: self.follow,
                same: self.same.clone(),
                chains: self.chains.on_finer_meshes(),
            };
            Box::new(world) as Box<dyn World + '_>
        })
    }

    fn never(&self) -> Option<String> {
        self.never.clone()
    }

    fn unfinished(&self) -> Option<String> {
        self.unfinished.clone()
    }

    fn stamp_of(&self, settings: &[Setting], ask: &Ask) -> u64 {
        self.chains.stamp_of(settings, ask)
    }

    fn perform(
        &mut self,
        settings: &[Setting],
        task: &Task,
        cancel: &CancelToken,
    ) -> Result<Outputs, Refusal> {
        let made = self.chains.perform(settings, task);
        if progress::cancelled() {
            cancel.cancel();
        }
        made
    }

    fn keeps(&self, handle: &Handle) -> bool {
        self.chains.keeps(handle)
    }
}
