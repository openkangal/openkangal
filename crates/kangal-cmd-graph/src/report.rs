// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the blocks of the open graph hold, for the canvas and for agents:
//! the values of the round shown, what went wrong in it, and what changed
//! since it was run.

use crate::artisan_report::{
    listing, short_value, GraphReport, NodeReport, PortPreview, RoundsReport, PREVIEW_VALUES,
    VIEWER_LINES,
};
use crate::blocks::is_sum_as_drawn;
use crate::chain::{condition, study_block};
use crate::course::COURSE;
use crate::design_loop::{DesignLoop, OF, RESULT, STUDY, VALUE};
use crate::designs::Setting;
use crate::documents::Documents;
use crate::i18n::tr;
use crate::registry::registry;
use crate::session::Session;
use crate::way_round::way_round;
use crate::words::{self, stands_for};
use kangal_artisan::{Node, NodeId, NodeState, PortRef, Value};
use kangal_loop::{Best, Round, Stamps, REQUIREMENT, SEARCH, VARIABLE};
use std::collections::BTreeSet;

/// The setting of a search with the most designs it may try.
const MOST: &str = "most";

struct Seen<'a> {
    own: &'a DesignLoop,
    session: &'a Session,
    setting: Setting<'a>,
    /// The rounds that led to the one shown, with it.
    course: &'a [Round],
    round: Option<&'a Round>,
    /// The round shown is the last one, whose values are all at hand.
    is_last: bool,
    out_of_date: BTreeSet<NodeId>,
}

pub fn report(session: &Session) -> GraphReport {
    let Some(own) = session.cx.doc.design_loop() else {
        return GraphReport::default();
    };
    let rounds = &own.history.rounds;
    let last = rounds.len().checked_sub(1);
    let best = own.history.best.as_ref();
    let found = best.and_then(|b| Some(own.history.first + b.rounds.first()?));
    // After a search the best design is what it was run for, not the last.
    let usual = found.filter(|i| *i < rounds.len()).or(last);
    let shown = session
        .cx
        .graph
        .shown
        .filter(|i| *i < rounds.len())
        .or(usual);
    let blocks = registry().graph_blocks();
    let now = || {
        let world = Documents::of(
            own,
            &session.cx.graph,
            &session.cx.options,
            &session.cx.library,
        );
        Stamps::of(&own.graph, blocks, &world)
    };
    let format = session.cx.options.reading_format();
    // A round run by hand stands alone.
    let begin = |i: usize| {
        if i < own.history.first {
            i
        } else {
            own.history.first
        }
    };
    let seen = Seen {
        own,
        session,
        setting: Setting {
            graph: own,
            sources: &session.cx.graph,
            lang: session.lang,
            format: &format,
        },
        course: shown.map_or(&[][..], |i| &rounds[begin(i)..=i]),
        round: shown.map(|i| &rounds[i]),
        is_last: shown == last,
        out_of_date: shown.map_or_else(BTreeSet::new, |_| own.history.stamps.out_of_date(&now())),
    };
    GraphReport {
        nodes: own
            .graph
            .graph()
            .nodes
            .iter()
            .map(|n| seen.node(n))
            .collect(),
        cancelled: false,
        rounds: shown.map(|i| RoundsReport {
            ended: words::ended(own, &session.cx.graph, session.lang),
            holds: seen
                .holds()
                .map(|h| h && !is_broken_on_finer(best, found == Some(i))),
            shown: i + 1,
            count: rounds.len(),
            best: best.filter(|_| found == Some(i)).map(|b| b.allowed),
        }),
        way_round: way_round(own, &session.cx.graph),
    }
}

/// Does the design shown, when it `is_best`, break a limit on a finer mesh?
fn is_broken_on_finer(best: Option<&Best>, is_best: bool) -> bool {
    let finer = best.filter(|_| is_best).and_then(|b| b.finer.as_ref());
    finer.is_some_and(|r| r.holds == Some(false))
}

