// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a design graph knows of the analyses it names (docs/design/
//! design-loop.md, "Documents"): copies the workspace keeps current between
//! events (`workspace_graph.rs`). Blocks name dimensions and studies in
//! them.

use crate::analysis::Study;
use crate::analysis_source::Source;
use crate::chain_results::{ChainResults, Put};
use crate::design_loop::{DimensionRef, Names, StudyRef};
use crate::doc::Document;
use crate::params::ParamRow;
use crate::product::Link;
use crate::workspace::design_trial::DesignChange;
use kangal_loop::{Evaluated, Runner};
use std::sync::Arc;

/// An analysis named by the graph, with the design it is of.
#[derive(Clone, Debug)]
pub struct Named {
    pub document: Arc<Document>,
    /// None while its part or product is not open.
    pub source: Option<Source>,
}

impl Named {
    pub fn id(&self) -> &str {
        &self.document.meta.id
    }

    pub fn name(&self) -> &str {
        &self.document.state.name
    }

    pub fn studies(&self) -> &[Study] {
        self.document.analysis().map_or(&[], |a| &a.studies)
    }
}

/// The analyses, and what the graph gave last.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// The open analyses, in the order they were opened.
    pub open: Vec<Link>,
    /// Those the graph names, as far as they are open.
    pub named: Vec<Named>,
    /// Those that are not open: the name, and where it was looked for.
    pub missing: Vec<(String, Option<String>)>,
    /// Goes up when any of these change.
    pub revision: u64,
    /// What the blocks gave when they ran last, for the values on the wires.
    pub runner: Runner,
    /// The round whose values the graph shows; none: the last one.
    pub shown: Option<usize>,
    /// The studies the last round is made of, solved, as far as they were
    /// computed since the program was started.
    pub chains: Vec<Arc<ChainResults>>,
    /// Results for the analyses: the workspace puts them in after the event.
    pub put: Vec<Put>,
}

/// A dimension blocks can vary.
pub struct Dimension<'a> {
    pub document: &'a Document,
    pub row: ParamRow,
}

impl Dimension<'_> {
    pub fn key(&self) -> String {
        let of = DimensionRef {
            document: self.document.meta.id.clone(),
            parameter: self.row.target.clone(),
        };
        of.to_string()
    }

    /// `Bracket\Pad.1\FirstLimit\Length`.
    pub fn name(&self) -> String {
        format!("{}\\{}", self.document.state.name, self.row.name)
    }
}

impl Sources {
    pub fn named(&self, id: &str) -> Option<&Named> {
        self.named.iter().find(|n| n.id() == id)
    }

