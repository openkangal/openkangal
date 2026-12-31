// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other designs of an analysed document, computed in copies of the
//! documents: the open ones never change. The parameter study and the design
//! graphs (`kangal-cmd-graph`) compute theirs here.

use crate::analysis::{
    is_material, Analysis, CaseNumbers, DesignSize, FormValues, ItemId, Study, StudyNumber,
    StudyNumbers, Values, VON_MISES_AWAY,
};
use crate::analysis_fields::Fields;
use crate::analysis_run::{compute, reason};
use crate::analysis_sensors::{beside, safety_away};
use crate::analysis_source::{Source, Sources};
use crate::analysis_state::{design_stamp, mass, missing, stamp, Missing};
use crate::doc::Document;
use crate::engines::adjoint::Sought;
use crate::engines::{Job, Telling};
use crate::finer_mesh::make_finer;
use crate::forms::adjoint::follow;
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::options::Options;
use crate::params::ParamRef;
use crate::picture::Solved;
use crate::progress;
use crate::session::Session;
use crate::workspace::design_trial::{DesignChange, DesignTrial};

pub mod chain;
mod following;
pub(crate) mod one_size;
mod placed;

use following::Following;
pub use following::MeshTold;

/// The materials a study can give by their places, and where to.
pub type Materials = Vec<(ParamRef, Vec<Material>)>;

/// Computes studies of an analysis for other designs.
pub struct DesignBench {
    /// A copy of the analysis: every design is computed in it.
    own: Session,
    /// The analysis without solutions: none of the design as it is may pass
    /// for one of another.
    analysis: Analysis,
    /// The same with the values of the design under way.
    tried: Analysis,
    trial: DesignTrial,
    /// Why no design at all can be computed ([`DesignBench::never`]).
    never: Option<String>,
    /// Why the last design was not finished ([`DesignBench::unfinished`]).
    unfinished: Option<String>,
    /// Its meshes are one step finer than those of the analysis.
    is_finer: bool,
    /// The element sizes of every design where the analysis has none.
    sizes: Vec<DesignSize>,
    /// They are not those the design as it is gets by itself.
    sizes_are_given: bool,
    /// What stands for the shape of the design as it is.
    as_it_is: String,
    /// The design as it is, for the mesh the others follow from.
    as_it_was: Source,
    following: Option<Following>,
    materials: Materials,
}

/// A design whose studies are computed.
pub struct Design<'a> {
    analysis: &'a Analysis,
    sources: &'a Sources,
    /// `design_stamp` of the documents of this design.
    pub stamp: String,
}

/// Why a design has no numbers, in words.
#[derive(Clone, Debug, PartialEq)]
pub enum Unsolved {
    /// There is no such design: the part cannot be made so.
    Design(String),
    /// The design is there, but a study of it cannot be computed.
    Study(String),
}

impl Unsolved {
    pub fn why(self) -> String {
        let (Unsolved::Design(why) | Unsolved::Study(why)) = self;
        why
    }
}

