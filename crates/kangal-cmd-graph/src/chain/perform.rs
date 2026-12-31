// SPDX-License-Identifier: AGPL-3.0-or-later
//! Computes a study block of a graph: finds its analysis, reads what is
//! wired into it, and hands on what came out.

use super::condition::{self, ConditionRef, Told};
use super::ports::{inputs, Takes, STATES};
use super::quantities::in_document;
use super::states::{of_results, states, together, Change, Follows, States, Varied};
use super::{outcome, study_block};
use crate::analysis::{measured, LeafValue, Study, StudyKind, TEMPERATURE};
use crate::analysis_brought::{Brought, Travels};
use crate::chain_results::ChainResults;
use crate::design_loop::{StudyRef, STUDY};
use crate::graph_source::{Named, Sources};
use crate::i18n::{tr, Lang};
use crate::material::Library;
use crate::options::Options;
use crate::progress;
use crate::workspace::design_trial::DesignChange;
use kangal_artisan::hash::Fnv;
use kangal_artisan::{Handle, Value};
use kangal_cmd_analysis::design_bench::chain::{moved, ChainBench, Linked};
use kangal_cmd_analysis::design_bench::{DesignBench, Unsolved};
use kangal_loop::{Ask, Outputs, Refusal, Setting, Task};
use std::collections::BTreeMap;

/// 0 °C in K.
const ZERO_CELSIUS: f64 = 273.15;

/// The analyses a chain computes in, by their documents.
pub(crate) struct Chains<'a> {
    sources: &'a Sources,
    options: &'a Options,
    library: &'a Library,
    /// Each made with its first study.
    benches: BTreeMap<String, ChainBench>,
    /// Their meshes are finer than those of the analyses.
    is_finer: bool,
    /// Their meshes follow the shape, as long as they keep this part of their quality.
    follow: Option<f64>,
}

fn task(why: impl Into<String>) -> Refusal {
    Refusal::Task(why.into())
}

fn refused(why: Unsolved) -> Refusal {
    match why {
        Unsolved::Design(why) => Refusal::Design(why),
        Unsolved::Study(why) => Refusal::Task(why),
    }
}

/// The study a block names, as `ask` has it.
fn study_of(ask: &Ask) -> Result<StudyRef, String> {
    let named = ask.options.get(STUDY).map(Value::to_string);
    let named = named
        .filter(|n| !n.is_empty())
        .ok_or("no study is chosen")?;
    StudyRef::parse(&named).ok_or_else(|| format!("'{named}' is no study"))
}

impl<'a> Chains<'a> {
    pub fn new(
        sources: &'a Sources,
        options: &'a Options,
        library: &'a Library,
        follow: Option<f64>,
    ) -> Self {
        Chains {
            sources,
            options,
            library,
            benches: BTreeMap::new(),
            is_finer: false,
            follow,
        }
    }

    /// The same with finer meshes and nothing computed.
    pub fn on_finer_meshes(&self) -> Self {
        Chains {
            is_finer: true,
            ..Chains::new(self.sources, self.options, self.library, self.follow)
        }
    }

    fn lang(&self) -> Lang {
        self.options.language
    }

    pub fn keeps(&self, handle: &Handle) -> bool {
        self.benches.values().any(|b| b.keeps(handle.key()))
    }

