// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of blocks and what a run came to, in words.

use crate::chain::condition::{self, ConditionRef, BETWEEN};
use crate::chain::study_block;
use crate::design_loop::{DesignLoop, NUMBER, OF, RESULT, STUDY, VALUE};
use crate::graph_source::Sources;
use crate::i18n::{tr, Lang};
use kangal_artisan::{Node, NodeId, PortRef, Value};
use kangal_loop::{is_only_within, End, Round, Trouble, SEARCH, VARIABLE};

/// What a block is called: the name the user gave it, what it stands for,
/// or its type.
pub fn block_name(graph: &DesignLoop, id: NodeId, sources: &Sources) -> String {
    let named = graph.graph.blocks.layout.names.get(&id);
    let node = graph.graph.graph().node(id);
    let of = |n: &Node| stands_for(n, sources).map(|(name, _)| name);
    let title = |n: &Node| {
        let def = crate::registry::registry()
            .graph_blocks()
            .registry()
            .get(&n.ty)?;
        Some(format!("{} {id}", def.title))
    };
    let own = named
        .cloned()
        .or_else(|| of(node?))
        .or_else(|| title(node?));
    own.unwrap_or_else(|| id.to_string())
}

/// What a variable or a result stands for in few words, and where: the
/// document, or the study.
pub fn stands_for(node: &Node, sources: &Sources) -> Option<(String, String)> {
    let option = |name: &str| node.options.get(name).map(Value::to_string);
    let label = match node.ty.as_str() {
        VARIABLE | VALUE => sources.label(&option(OF)?)?,
        RESULT => {
            let study = option(STUDY)?;
            let (named, own) = sources.study(&study)?;
            let id = option(NUMBER).unwrap_or_else(|| crate::blocks::USUAL.to_owned());
            let all = crate::blocks::offered(own);
            let name = all
                .iter()
                .find(|o| o.id == id)
                .map(|o| tr(Lang::En, o.name));
            let name = name.unwrap_or(&id);
            return Some((name.to_owned(), format!("{}\\{}", named.name(), own.name)));
        }
        condition::VALUE | condition::OVER_TIME => {
            let of = ConditionRef::parse(&option(condition::OF)?)?;
            let a = sources.named(&of.study.document)?;
            let name = condition::name(a.document.analysis()?, &of)?;
            let (study, name) = name.split_once(BETWEEN)?;
            return Some((name.to_owned(), format!("{}\\{study}", a.name())));
        }
        ty if study_block::is_study(ty) => {
            let (named, own) = sources.study(&option(STUDY)?)?;
            return Some((own.name.clone(), named.name().to_owned()));
        }
        _ => return None,
    };
    let (document, name) = label.split_once('\\')?;
    let all = sources.dimensions();
    let same = |other: &str| {
        let short = shortened(name);
        let others = all.iter().map(|d| d.name());
        others
            .filter(|o| {
                o.split_once('\\')
                    .is_some_and(|(_, o)| o != other && shortened(o) == short)
            })
            .count()
    };
    let name = match same(name) {
        0 => shortened(name),
        _ => name.to_owned(),
    };
    Some((name, document.to_owned()))
}

/// `Pad.1\FirstLimit\Length` as `Pad.1 Length`.
fn shortened(name: &str) -> String {
    match (name.split_once('\\'), name.rsplit_once('\\')) {
        (Some((first, _)), Some((_, last))) => format!("{first} {last}"),
        _ => name.to_owned(),
    }
}

/// `why`, with the block it is about.
pub fn trouble(t: &Trouble, graph: &DesignLoop, sources: &Sources) -> String {
    match t.node {
        Some(id) => format!("{}: {}", block_name(graph, id, sources), t.why),
        None => t.why.clone(),
    }
}

/// A refusal of the graph, which names variables by their number.
pub(crate) fn with_names(why: &str, graph: &DesignLoop, sources: &Sources) -> String {
    let mut out = why.to_owned();
    for n in graph
        .graph
        .graph()
        .nodes
        .iter()
        .filter(|n| n.ty == VARIABLE)
    {
        let short = format!("variable {}:", n.id);
        out = out.replace(&short, &format!("{}:", block_name(graph, n.id, sources)));
    }
    out
}

/// Is a requirement of `graph` kept in `round` only by its tolerance?
fn is_any_within(graph: &DesignLoop, round: &Round) -> bool {
    let mut nodes = graph.graph.graph().nodes.iter();
    nodes.any(|n| is_only_within(n, round))
}

/// What is said of requirement `n` when it is `kept` in `round`, or not: one
/// that is just missed never reads as one that holds.
pub(crate) fn kept(n: &Node, round: &Round, kept: bool, lang: Lang) -> String {
    let key = match kept {
        false => "graph_broken",
        true if is_only_within(n, round) => "graph_kept_within",
        true => "graph_kept",
    };
    let within = n.options.get("tolerance").and_then(Value::as_number);
    let within = format!("{}", within.unwrap_or(0.0));
    tr(lang, key).replacen("{}", &within, 1)
}

/// `Design 3`.
pub(crate) fn design(lang: Lang, number: usize) -> String {
    tr(lang, "graph_design_n").replacen("{}", &number.to_string(), 1)
}