    /// The first of `links`, those of the graph, that is not open; right
    /// also before the workspace has looked for them.
    pub fn not_open<'a>(&self, links: &'a [Link]) -> Option<&'a Link> {
        links.iter().find(|l| self.named(&l.id).is_none())
    }

    /// The designs, each document once though several analyses are of it.
    fn designs(&self) -> Vec<&Document> {
        let mut out: Vec<&Document> = Vec::new();
        for d in self
            .named
            .iter()
            .flat_map(|n| &n.source)
            .flat_map(|s| &s.designs)
        {
            if out.iter().all(|o| o.meta.id != d.meta.id) {
                out.push(d);
            }
        }
        out
    }

    /// Every dimension a value can be given to.
    pub fn dimensions(&self) -> Vec<Dimension<'_>> {
        let free = |document| {
            let rows = crate::workspace::design_trial::free_params(document);
            rows.into_iter().map(move |row| Dimension { document, row })
        };
        self.designs().into_iter().flat_map(free).collect()
    }

    /// Every value the designs give: what a cost, a formula or a graph comes
    /// to, which nobody types.
    pub fn values(&self) -> Vec<Dimension<'_>> {
        let given = |document| {
            let free = crate::workspace::design_trial::free_params(document);
            let is_free = move |r: &ParamRow| free.iter().any(|f| f.target == r.target);
            let rows = document.param_rows().into_iter();
            rows.filter(move |r| r.kind.is_number() && !is_free(r))
                .map(move |row| Dimension { document, row })
        };
        self.designs().into_iter().flat_map(given).collect()
    }

    /// The analysis whose design has document `id`.
    pub fn analysis_with(&self, id: &str) -> Option<&Named> {
        let has = |n: &&Named| {
            let designs = n.source.iter().flat_map(|s| &s.designs);
            designs.into_iter().any(|d| d.meta.id == id)
        };
        self.named.iter().find(has)
    }

    /// The dimension a block keeps as `key`, with its document.
    pub fn dimension(&self, key: &str) -> Option<(&Document, DimensionRef)> {
        let of = DimensionRef::parse(key)?;
        let mut designs = self.designs().into_iter();
        Some((designs.find(|d| d.meta.id == of.document)?, of))
    }

    /// The study a block keeps as `key`, with its analysis.
    pub fn study(&self, key: &str) -> Option<(&Named, &Study)> {
        let of = StudyRef::parse(key)?;
        let named = self.named(&of.document)?;
        let study = named.studies().iter().find(|s| s.id == of.study)?;
        Some((named, study))
    }

    /// What a block's `key` is called: `Bracket\Pad.1\...`,
    /// `Analysis1\Static.1`; none while the document is not open.
    pub fn label(&self, key: &str) -> Option<String> {
        if let Some((named, study)) = self.study(key) {
            return Some(format!("{}\\{}", named.name(), study.name));
        }
        let (doc, of) = self.dimension(key)?;
        let name = doc.param_label(&of.parameter);
        Some(format!("{}\\{name}", doc.state.name))
    }

    /// What the values `design` of variables mean for the documents.
    pub fn changes<'a>(
        &self,
        design: impl IntoIterator<Item = (&'a str, f64)>,
    ) -> Result<Vec<DesignChange>, String> {
        let change = |(key, value): (&str, f64)| {
            let of = DimensionRef::parse(key).ok_or("a variable names no dimension")?;
            Ok(DesignChange {
                document: of.document,
                parameter: of.parameter,
                value,
            })
        };
        design.into_iter().map(change).collect()
    }

    /// The values on the wires when the blocks ran last.
    pub fn seen(&self) -> &Evaluated {
        &self.runner.seen
    }
}

/// The one of `all` called `text`, by its whole name or, when only one ends
/// so, without its document.
fn called<T>(all: Vec<T>, name: impl Fn(&T) -> String, text: &str) -> Result<T, String> {
    let text = text.trim();
    let short = |t: &T| name(t).split_once('\\').is_some_and(|(_, own)| own == text);
    let whole = |t: &T| name(t) == text;
    let mut found: Vec<T> = Vec::new();
    let mut whole_found = None;
    for t in all {
        if whole(&t) {
            whole_found = Some(t);
            break;
        }
        if short(&t) {
            found.push(t);
        }
    }
    if let Some(t) = whole_found {
        return Ok(t);
    }
    match (found.pop(), found.is_empty()) {
        (Some(one), true) => Ok(one),
        (Some(_), false) => Err(format!(
            "'{text}' is in several documents: name the document too"
        )),
        (None, _) => Err(format!("nothing is called '{text}'")),
    }
}

impl Names for Sources {
    fn dimension(&self, text: &str) -> Result<String, String> {
        if text.is_empty() || DimensionRef::parse(text).is_some() {
            return Ok(text.to_owned());
        }
        let found = called(self.dimensions(), Dimension::name, text);
        let found = found.map_err(|why| format!("no dimension to vary: {why}"))?;
        Ok(found.key())
    }

    fn value(&self, text: &str) -> Result<String, String> {
        if text.is_empty() || DimensionRef::parse(text).is_some() {
            return Ok(text.to_owned());
        }
        let found = called(self.values(), Dimension::name, text);
        let found = found.map_err(|why| format!("no such value: {why}"))?;
        Ok(found.key())
    }

    fn study(&self, text: &str) -> Result<String, String> {
        if text.is_empty() || StudyRef::parse(text).is_some() {
            return Ok(text.to_owned());
        }
        let all = self
            .named
            .iter()
            .flat_map(|n| n.studies().iter().map(move |s| (n, s)));
        let name = |(n, s): &(&Named, &Study)| format!("{}\\{}", n.name(), s.name);
        let found = called(all.collect(), name, text);
        let (named, study) = found.map_err(|why| format!("no such study: {why}"))?;
        let of = StudyRef {
            document: named.id().to_owned(),
            study: study.id,
        };
        Ok(of.to_string())
    }
}