    /// What was computed for the last design of each analysis.
    pub fn results(&self) -> impl Iterator<Item = ChainResults> + '_ {
        self.benches.values().filter_map(ChainBench::results)
    }

    /// The values of `settings` for the documents analysis `named` is of.
    fn changes(&self, named: &Named, settings: &[Setting]) -> Result<Vec<DesignChange>, String> {
        let source = named.source.as_ref();
        let source = source.ok_or_else(|| format!("the design of {} is not open", named.name()))?;
        let settings = settings.iter().map(|s| (s.of.as_str(), s.value));
        let mut changes = self.sources.changes(settings)?;
        changes.retain(|c| source.designs.iter().any(|d| d.meta.id == c.document));
        crate::documents::in_their_units(&mut changes, source);
        Ok(changes)
    }

    /// What `ask` is computed from in the documents: the study with what it
    /// stands on, and the design with the values of `settings`.
    pub fn stamp_of(&self, settings: &[Setting], ask: &Ask) -> u64 {
        let mut h = Fnv::new();
        let mut add = |r: Result<String, String>| match r {
            Ok(text) => h.str(&text),
            Err(why) => h.str(&why),
        };
        let found = study_of(ask).and_then(|of| {
            let key = of.to_string();
            self.sources
                .study(&key)
                .ok_or_else(|| "its analysis is not open".to_owned())
        });
        match found {
            Err(why) => add(Err(why)),
            Ok((named, study)) => {
                add(Ok(text_of(named, study)));
                let changes = self.changes(named, settings);
                add(changes.and_then(|c| {
                    let source = named.source.as_ref().ok_or("not open")?;
                    source.text_with(&c, self.lang())
                }));
                add(Ok(
                    serde_json::to_string(&self.library.user()).unwrap_or_default()
                ));
            }
        }
        h.finish()
    }

    /// Computes the block of `t` for the design of `settings`.
    pub fn perform(&mut self, settings: &[Setting], t: &Task) -> Result<Outputs, Refusal> {
        let of = study_of(&t.ask).map_err(task)?;
        let sources = self.sources;
        let (named, study) = sources
            .study(&of.to_string())
            .ok_or_else(|| task("its analysis is not open, or no longer has the study"))?;
        if !study_block::fits(&t.ask.block, study) {
            let kind = tr(self.lang(), study.kind.about().command);
            return Err(task(format!(
                "{} is another kind of study: {kind}",
                study.name
            )));
        }
        let changes = self.changes(named, settings).map_err(task)?;
        self.bench(named)?;
        let asked = self.asked(t, &of, study)?;
        let several = !asked.states.at.is_empty();
        let mut made = Vec::new();
        for (state, own) in (0u32..).zip(&asked.states.changes) {
            let linked = self.linked(t.key, state, &asked, own, (&of, study), &changes)?;
            let lang = self.lang();
            let bench = self.benches.get_mut(&of.document);
            let bench = bench.ok_or_else(|| task("an analysis has no copy"))?;
            let solved = bench.solve(&changes, &linked, lang).map_err(refused);
            if progress::cancelled() {
                return Err(task("stopped"));
            }
            let (design, id) = solved.map_err(|e| match several {
                true => in_state(e, asked.states.at[state as usize]),
                false => e,
            })?;
            let handle = |what: &str| Handle {
                of: format!("{}\\{}", named.name(), study.name),
                what: what.to_owned(),
                stamp: t.key,
                state,
            };
            made.push(outcome::of(&design, id, study.kind, handle));
        }
        let mut out = together(made);
        if several {
            let at = asked.states.at.iter().map(|v| Value::Number(*v));
            out.insert(STATES.to_owned(), vec![at.collect()]);
        }
        Ok(out)
    }

    fn bench(&mut self, named: &Named) -> Result<(), Refusal> {
        if self.benches.contains_key(named.id()) {
            return Ok(());
        }
        let source = named.source.as_ref();
        let source = source.ok_or_else(|| task("the design is not open"))?;
        let made = DesignBench::new(&named.document, source, self.options);
        let made = made.map_err(|why| task(tr(self.lang(), why)))?;
        let made = match self.is_finer {
            true => made.on_finer_meshes(),
            false => made,
        };
        let made = made.following(self.follow);
        self.benches
            .insert(named.id().to_owned(), ChainBench::new(made));
        Ok(())
    }

    /// What the wires of `t` say about `study`.
    fn asked(&self, t: &Task, of: &StudyRef, study: &Study) -> Result<Asked, Refusal> {
        let mut out = Asked::default();
        let mut varied: Vec<Varied> = Vec::new();
        let mut follows = Vec::new();
        for p in inputs(study.kind) {
            let Some(values) = t.inputs.get(&p.name).filter(|v| !v.is_empty()) else {
                continue;
            };
            let what = match p.role {
                Takes::Setting { path, value } => {
                    let is_name = matches!(value, LeafValue::Name(_));
                    let read = |v: &Value| {
                        let v = match (is_name, v) {
                            (true, Value::Text(name)) => LeafValue::Name(name.clone()),
                            (true, _) => return None,
                            (false, v) => leaf(&study.kind, &path, v)?,
                        };
                        Some(Change::Setting(path.clone(), v))
                    };
                    let what = if is_name { "a name" } else { "a number" };
                    let all = each(&p.name, values, what, read)?;
                    out.put(&p.name, all, &mut varied);
                    continue;
                }
                Takes::Conditions => {
                    conditions(of, study, values, &mut out, &mut varied, &mut follows)?;
                    continue;
                }
                Takes::Material => {
                    let all = values.iter().map(|v| self.material(&v.to_string()));
                    let all = all.collect::<Result<Vec<_>, _>>()?;
                    out.put(&p.name, all, &mut varied);
                    continue;
                }
                Takes::Curve => {
                    out.base.curve = Some(curve(values)?);
                    continue;
                }
                Takes::Course(c) => {
                    let mut rows = curve(values)?;
                    if c.is_warmth() {
                        rows.iter_mut().for_each(|r| r[1] -= ZERO_CELSIUS);
                    }
                    out.base.courses.push((c, rows));
                    continue;
                }
                Takes::Moment => {
                    let read = |v: &Value| v.as_number().map(Change::Moment);
                    let all = each(&p.name, values, "times", read)?;
                    out.moment_given = true;
                    out.put(&p.name, all, &mut varied);
                    continue;
                }
                Takes::Place => {
                    let read = |v: &Value| {
                        let v = v.as_number().filter(|v| *v >= 1.0 && v.fract() == 0.0)?;
                        Some(Change::Place(v as usize))
                    };
                    let all = each(&p.name, values, "whole numbers from 1", read)?;
                    out.put(&p.name, all, &mut varied);
                    continue;
                }
                Takes::Feed(f) => f.what,
                Takes::Pressure => super::ports::PRESSURE,
            };
            let led = handles(what, values)?;
            out.order.extend(led.iter().map(|h| h.stamp));
            let (beside, vary) = of_results(what, led);
            out.results
                .extend(beside.into_iter().map(|h| (what.to_owned(), h)));
            varied.extend(vary);
        }
        out.states = states(&follows, varied, out.moment_given).map_err(task)?;
        Ok(out)
    }

    fn material(&self, name: &str) -> Result<Change, Refusal> {
        let found = self.library.find(name);
        let none = || task(format!("the library has no material '{name}'"));
        Ok(Change::Material(Box::new(found.ok_or_else(none)?)))
    }

    /// State number `state` of what was `asked`, which has `own` changes.
    fn linked(
        &mut self,
        key: u64,
        state: u32,
        asked: &Asked,
        own: &[Change],
        study: (&StudyRef, &Study),
        changes: &[DesignChange],
    ) -> Result<Linked, Refusal> {
        let mut out = Linked {
            key: Handle::key_of(key, state),
            task: key,
            state,
            study: study.0.study,
            ..asked.base.clone()
        };
        let mut results = asked.results.clone();
        for c in own {
            match c {
                Change::Result(what, h) => results.push((what.clone(), h.clone())),
                other => put(&mut out, other.clone()),
            }
        }
        let place = |h: &Handle| asked.order.iter().position(|s| *s == h.stamp);
        results.sort_by_key(|(_, h)| place(h));
        let mut whats: Vec<String> = results.iter().map(|r| r.0.clone()).collect();
        whats.sort();
        whats.dedup();
        for what in whats {
            let of_it = results.iter().filter(|r| r.0 == what);
            let all: Vec<Handle> = of_it.map(|r| r.1.clone()).collect();
            self.lead_in(&what, &all, study, changes, &mut out)?;
        }
        Ok(out)
    }

    /// Lets the results `handles` into `study` as `what`.
    fn lead_in(
        &mut self,
        what: &str,
        handles: &[Handle],
        (of, study): (&StudyRef, &Study),
        changes: &[DesignChange],
        out: &mut Linked,
    ) -> Result<(), Refusal> {
        let mut own = Vec::new();
        for h in handles {
            let here = self.benches.get(&of.document);
            let is_here = here.is_some_and(|b| b.keeps(h.key()));
            let travels = travels(what);
            // Beside it in the same analysis a result goes in as the
            // analysis itself links it; a pressure never does.
            if is_here && travels != Some(Travels::Pressure) {
                own.push(h.key());
                continue;
            }
            let Some(travels) = travels else {
                return Err(task(format!(
                    "{} is in another analysis: only temperatures and the pressure on walls go \
                     from one to another, for {} both studies have to stand in the same",
                    h.of, h.what
                )));
            };
            if !study.kind.is_loaded_from_elsewhere() {
                return Err(task(format!(
                    "{} is in another analysis: its {} go into a static or nonlinear case only",
                    h.of, h.what
                )));
            }
            out.brought
                .push(self.brought(h, travels, of, changes, (out.moment, out.place))?);
        }
        if !own.is_empty() {
            out.inputs.push((what.to_owned(), own));
        }
        Ok(())
    }

    /// The result `h` with the way from the bodies of study `of` to those it
    /// was computed on.
    fn brought(
        &mut self,
        h: &Handle,
        what: Travels,
        of: &StudyRef,
        changes: &[DesignChange],
        (moment, place): (Option<f64>, Option<usize>),
    ) -> Result<Brought, Refusal> {
        let lang = self.lang();
        let into = self.benches.get_mut(&of.document);
        let into = into.ok_or_else(|| task("an analysis has no copy"))?;
        let to = into.stands(changes, of.study, lang).map_err(refused)?;
        let from = self.benches.values().find(|b| b.keeps(h.key()));
        let from = from.ok_or_else(|| task(format!("{} is not at hand", h.of)))?;
        let place = moved(&to, &from.stood(h.key()), place);
        let place = place.map_err(|why| task(format!("{}: {why}", h.of)))?;
        from.brings(h.key(), what, moment, place).map_err(task)
    }
}