/// `Design 3, 2 of 5: Fatigue.1`: block `at` (from 0) of the `of` of a
/// chain.
pub(crate) fn works(lang: Lang, number: usize, [at, of]: [usize; 2], block: &str) -> String {
    if of <= 1 {
        return format!("{}: {block}", design(lang, number));
    }
    let mut out = tr(lang, "graph_works").to_owned();
    for part in [
        &design(lang, number),
        &(at + 1).to_string(),
        &of.to_string(),
        block,
    ] {
        out = out.replacen("{}", part, 1);
    }
    out
}

/// How the rounds of `graph` ended; empty before they ran.
pub fn ended(graph: &DesignLoop, sources: &Sources, lang: Lang) -> String {
    let mut out = end_of(graph, sources, lang);
    let h = &graph.history;
    let mut nodes = graph.graph.graph().nodes.iter();
    let is_search = nodes.any(|n| n.ty == SEARCH);
    let is_over = matches!(h.end, Some(End::Searched | End::Most | End::Stopped));
    let mut say = |key: &str, count: usize| {
        if count > 0 {
            out.push(' ');
            out += &tr(lang, key).replacen("{}", &count.to_string(), 1);
        }
    };
    if is_search && is_over {
        let count = |is: fn(&Round) -> bool| h.series().iter().filter(|r| is(r)).count();
        say("graph_end_not_computed", count(Round::is_not_computed));
        say("graph_end_open", count(Round::is_open));
        if let Some(more) = on_finer(graph, sources, lang) {
            out.push(' ');
            out += &more;
        }
    }
    out
}

/// How much the results of the best design move on a finer mesh, a line
/// each: the block, the usual value and the finer one.
pub(crate) fn moved(graph: &DesignLoop) -> Vec<(NodeId, f64, f64)> {
    let h = &graph.history;
    let best = h.best.as_ref();
    let usual = best.and_then(|b| h.series().get(*b.rounds.first()?));
    let Some((usual, finer)) = usual.zip(best.and_then(|b| b.finer.as_ref())) else {
        return Vec::new();
    };
    let nodes = graph.graph.graph().nodes.iter();
    let own = nodes.filter(|n| n.ty == RESULT).filter_map(|n| {
        let port = PortRef::new(n.id, "value");
        Some((n.id, usual.number(&port)?, finer.number(&port)?))
    });
    own.collect()
}

/// By how much of itself a value moved.
fn share(from: f64, to: f64) -> f64 {
    match from == to {
        true => 0.0,
        false => (to - from).abs() / from.abs().max(f64::MIN_POSITIVE),
    }
}

/// What a finer mesh says of the best design; none when none was tried.
fn on_finer(graph: &DesignLoop, sources: &Sources, lang: Lang) -> Option<String> {
    let finer = graph.history.best.as_ref()?.finer.as_ref()?;
    let key = match finer.holds {
        Some(true) if is_any_within(graph, finer) => "graph_finer_within",
        Some(true) => "graph_finer_holds",
        Some(false) => "graph_finer_broken",
        None => {
            let why = finer.troubles.first();
            let why = why.map_or_else(String::new, |t| trouble(t, graph, sources));
            return Some(tr(lang, "graph_finer_not").replacen("{}", &why, 1));
        }
    };
    let moved = moved(graph).into_iter();
    let most = moved
        .map(|(id, a, b)| (id, share(a, b)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let mut out = tr(lang, key).to_owned();
    if let Some((id, share)) = most {
        let more = tr(lang, "graph_finer_moved");
        let more = more.replacen("{}", &format!("{:.1}", 100.0 * share), 1);
        out.push(' ');
        out += &more.replacen("{}", &block_name(graph, id, sources), 1);
    }
    Some(out)
}

fn end_of(graph: &DesignLoop, sources: &Sources, lang: Lang) -> String {
    let h = &graph.history;
    let Some(end) = &h.end else {
        return String::new();
    };
    let count = h.series().len().to_string();
    let say = |key: &str| tr(lang, key).replacen("{}", &count, 1);
    match end {
        End::Once => say("graph_end_once"),
        End::Holds => {
            let last = h.rounds.last();
            match last.is_some_and(|r| is_any_within(graph, r)) {
                true => say("graph_end_holds_within"),
                false => say("graph_end_holds"),
            }
        }
        End::Settled { holds: Some(false) } => say("graph_end_settled_broken"),
        End::Settled { .. } => say("graph_end_settled"),
        End::Circles { .. } => say("graph_end_circles"),
        End::Searched | End::Most if h.best.is_some() => {
            let found = h.best.as_ref().is_some_and(|b| b.allowed);
            let finer = h.best.as_ref().and_then(|b| b.finer.as_ref());
            if finer.is_some_and(|r| r.holds == Some(false)) {
                return say("graph_end_found_coarse");
            }
            match (found, end) {
                (true, End::Searched) => say("graph_end_found"),
                (true, _) => say("graph_end_found_most"),
                (false, _) => say("graph_end_not_found"),
            }
        }
        End::Searched | End::Most => say("graph_end_most"),
        End::Failed(why) => format!(
            "{} {}",
            say("graph_end_failed"),
            trouble(why, graph, sources)
        ),
        End::Stopped => say("graph_end_stopped"),
    }
}