impl DesignBench {
    /// For `doc`, an analysis of `source`. Else the text key of why nothing
    /// can be computed. Loading the copies updates them: a stop reaches that,
    /// but their features do not count as designs of the operation under way.
    pub fn new(
        doc: &Document,
        source: &Source,
        options: &Options,
    ) -> Result<DesignBench, &'static str> {
        progress::apart(|| DesignBench::copied(doc, source, options))
    }

    fn copied(
        doc: &Document,
        source: &Source,
        options: &Options,
    ) -> Result<DesignBench, &'static str> {
        let mut analysis = doc.analysis().ok_or("err_ana_only")?.clone();
        for s in &mut analysis.studies {
            s.solution = None;
        }
        let mut own = Session::new();
        own.load_with_snapshot(doc.without_history(), None);
        own.cx.options = options.clone();
        Ok(DesignBench {
            own,
            tried: analysis.clone(),
            sizes: one_size::proposed(&analysis, source),
            sizes_are_given: false,
            as_it_is: source.fingerprint.clone(),
            as_it_was: source.clone(),
            following: None,
            materials: Materials::new(),
            analysis,
            trial: DesignTrial::of(source).ok_or("err_ana_incomplete")?,
            never: None,
            unfinished: None,
            is_finer: false,
        })
    }

    /// The same bench with meshes one step finer, to see whether a result
    /// still moves with the mesh.
    pub fn on_finer_meshes(self) -> DesignBench {
        DesignBench {
            is_finer: true,
            ..self
        }
    }

    /// The same bench with these element sizes in place of its own: those of
    /// designs computed before, which others are to be held against.
    pub fn with_sizes(self, sizes: &[DesignSize]) -> DesignBench {
        DesignBench {
            sizes_are_given: self.sizes != sizes,
            sizes: sizes.to_vec(),
            ..self
        }
    }

    /// The same bench with materials to choose from: the value of a change
    /// at one of these places is the place of a material in its list.
    pub fn with_materials(self, materials: Materials) -> DesignBench {
        DesignBench { materials, ..self }
    }

    /// The element sizes every design has where the analysis has none, mm.
    pub fn sizes(&self) -> &[DesignSize] {
        &self.sizes
    }

    /// What the last design lacked that every other one lacks too, such as a
    /// load: no value of a dimension brings it.
    pub fn never(&self) -> Option<&str> {
        self.never.as_deref()
    }

    /// Why the last design has no numbers, when that is only a limit of time
    /// or memory, or a stop: another try may do, and it is no bad design.
    pub fn unfinished(&self) -> Option<&str> {
        self.unfinished.as_deref()
    }

    /// Computes `cases` for the design with `changes`, each after all that
    /// goes into it, or says in words why they cannot be. After a stop
    /// ([`progress::cancelled`]) the answer means nothing.
    pub fn solve(
        &mut self,
        changes: &[DesignChange],
        cases: &[ItemId],
        lang: Lang,
    ) -> Result<Design<'_>, Unsolved> {
        progress::apart(|| self.compute(changes, cases, lang))?;
        Ok(self.solved(cases))
    }

    /// The design [`DesignBench::solve`] computed `cases` for last.
    pub fn solved(&self, cases: &[ItemId]) -> Design<'_> {
        let cx = &self.own.cx;
        let source = cx.analysis.source.as_ref();
        Design {
            analysis: cx.doc.analysis().unwrap_or(&self.tried),
            sources: &cx.analysis,
            stamp: source.map_or_else(String::new, |s| design_stamp(&self.tried, cases, s)),
        }
    }

    /// How number `id` of `study` changes for 1 more of each of `by` (the id of
    /// a document and a dimension of it; mm, radians or the number), at the
    /// design that was solved last; else why that is not known, in words. It
    /// takes about as long as the study.
    pub fn slopes(
        &self,
        study: ItemId,
        id: &str,
        by: &[(String, ParamRef)],
        lang: Lang,
    ) -> Result<Vec<f64>, String> {
        const GONE: &str = "the study has no result";
        let sources = &self.own.cx.analysis;
        let a = self.own.cx.doc.analysis().ok_or(GONE)?;
        let source = sources.source.as_ref().ok_or(GONE)?;
        let own = a.study(study).ok_or(GONE)?;
        let sought = Sought::behind(id);
        let sought = sought.ok_or("how this number changes with the shape cannot be computed")?;
        let solution = own.solution.as_ref().ok_or(GONE)?;
        let fields = sources.fields(study, &stamp(a, own, source)).ok_or(GONE)?;
        let job = Job {
            a,
            study: own,
            source,
            fed: Vec::new(),
            meshes_from: Vec::new(),
            brought: sources.brought.get(&study).into_iter().flatten().collect(),
            last: None,
            earlier: None,
            rounds: Default::default(),
            telling: Telling {
                line: format!("{}: {}", own.name, tr(lang, "ana_stage_slopes")),
                before: 0,
            },
        };
        let found = progress::apart(|| follow(&job, solution, &fields, sought, by));
        let found = found.map_err(|e| reason(lang, &e))?;
        // The number as it is shown may have another unit, or be read from the
        // nodes in another way; a temperature has only another zero.
        let part = match found.unit {
            "°C" => 1.0,
            _ => {
                let design = self.solved(&[study]);
                let shown = design.given(study, id).and_then(|v| v.first().copied());
                let shown = shown.or_else(|| design.mass(&[study])).ok_or(GONE)?;
                shown / found.value
            }
        };
        match part.is_finite() {
            true => Ok(found.by.into_iter().map(|v| v * part).collect()),
            false => Err("the result is 0".into()),
        }
    }

    /// Makes the design with `changes` and puts it into the copy of the
    /// analysis, with nothing computed.
    fn put_in(&mut self, changes: &[DesignChange], lang: Lang) -> Result<(), Unsolved> {
        (self.never, self.unfinished) = (None, None);
        if let Some(following) = &mut self.following {
            following.begin();
        }
        let source = match self.trial.with(changes, lang) {
            Ok(source) => source,
            Err(why) => {
                let is_limit = self.trial.is_unfinished();
                self.unfinished = is_limit.then(|| why.clone());
                return Err(Unsolved::Design(why));
            }
        };
        self.tried.clone_from(&self.analysis);
        let set = set_own_values(&mut self.tried, changes, &self.materials);
        set.map_err(|name| Unsolved::Design(cannot_be(&name, lang)))?;
        // The stamp of a design is of the analysis as the user has it, so
        // that it holds when the design is given to the model.
        let mut meshed = self.tried.clone();
        // The design as it is has these sizes by itself.
        let is_other = source.fingerprint != self.as_it_is || self.sizes_are_given;
        if is_other || self.is_finer || self.following.is_some() {
            one_size::hold(&mut meshed, &self.sizes);
        }
        if self.is_finer {
            make_finer(&mut meshed, &source);
            self.tried.clone_from(&meshed);
        }
        let cx = &mut self.own.cx;
        cx.analysis = Sources::default();
        cx.analysis.source = Some(source);
        if let Some(a) = cx.doc.analysis_mut() {
            *a = meshed;
        }
        Ok(())
    }

    fn compute(
        &mut self,
        changes: &[DesignChange],
        cases: &[ItemId],
        lang: Lang,
    ) -> Result<(), Unsolved> {
        self.put_in(changes, lang)?;
        let wanted = in_order(&self.tried, cases);
        let cx = &mut self.own.cx;
        if let Some((study, lacks)) = lacking(&self.tried, &wanted, &cx.analysis) {
            let why = in_words(study, &lacks, lang);
            let always = lacks.iter().any(Missing::is_of_setup);
            self.never = always.then(|| why.clone());
            return Err(Unsolved::Study(why));
        }
        if wanted.is_empty() {
            return Ok(());
        }
        self.bring_meshes(&wanted);
        let cx = &mut self.own.cx;
        let ran = compute(cx, &wanted);
        // The first that failed: what goes on from it only lacks its result.
        if let Some(id) = wanted.iter().find(|id| cx.analysis.failed.contains_key(id)) {
            let why = &cx.analysis.failed[id].1;
            let name = self.analysis.study(*id).map_or("", |s| &s.name);
            let why = match cases {
                [only] if only == id => why.clone(),
                _ => format!("{name}: {why}"),
            };
            let is_limit = cx.analysis.unfinished.contains(id);
            self.unfinished = is_limit.then(|| why.clone());
            return Err(Unsolved::Study(why));
        }
        let ran = ran.map(|_| ());
        ran.map_err(|why| Unsolved::Study(tr(lang, why).to_owned()))
    }
}