/// How a result goes into another analysis, when it can.
fn travels(what: &str) -> Option<Travels> {
    match what {
        TEMPERATURE => Some(Travels::Temperature),
        super::ports::PRESSURE => Some(Travels::Pressure),
        _ => None,
    }
}

/// The study, its mesh and all that the analysis has for every study, as
/// text; not where cards stand, nor what came out.
fn text_of(named: &Named, study: &Study) -> String {
    let Some(a) = named.document.analysis() else {
        return String::new();
    };
    let mut own = a.clone();
    let needed = a.with_inputs(&[study.id]);
    own.studies.retain(|s| needed.contains(&s.id));
    for s in &mut own.studies {
        s.solution = None;
        s.place = None;
        s.runs.clear();
        s.kept.clear();
        s.sensors.clear();
    }
    own.parameter_studies.clear();
    own.hand_checks.clear();
    own.report = None;
    own.next_id = 0;
    own.drop_unused();
    let text = serde_json::to_string(&(&own.bodies, &own.connections, &own.groups));
    let more = serde_json::to_string(&(&own.materials, own.temperature, &own.meshes));
    let studies = serde_json::to_string(&own.studies);
    [text, more, studies]
        .into_iter()
        .map(Result::unwrap_or_default)
        .collect()
}

/// What the wires say, before it is known which state has what.
#[derive(Default)]
struct Asked {
    /// What all states have.
    base: Linked,
    /// Results that go into every state, and as what.
    results: Vec<(String, Handle)>,
    /// The stamps of all results in the order of their wires, which says
    /// which of several bearings or factors each is for.
    order: Vec<u64>,
    moment_given: bool,
    states: States,
}

