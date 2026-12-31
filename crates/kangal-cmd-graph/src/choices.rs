// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a setting of a block can be set to, from the documents of the graph.

use crate::analysis::Study;
use crate::artisan_report::Choice;
use crate::blocks::offered;
use crate::chain::{condition, study_block};
use crate::design_loop::{StudyRef, NUMBER, OF, RESULT, STUDY, VALUE};
use crate::graph_source::{Named, Sources};
use crate::i18n::{tr, Lang};
use crate::session::Session;
use kangal_artisan::{Node, Value};
use kangal_loop::VARIABLE;

/// The choices for `option` of `node`; none: it is typed.
pub fn choices(session: &Session, node: &Node, option: &str) -> Vec<Choice> {
    of(&session.cx.graph, session.lang, node, option)
}

/// The same from the documents alone.
pub(crate) fn of(sources: &Sources, lang: Lang, node: &Node, option: &str) -> Vec<Choice> {
    match (node.ty.as_str(), option) {
        (VARIABLE | VALUE, OF) => {
            let all = match node.ty == VALUE {
                true => sources.values(),
                false => sources.dimensions(),
            };
            let choice = |d: &crate::graph_source::Dimension| Choice {
                value: d.key(),
                name: d.name(),
            };
            all.iter().map(choice).collect()
        }
        (condition::VALUE | condition::OVER_TIME, condition::OF) => {
            let over_time = node.ty == condition::OVER_TIME;
            let all = sources.named.iter();
            let studies = all.flat_map(|n| n.studies().iter().map(move |s| (n, s)));
            let of = |(n, s): (&Named, &Study)| {
                let place = format!("{}\\{}", n.name(), s.name);
                let all = condition::offered(n.id(), s, over_time).into_iter();
                all.map(move |o| Choice {
                    value: o.of.to_string(),
                    name: format!("{place}: {}", o.name),
                })
            };
            studies.flat_map(of).collect()
        }
        (ty, STUDY) if ty == RESULT || study_block::is_study(ty) => {
            let all = sources.named.iter();
            let studies = all.flat_map(|n| n.studies().iter().map(move |s| (n, s)));
            let studies = studies.filter(|(_, s)| ty == RESULT || study_block::fits(ty, s));
            let choice = |(n, s): (&Named, &Study)| Choice {
                value: StudyRef {
                    document: n.id().to_owned(),
                    study: s.id,
                }
                .to_string(),
                name: format!("{}\\{}", n.name(), s.name),
            };
            studies.map(choice).collect()
        }
        (RESULT, NUMBER) => {
            let of = node.options.get(STUDY).map(Value::to_string);
            let study = of.and_then(|of| Some(sources.study(&of)?.1));
            let choice = |n: crate::blocks::Offered| Choice {
                value: n.id.to_owned(),
                name: tr(lang, n.name).to_owned(),
            };
            study.map_or_else(Vec::new, |s| offered(s).into_iter().map(choice).collect())
        }
        _ => crate::session_catalogue::item_choices(node, option),
    }
}
