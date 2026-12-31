// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a design graph goes through without a wire (docs/design/
//! design-loop.md, "On the canvas"): from the variables into the design and
//! its studies, from there to the results, and from Goal Search back to the
//! variables.

use crate::artisan_report::{DesignBlock, WayRound};
use crate::design_loop::{DesignLoop, DimensionRef, StudyRef, OF, RESULT, STUDY, VALUE};
use crate::graph_source::{Named, Sources};
use crate::registry::registry;
use kangal_artisan::{Node, NodeId, Value};
use kangal_loop::{SEARCH, VARIABLE};

/// What setting `name` of `n` holds.
fn option(n: &Node, name: &str) -> Option<String> {
    n.options.get(name).map(Value::to_string)
}

/// The document a variable or a Part Value is about.
fn document_of(n: &Node) -> Option<String> {
    Some(DimensionRef::parse(&option(n, OF)?)?.document)
}

fn has(named: &Named, document: &str) -> bool {
    let designs = named.source.iter().flat_map(|s| &s.designs);
    designs.into_iter().any(|d| d.meta.id == document)
}

/// Does `n` read what comes out of the analysis `named`?
fn reads(n: &Node, named: &Named, sources: &Sources) -> bool {
    match n.ty.as_str() {
        RESULT => {
            let of = option(n, STUDY).and_then(|s| StudyRef::parse(&s));
            of.is_some_and(|of| of.document == named.id())
        }
        // One analysis computes it, though several may be of its design.
        VALUE => {
            let own = document_of(n).and_then(|d| sources.analysis_with(&d));
            own.is_some_and(|own| own.id() == named.id())
        }
        _ => false,
    }
}

/// The names of the documents that are varied, then those of the studies.
fn lines(named: &Named, blocks: &[&Node]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |line: String| {
        if !out.contains(&line) {
            out.push(line);
        }
    };
    let designs = || named.source.iter().flat_map(|s| &s.designs);
    for document in blocks.iter().filter_map(|n| document_of(n)) {
        let own = designs().find(|d| d.meta.id == document);
        own.into_iter().for_each(|d| add(d.state.name.clone()));
    }
    for n in blocks.iter().filter(|n| n.ty == RESULT) {
        let of = option(n, STUDY).and_then(|s| StudyRef::parse(&s));
        let study = of.and_then(|of| named.studies().iter().find(|s| s.id == of.study));
        study.into_iter().for_each(|s| add(s.name.clone()));
    }
    out
}

fn design(named: &Named, nodes: &[Node], sources: &Sources) -> Option<DesignBlock> {
    let changes = |n: &&Node| {
        let own = (n.ty == VARIABLE).then(|| document_of(n)).flatten();
        own.is_some_and(|d| has(named, &d))
    };
    let variables: Vec<&Node> = nodes.iter().filter(changes).collect();
    let results: Vec<&Node> = (nodes.iter())
        .filter(|n| reads(n, named, sources))
        .collect();
    let all = [variables.clone(), results.clone()].concat();
    let ids = |own: Vec<&Node>| own.into_iter().map(|n| n.id).collect::<Vec<NodeId>>();
    (!all.is_empty()).then(|| DesignBlock {
        lines: lines(named, &all),
        variables: ids(variables),
        results: ids(results),
    })
}

pub(crate) fn way_round(own: &DesignLoop, sources: &Sources) -> WayRound {
    let nodes = &own.graph.graph().nodes;
    let designs = sources.named.iter();
    let designs = designs.filter_map(|named| design(named, nodes, sources));
    let search = nodes.iter().find(|n| n.ty == SEARCH);
    let tried = search.map_or_else(Vec::new, |search| {
        let all = kangal_loop::searched(&own.graph, registry().graph_blocks());
        all.into_iter().map(|to| (search.id, to)).collect()
    });
    WayRound {
        designs: designs.collect(),
        tried,
    }
}