impl Asked {
    /// One value counts for every state, several for one each.
    fn put(&mut self, name: &str, mut all: Vec<Change>, varied: &mut Vec<Varied>) {
        if all.len() == 1 {
            if let Some(only) = all.pop() {
                put(&mut self.base, only);
            }
            return;
        }
        varied.push(Varied {
            name: name.to_owned(),
            each: all,
        });
    }
}

/// Puts what is no result into `out`.
fn put(out: &mut Linked, c: Change) {
    match c {
        Change::Setting(path, v) => out.settings.push((path, v)),
        Change::Condition(item, path, v) => out.conditions.push((item, path, v)),
        Change::Material(m) => out.material = Some(*m),
        Change::Moment(t) => out.moment = Some(t),
        Change::Place(n) => out.place = Some(n),
        Change::Result(..) => {}
    }
}

fn in_state(why: Refusal, at: f64) -> Refusal {
    match why {
        Refusal::Task(why) => Refusal::Task(format!("state {at}: {why}")),
        design => design,
    }
}

/// `values` of input `name`, each read as `what`.
fn each(
    name: &str,
    values: &[Value],
    what: &str,
    read: impl Fn(&Value) -> Option<Change>,
) -> Result<Vec<Change>, Refusal> {
    let all: Option<Vec<Change>> = values.iter().map(read).collect();
    all.ok_or_else(|| task(format!("'{name}' takes {what}")))
}