impl Design<'_> {
    /// The usual numbers of case `id`.
    pub fn numbers(&self, id: ItemId) -> CaseNumbers {
        numbers_of(self.analysis, id, self.sources).unwrap_or_default()
    }

    /// The number `id` its kind gives (`analysis::Gives`).
    pub fn given(&self, study: ItemId, id: &str) -> Option<Vec<f64>> {
        self.analysis.study(study)?.number(id)
    }

    /// Every number case `id` gives, with those worked out beside them.
    pub fn all_numbers(&self, id: ItemId) -> StudyNumbers {
        let none = StudyNumbers {
            study: id,
            ..StudyNumbers::default()
        };
        let Some(study) = self.analysis.study(id) else {
            return none;
        };
        let (Some(solution), Some(source)) = (&study.solution, self.source()) else {
            return none;
        };
        let mut more: Vec<(&str, Option<f64>)> = vec![
            // That of the body nearest to its strength goes first.
            (StudyNumber::SAFETY, self.numbers(id).safety),
            (StudyNumber::SAFETY_AWAY, self.safety_away(id)),
            (
                VON_MISES_AWAY,
                study
                    .number(VON_MISES_AWAY)
                    .and_then(|v| v.first().copied()),
            ),
        ];
        let own = beside(self.analysis, study, solution, source);
        more.extend(own.into_iter().map(|(id, v)| (id, Some(v))));
        StudyNumbers::of(study, &more)
    }

    /// The design itself.
    pub fn source(&self) -> Option<&Source> {
        self.sources.source.as_ref()
    }

    /// The safety factor of case `id` by its largest stress away from false
    /// peaks.
    pub fn safety_away(&self, id: ItemId) -> Option<f64> {
        safety_away(self.analysis, self.analysis.study(id)?, self.sources)
    }

    /// The tables and charts of a described kind.
    pub fn form(&self, study: ItemId) -> Option<&FormValues> {
        match &self.analysis.study(study)?.solution.as_ref()?.values {
            Values::Form(v) => Some(v),
            _ => None,
        }
    }

    /// The fields of a study, when it has some.
    pub fn fields(&self, study: ItemId) -> Option<&Fields> {
        self.sources.results.get(&study).map(|(_, f)| &**f)
    }

    /// The mass of what the first of `cases` is of.
    pub fn mass(&self, cases: &[ItemId]) -> Option<f64> {
        let study = self.analysis.study(*cases.first()?)?;
        mass(self.analysis, study, self.sources.source.as_ref()?)
    }
}

