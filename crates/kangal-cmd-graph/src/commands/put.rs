// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results into the Analysis: what the chain computed becomes solutions of
//! the analyses it is of. What is not at hand for the design as it is now is
//! computed first.

use crate::chain_results::ChainResults;
use crate::command::{Command, Cx, Flow, Request};
use crate::i18n::tr;
use crate::put::{put, Found, Why};
use crate::run::as_it_is;

pub struct IntoAnalysis;

/// Puts what the chains at hand have for the tasks `chain` on its way.
fn collect(cx: &mut Cx, chain: &[u64]) -> Found {
    let mut found = Found::default();
    let mut all = Vec::new();
    for named in &cx.graph.named {
        // The last run comes last; the newest results count.
        let own = cx.graph.chains.iter().rev().map(|c| &**c);
        let own: Vec<&ChainResults> = own.filter(|c| c.document == named.id()).collect();
        all.extend(put(named, &own, chain, &mut found));
    }
    cx.graph.put = all;
    found
}

/// Are the studies of all tasks `chain` at hand?
fn at_hand(cx: &Cx, chain: &[u64]) -> bool {
    let of = |key: &u64| {
        let mut all = cx.graph.chains.iter().flat_map(|c| &c.tasks);
        all.any(|t| t.0 == *key)
    };
    !chain.is_empty() && chain.iter().all(of)
}

fn said(found: &Found, cx: &Cx) -> String {
    let lang = cx.options.language;
    let mut out = tr(lang, "graph_put_into").replacen("{}", &found.into.join(", "), 1);
    for (name, why) in &found.left {
        out += &format!("; {name}: {}", tr(lang, why.key()));
    }
    out
}

impl Command for IntoAnalysis {
    fn id(&self) -> &'static str {
        "graph_put"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_put"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.design_loop().ok_or("err_graph_only")?;
        let last = cx.graph.runner.chain.clone();
        let mut found = Found::default();
        if at_hand(cx, &last) {
            found = collect(cx, &last);
        }
        let of_another = found.left.iter().any(|l| l.1 == Why::Other);
        if found.into.is_empty() || of_another {
            let chain = as_it_is(cx);
            let chain = chain.map_err(|why| {
                cx.graph.put.clear();
                cx.note = Some(("note_graph_refused", why));
                "err_graph_refused"
            })?;
            found = collect(cx, &chain);
        }
        if found.into.is_empty() {
            let why = found
                .left
                .first()
                .map_or("err_graph_put_none", |l| l.1.key());
            return Err(why);
        }
        cx.note = Some(("note_graph_put", said(&found, cx)));
        Ok(Flow::Finish)
    }
}