fn handles(what: &str, values: &[Value]) -> Result<Vec<Handle>, Refusal> {
    let one = |v: &Value| match v {
        Value::Handle(h) => Ok(h.clone()),
        _ => Err(task(format!("'{what}' takes the result of a study"))),
    };
    values.iter().map(one).collect()
}

/// A value of a wire as the document holds the setting at `path`.
fn leaf(kind: &StudyKind, path: &str, v: &Value) -> Option<LeafValue> {
    if let Value::Bool(on) = v {
        return Some(LeafValue::Switch(*on));
    }
    let v = v.as_number()?;
    let held = match measured(kind, path) {
        Some((q, more)) => in_document(q, v) - more,
        None => v,
    };
    Some(LeafValue::Number(held))
}

/// The values of supports and loads among `values`; the same one several
/// times has one for each state.
fn conditions(
    of: &StudyRef,
    study: &Study,
    values: &[Value],
    out: &mut Asked,
    varied: &mut Vec<Varied>,
    follows: &mut Vec<Follows>,
) -> Result<(), Refusal> {
    let mut each: Vec<(ConditionRef, Vec<Change>)> = Vec::new();
    for v in values {
        let told = condition::told(&v.to_string(), study).map_err(task)?;
        if told.study() != of {
            return Err(task(format!(
                "a value for a support or load of another study is led into {}",
                study.name
            )));
        }
        match told {
            Told::Value(c, v) => {
                let own = Change::Condition(c.item, c.path.clone(), v);
                match each.iter_mut().find(|e| e.0 == c) {
                    Some((_, all)) => all.push(own),
                    None => each.push((c, vec![own])),
                }
            }
            Told::Follows(c, rows) => follows.push(Follows {
                item: c.item,
                path: c.path,
                rows,
            }),
            Told::OverTime(item, _, rows) => {
                let own = study.loads.iter().find(|l| l.id == item);
                let gone = || task(format!("{} no longer has the load of a table", study.name));
                let load = own.ok_or_else(gone)?;
                let rows = condition::table_held(&load.what, &rows);
                out.base.tables.push((item, rows));
            }
        }
    }
    for (_, all) in each {
        out.put(super::ports::CONDITIONS, all, varied);
    }
    Ok(())
}

fn curve(values: &[Value]) -> Result<Vec<[f64; 2]>, Refusal> {
    let row = |v: &Value| match v {
        Value::Point(p) | Value::Vector(p) => Some([p.x, p.y]),
        _ => None,
    };
    let rows: Option<Vec<[f64; 2]>> = values.iter().map(row).collect();
    rows.ok_or_else(|| task("the table takes points: x and y"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_goes_in_the_unit_of_the_document() {
        let of = |path: &str, v: Value| {
            let mut all = StudyKind::all_new();
            let owner = path.split('.').next().unwrap();
            let kind = all.find(|k| format!("{k:?}").starts_with(owner)).unwrap();
            leaf(&kind, path, &v)
        };
        let start = of("HeatOverTime.start", Value::Number(300.0));
        assert!(matches!(start, Some(LeafValue::Number(v)) if (v - 26.85).abs() < 1e-9));
        let modes = of("Frequency.modes", Value::Integer(8));
        assert_eq!(modes, Some(LeafValue::Number(8.0)));
        assert_eq!(of("Frequency.modes", Value::Text("x".into())), None);
    }

    #[test]
    fn a_table_is_made_of_points() {
        let points = [Value::Point(crate::DVec3::new(1.0, 2.0, 0.0))];
        assert_eq!(curve(&points), Ok(vec![[1.0, 2.0]]));
        assert!(curve(&[Value::Bool(true)]).is_err());
        assert!(handles("x", &[Value::Bool(true)]).is_err());
    }

    #[test]
    fn only_some_results_go_from_one_analysis_to_another() {
        assert_eq!(travels(TEMPERATURE), Some(Travels::Temperature));
        assert_eq!(travels("solution"), None);
    }
}