impl Seen<'_> {
    fn node(&self, n: &Node) -> NodeReport {
        let def = registry().graph_blocks().registry().of(n);
        let outputs = def.as_ref().map_or(&[][..], |d| &d.outputs).iter();
        let title = || def.as_ref().map(|d| d.title.to_owned());
        let sources = &self.session.cx.graph;
        let mut place = stands_for(n, sources).map(|(_, place)| place);
        if is_sum_as_drawn(n, sources) {
            let more = tr(self.session.lang, "graph_as_drawn");
            place = place.map(|p| more.replacen("{}", &p, 1));
        }
        let too_few = self.too_few(n);
        let label = self.setting.label(n);
        let has_label = label.is_some();
        NodeReport {
            node: n.id,
            state: self.lost(n).or(too_few).unwrap_or_else(|| self.state(n.id)),
            outputs: outputs.map(|p| self.port(n, p.name)).collect(),
            cached: false,
            millis: None,
            took: None,
            listing: self.listing(n),
            label,
            caption: place.or_else(title).filter(|_| has_label),
            course: self.course(n),
            typed: self.typed(n),
            hints: self.hints(n),
        }
    }

    /// The fewest designs the search `n` can be allowed, in words, and what
    /// it is allowed.
    fn least(&self, n: &Node) -> Option<(String, bool)> {
        if n.ty != SEARCH {
            return None;
        }
        let blocks = registry().graph_blocks();
        let least = kangal_loop::least_designs(&self.own.graph, blocks)?;
        let count = kangal_loop::searched(&self.own.graph, blocks).len();
        let text = tr(self.session.lang, "graph_least_designs");
        let text = text.replacen("{}", &least.to_string(), 1);
        let def = blocks.registry().get(&n.ty)?;
        let usual = def.options.iter().find(|o| o.name == MOST);
        let most = n.options.get(MOST).or(usual.map(|o| &o.default));
        let most = most.and_then(Value::as_number);
        let is_less = most.is_some_and(|m| m < least as f64);
        Some((text.replacen("{}", &count.to_string(), 1), is_less))
    }

    /// The search `n` is allowed fewer designs than it needs to begin.
    fn too_few(&self, n: &Node) -> Option<NodeState> {
        let (text, is_less) = self.least(n)?;
        is_less.then(|| NodeState::Warning(vec![text]))
    }

    fn hints(&self, n: &Node) -> Vec<(String, String)> {
        let least = self.least(n).into_iter();
        least.map(|(text, _)| (MOST.to_owned(), text)).collect()
    }

    /// What `n` names is not there.
    fn lost(&self, n: &Node) -> Option<NodeState> {
        let sources = &self.session.cx.graph;
        let option = |name: &str| n.options.get(name).map(Value::to_string);
        let (of, known) = match n.ty.as_str() {
            VARIABLE | VALUE => option(OF).map(|of| (of.clone(), sources.dimension(&of).is_some())),
            ty if ty == RESULT || study_block::is_study(ty) => {
                option(STUDY).map(|of| (of.clone(), sources.study(&of).is_some()))
            }
            condition::VALUE | condition::OVER_TIME => {
                option(condition::OF).map(|of| (of, stands_for(n, sources).is_some()))
            }
            _ => None,
        }?;
        if known || of.is_empty() {
            return None;
        }
        let why = match sources.not_open(self.session.cx.doc.shown_links()) {
            Some(link) => format!("{} is not open", link.name),
            None => "what it names is no longer in the open documents".to_owned(),
        };
        Some(NodeState::Error(why))
    }

    fn state(&self, id: NodeId) -> NodeState {
        let Some(round) = self.round else {
            return NodeState::Ok;
        };
        if self.out_of_date.contains(&id) {
            return NodeState::Stale;
        }
        let own = round.troubles.iter().find(|t| t.node == Some(id));
        own.map_or(NodeState::Ok, |t| NodeState::Error(t.why.clone()))
    }

    /// Do all requirements hold in the round shown? None: there are none,
    /// or one is not known.
    fn holds(&self) -> Option<bool> {
        let round = self.round?;
        let nodes = self.own.graph.graph().nodes.iter();
        let mut own = nodes.filter(|n| n.ty == REQUIREMENT).peekable();
        own.peek()?;
        let kept = own.map(|n| match round.value(&PortRef::new(n.id, "kept")) {
            Some([Value::Bool(b)]) => Some(*b),
            _ => None,
        });
        let kept: Option<Vec<bool>> = kept.collect();
        kept.map(|all| all.into_iter().all(|k| k))
    }

    fn port(&self, n: &Node, name: &str) -> PortPreview {
        let port = PortRef::new(n.id, name);
        let kept = self.round.and_then(|r| r.value(&port)).unwrap_or_default();
        PortPreview {
            port: name.to_owned(),
            count: kept.len(),
            branches: usize::from(!kept.is_empty()),
            first: first(kept),
            shown: self.shown(n, name, kept),
        }
    }

    /// A value as it stands beside its port.
    fn shown(&self, n: &Node, port: &str, values: &[Value]) -> Option<String> {
        let lang = self.session.lang;
        match values {
            [] => None,
            [Value::Bool(b)] if n.ty == REQUIREMENT => Some(words::kept(n, self.round?, *b, lang)),
            [one] => Some(match one.as_number() {
                Some(v) if n.ty == REQUIREMENT && port == "use" => format!("{:.0} %", 100.0 * v),
                Some(v) if !matches!(one, Value::Bool(_)) => self.setting.text(n, port, v),
                _ => short_value(one),
            }),
            more => Some(tr(lang, "graph_many").replacen("{}", &more.len().to_string(), 1)),
        }
    }

    /// How the value of a variable or a result went: `5 → 7.44 mm`.
    fn course(&self, n: &Node) -> Option<String> {
        let by_name = crate::designs::is_choice(n);
        let has_course = by_name || matches!(n.ty.as_str(), VARIABLE | RESULT | VALUE);
        if !has_course || self.course.len() < 2 {
            return None;
        }
        let from = self.course.len().saturating_sub(COURSE);
        let port = PortRef::new(n.id, "value");
        let value = |r: &Round| match n.ty.as_str() {
            VARIABLE => r.design.iter().find(|d| d.0 == n.id).map(|d| d.1),
            _ => r.number(&port),
        };
        let number = |v: f64| self.setting.number(n, v);
        let first = |r: &Round| {
            let all = r.value(&port)?;
            let first = all.first()?;
            let as_number = first
                .as_number()
                .filter(|_| !matches!(first, Value::Bool(_)));
            Some((
                as_number.map_or_else(|| short_value(first), number),
                all.len(),
            ))
        };
        let said = |r: &Round| match by_name {
            true => crate::designs::chosen(n.id, r).map(|name| (name, 1)),
            false => value(r).map(|v| (number(v), 1)).or_else(|| first(r)),
        };
        let all: Vec<_> = self.course[from..].iter().map(said).collect();
        let first_of = tr(self.session.lang, "graph_first_of");
        crate::course::line(&all, from > 0, first_of)
    }

    /// The values typed into inputs that no wire leads to.
    fn typed(&self, n: &Node) -> Vec<(String, String)> {
        let graph = &self.own.graph;
        let is_free = |port: &str| {
            let to = PortRef::new(n.id, port);
            graph.feedback_into(&to).is_none() && graph.graph().wires.iter().all(|w| w.to != to)
        };
        let own = n.constants.iter().filter(|(port, _)| is_free(port));
        own.filter_map(|(port, values)| match values.as_slice() {
            [one] => {
                let number = one.as_number().filter(|_| !matches!(one, Value::Bool(_)));
                let text = number.map(|v| self.setting.text(n, port, v));
                Some((port.clone(), text.unwrap_or_else(|| short_value(one))))
            }
            _ => None,
        })
        .collect()
    }

    /// A value viewer's lines.
    fn listing(&self, n: &Node) -> Vec<String> {
        if n.ty != kangal_artisan::nodes::VIEWER {
            return Vec::new();
        }
        let whole = self.session.cx.graph.seen().nodes.get(&n.id);
        if let Some(tree) = whole
            .filter(|_| self.is_last)
            .and_then(|r| r.output("data"))
        {
            return listing(tree, VIEWER_LINES);
        }
        let kept = self
            .round
            .and_then(|r| r.value(&PortRef::new(n.id, "data")));
        kept.unwrap_or_default().iter().map(short_value).collect()
    }
}

fn first(values: &[Value]) -> Vec<String> {
    values
        .iter()
        .take(PREVIEW_VALUES)
        .map(short_value)
        .collect()
}