/// Gives `a` the values of `changes` that are for the analysis itself: its
/// loads, restraints, settings, sizes, connections and, by their places in
/// `materials`, its materials. Else the name of the first that cannot be or
/// is gone; `a` is no longer of use then.
pub(crate) fn set_own_values(
    a: &mut Analysis,
    changes: &[DesignChange],
    materials: &[(ParamRef, Vec<Material>)],
) -> Result<(), String> {
    for c in changes.iter().filter(|c| c.document.is_empty()) {
        let done = match is_material(&c.parameter) {
            true => {
                let own = materials.iter().find(|m| m.0 == c.parameter);
                let own = own.and_then(|m| m.1.get(c.value as usize));
                own.is_some_and(|m| a.set_material_at(&c.parameter, m.clone()))
            }
            false => a.set_own_number(&c.parameter, c.value),
        };
        if !done {
            let all = a.own_numbers().into_iter();
            let own = all.map(|n| n.row).find(|r| r.target == c.parameter);
            return Err(own.map_or_else(String::new, |r| r.name));
        }
    }
    Ok(())
}

/// Why `name`, a number of the analysis, cannot be what was asked for.
fn cannot_be(name: &str, lang: Lang) -> String {
    let why = tr(lang, "err_ana_vary_connection");
    match name.is_empty() {
        true => why.to_owned(),
        false => format!("{name}: {why}"),
    }
}

/// The cases with all whose results go into them or come back, over any number of steps;
/// each once, after those that go into it.
pub(crate) fn in_order(a: &Analysis, cases: &[ItemId]) -> Vec<ItemId> {
    fn add(a: &Analysis, id: ItemId, out: &mut Vec<ItemId>) {
        if out.contains(&id) {
            return;
        }
        // The links make no circle: a checked document (analysis/graph.rs).
        let study = a.study(id);
        let inputs = study.map_or(&[][..], |s| &s.inputs);
        inputs.iter().for_each(|i| add(a, i.from, out));
        // One that answers it brought it along already.
        if !out.contains(&id) {
            out.push(id);
        }
        // What comes back into it is computed with it.
        let back = study.map_or(&[][..], |s| &s.back);
        back.iter().for_each(|b| add(a, b.from, out));
    }
    let mut out = Vec::new();
    cases.iter().for_each(|id| add(a, *id, &mut out));
    out
}

/// The first of `cases` that lacks something, and what. Results of others are
/// not missing: they are computed in the same run, so `cases` has to have
/// these too.
pub(crate) fn lacking<'a>(
    a: &'a Analysis,
    cases: &[ItemId],
    sources: &Sources,
) -> Option<(&'a Study, Vec<Missing>)> {
    let of = |s: &'a Study| {
        let mut lacks = missing(a, s, sources);
        lacks.retain(|m| !matches!(m, Missing::Input(_)));
        (!lacks.is_empty()).then_some((s, lacks))
    };
    cases.iter().filter_map(|id| a.study(*id)).find_map(of)
}

fn in_words(study: &Study, lacks: &[Missing], lang: Lang) -> String {
    let words: Vec<String> = lacks.iter().map(|m| m.text(lang)).collect();
    format!("{}: {}", study.name, words.join("; "))
}

/// The numbers of case `id`, solved.
fn numbers_of(a: &Analysis, id: ItemId, sources: &Sources) -> Option<CaseNumbers> {
    let study = a.study(id)?;
    let solution = study.solution.as_ref()?;
    if let Some(v) = solution.as_static() {
        let solved = Solved::of(a, study, sources);
        return Some(CaseNumbers {
            von_mises: Some(v.max_von_mises),
            displacement: Some(v.max_displacement),
            safety: solved.and_then(|s| s.safety(v)),
            ..CaseNumbers::default()
        });
    }
    if let Values::Buckling(v) = &solution.values {
        let factors = v.factors.iter().map(|f| f.factor);
        // A negative one is for the loads turned round.
        return Some(CaseNumbers {
            load_factor: factors.filter(|f| *f > 0.0).min_by(f64::total_cmp),
            ..CaseNumbers::default()
        });
    }
    let first = solution.as_frequency()?.modes.first()?;
    Some(CaseNumbers {
        frequency: Some(first.frequency),
        ..CaseNumbers::default()
    })
}
