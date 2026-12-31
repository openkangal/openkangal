// SPDX-License-Identifier: AGPL-3.0-or-later
//! The study map for agents (docs/design/study-map.md): the same cards,
//! wires and edits as in the window.

use super::*;
use crate::state::step_key;
use kangal_core::analysis::{Base, ItemId, Shared};
use kangal_core::study_map::layout::{arrangement, card_size, source_size};
use kangal_core::study_map::{step_for, Card, MapEdit, Source, SourceCard, Step, StepState, Wire};

pub(super) const TOOLS: &[&str] = &["study_map", "study_map_edit"];

pub(super) fn definitions() -> Vec<Value> {
    vec![
        tool(
            "study_map",
            "The studies of the analysis in front as cards: each with its steps in the order of work, how far \
             each step is (missing, waiting, ready, out_of_date, failed, done, later), what is missing in words, its \
             open inputs, its key figures when it is computed. Then sources: what there is to compute on (geometry, \
             materials, meshes), each with the studies it is connected to, and source_cards, those put on the map; \
             and wires: the results that go from one study into another; back tells one that comes back into a study it \
             was made with, so that both are computed again and again until they agree. An analysis may have no study yet. With \
             kinds also every kind of study to add, by family, with the question it answers.",
            schema(
                json!({"kinds": {"type": "boolean", "description": "List the kinds of study too"}}),
                &[],
            ),
        ),
        tool(
            "study_map_edit",
            "One edit of the study map, one undo step; what cannot be done says why. 'edit' is: add (kind; the new \
             study has open inputs, which the reply lists, unless after names the study it goes on from, whose \
             results, mesh and supports it takes), connect (source, to: the study is computed on it; source is one \
             named by study_map such as geometry, material or mesh:1, or all: what there is only one of), \
             disconnect (to, what: geometry, material or mesh; the input is open then), own (to, what: a copy of the \
             mesh or material for this study alone), join (from, to, what: the result as study_map's wires name it, \
             or geometry, material or mesh: the same as the other study has; the temperature of a Steady Heat study \
             that is made with study to comes back into it, and its settings then tell when both agree), part (the same: cuts it), place (source: \
             a source card on the map), remove (study), open (study: the commands work on it and the window shows \
             it), show (the map comes to the front). These open the dialog a card opens, for set_field and ok: settings \
             (study: its name, settings and links), step (study, step: what that step is done with, such as mesh or \
             supports), edit_source (source: one of them). compute (study; without one all that can be) computes \
             it with what goes into it; what cannot be computed leaves the dialog open, which says why. move \
             (study, or card: the id of a source card; at) puts a card on the canvas, arrange lays all of them out \
             by their links; study_map tells at and size of the cards. Supports and loads beyond the first are \
             commands: open the study, then run_command.",
            schema(
                json!({
                    "edit": {"type": "string", "enum": ["add", "connect", "disconnect", "own", "join", "part", "place", "remove", "open", "show", "settings", "step", "edit_source", "compute", "move", "arrange"]},
                    "kind": {"type": "string", "description": "Kind of study, as study_map lists them"},
                    "after": {"type": ["string", "integer"], "description": "Name or id of a study"},
                    "from": {"type": ["string", "integer"], "description": "Name or id of a study"},
                    "to": {"type": ["string", "integer"], "description": "Name or id of a study"},
                    "study": {"type": ["string", "integer"], "description": "Name or id of a study"},
                    "what": {"type": "string", "description": "What a wire stands for"},
                    "step": {"type": "string", "description": "A step, as study_map names it"},
                    "card": {"type": "integer", "description": "move: the id of a source card"},
                    "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "move: the upper left corner [x, y] in units of the map, y down"},
                    "source": {"type": "string", "description": "What a study is computed on, as study_map names it, or all"},
                }),
                &["edit"],
            ),
        ),
    ]
}

fn state_key(state: StepState) -> &'static str {
    match state {
        StepState::Missing => "missing",
        StepState::Waiting => "waiting",
        StepState::Ready => "ready",
        StepState::OutOfDate => "out_of_date",
        StepState::Failed => "failed",
        StepState::Done => "done",
        StepState::Later => "later",
    }
}

/// The name of a source in replies and arguments: `geometry`, `material`
/// (those of the parts), `material:7`, `mesh:1`.
fn source_key(base: Base) -> String {
    let what = step_key(step_for(base.what()));
    match base {
        Base::Geometry | Base::Material(None) => what.to_owned(),
        Base::Material(Some(id)) | Base::Mesh(id) => format!("{what}:{id}"),
    }
}

fn source_json(s: &Source) -> Value {
    json!({"source": source_key(s.base), "text": s.text, "studies": s.studies})
}

fn source_card_json(c: &SourceCard) -> Value {
    json!({"id": c.id, "at": c.place, "size": source_size(c.rows.len()), "rows": c.rows.iter().map(source_json).collect::<Vec<_>>()})
}

fn open_keys(s: &Session, study: ItemId) -> Vec<&'static str> {
    s.open_inputs(study).into_iter().map(step_key).collect()
}

fn card_json(s: &Session, c: &Card) -> Value {
    let steps = c.steps.iter().map(|row| {
        json!({
            "step": step_key(row.step),
            "text": row.text,
            "state": state_key(row.state),
            "note": row.note,
        })
    });
    json!({
        "id": c.id,
        "name": c.name,
        "kind": c.icon,
        "current": c.current,
        "steps": steps.collect::<Vec<_>>(),
        "missing": c.reason.as_ref().map(|r| &r.1),
        "open_inputs": open_keys(s, c.id),
        "computable": c.computable,
        "figures": c.figures,
        "at": c.place,
        "size": card_size(c),
    })
}

fn wire_json(w: &Wire) -> Value {
    json!({"from": w.from, "to": w.to, "what": w.what, "name": w.name, "ready": w.ready, "back": w.back})
}

fn read(s: &Session, args: &Args) -> Result<Value, String> {
    if !s.is_analysis() {
        return Err("the document in front is no analysis".into());
    }
    let map = s.study_map();
    // Each source once, with its studies from all cards.
    let used = |base: Base| {
        let rows = map.sources.iter().flat_map(|c| &c.rows);
        let studies = rows.filter(|r| r.base == base).flat_map(|r| &r.studies);
        studies.copied().collect::<Vec<ItemId>>()
    };
    let sources = s.map_sources().into_iter().map(|row| {
        let studies = used(row.base);
        source_json(&Source { studies, ..row })
    });
    let placed = map.sources.iter().filter(|c| c.id.is_some());
    let mut out = json!({
        "in_front": s.shows_study_map(),
        "studies": map.cards.iter().map(|c| card_json(s, c)).collect::<Vec<_>>(),
        "sources": sources.collect::<Vec<_>>(),
        "source_cards": placed.map(source_card_json).collect::<Vec<_>>(),
        "wires": map.wires.iter().map(wire_json).collect::<Vec<_>>(),
    });
    if args.get("kinds").and_then(Value::as_bool) == Some(true) {
        let kinds = s.study_kinds().into_iter().map(|k| {
            let family = tr(s.lang, k.family.key()).to_lowercase();
            json!({"kind": k.icon, "name": k.name, "family": family, "question": k.question})
        });
        out["kinds"] = kinds.collect();
    }
    Ok(out)
}

/// The study argument `name` names, if it is given.
fn opt_study(s: &Session, args: &Args, name: &str) -> Result<Option<ItemId>, String> {
    let Some(value) = args.get(name).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let cards = s.study_map().cards;
    let is_it = |c: &&Card| match value {
        Value::Number(n) => n.as_u64() == Some(c.id),
        Value::String(text) => *text == c.name,
        _ => false,
    };
    let found = cards.iter().find(is_it).map(|c| Some(c.id));
    found.ok_or_else(|| {
        let names: Vec<&str> = cards.iter().map(|c| c.name.as_str()).collect();
        match names.is_empty() {
            true => format!("'{name}': no such study; the analysis has none yet"),
            false => format!("'{name}': no such study; there are {}", names.join(", ")),
        }
    })
}

fn study(s: &Session, args: &Args, name: &str) -> Result<ItemId, String> {
    opt_study(s, args, name)?.ok_or_else(|| format!("'{name}' must name a study"))
}

/// What a study is computed on, by its name.
fn shared(what: &str) -> Option<Shared> {
    let mut all = Shared::ALL.into_iter();
    all.find(|w| step_key(step_for(*w)) == what)
}

/// The input that argument `what` names.
fn input(args: &Args) -> Result<Shared, String> {
    let what = string(args, "what")?;
    shared(what).ok_or_else(|| format!("'{what}' is no input; there are geometry, material, mesh"))
}

/// The sources that argument `source` names; `all`: what there is one of.
fn sources(s: &Session, args: &Args) -> Result<Vec<Base>, String> {
    let name = string(args, "source")?;
    let all: Vec<Base> = s.map_sources().iter().map(|s| s.base).collect();
    if name == "all" {
        let alone = |b: &Base| all.iter().filter(|o| o.what() == b.what()).count() == 1;
        return Ok(all.iter().copied().filter(alone).collect());
    }
    let found = all.iter().find(|b| source_key(**b) == name);
    found.map(|b| vec![*b]).ok_or_else(|| {
        let names: Vec<String> = all.iter().map(|b| source_key(*b)).collect();
        format!("no source '{name}'; there are {}", names.join(", "))
    })
}

/// The edit that leads `what` of study `from` to study `to`, or cuts it.
fn between(s: &Session, args: &Args, joins: bool) -> Result<MapEdit, String> {
    let (from, to) = (study(s, args, "from")?, study(s, args, "to")?);
    let what = string(args, "what")?;
    let analysis = s.cx.doc.analysis().ok_or("no analysis")?;
    if let Some(shared) = shared(what) {
        if !joins {
            return Ok(MapEdit::Disconnect(vec![(shared, to)]));
        }
        let base = analysis.study(from).and_then(|s| s.base(shared));
        let base = base.ok_or_else(|| tr(s.lang, "err_ana_join_open").to_owned())?;
        let (bases, card) = (vec![base], None);
        return Ok(MapEdit::Connect { bases, card, to });
    }
    let taker = analysis.study(to).ok_or("no such study")?;
    let feeds = taker.kind.about().feeds;
    let found = feeds.iter().find(|f| f.what == what);
    let what = found.map(|f| f.what).ok_or_else(|| {
        let names: Vec<&str> = feeds.iter().map(|f| f.what).collect();
        format!(
            "'{}' takes no '{what}'; it takes: geometry, material, mesh, {}",
            taker.name,
            names.join(", ")
        )
    })?;
    Ok(match joins {
        true => MapEdit::Join { from, to, what },
        false => MapEdit::Part { from, to, what },
    })
}

/// The edit in the arguments; `None`: only the page changes.
fn read_edit(s: &mut Workspace, args: &Args) -> Result<Option<MapEdit>, String> {
    Ok(Some(match string(args, "edit")? {
        "add" => {
            let name = string(args, "kind")?;
            let kinds = s.study_kinds();
            let kind = kinds.iter().find(|k| k.icon == name);
            let kind = kind.ok_or_else(|| {
                let all: Vec<&str> = kinds.iter().map(|k| k.icon).collect();
                format!("no kind '{name}'; there are {}", all.join(", "))
            })?;
            MapEdit::Add {
                kind: kind.kind,
                after: opt_study(s, args, "after")?,
                at: None,
            }
        }
        edit @ ("join" | "part") => between(s, args, edit == "join")?,
        "connect" => MapEdit::Connect {
            bases: sources(s, args)?,
            card: None,
            to: study(s, args, "to")?,
        },
        "disconnect" => MapEdit::Disconnect(vec![(input(args)?, study(s, args, "to")?)]),
        "own" => MapEdit::Own {
            what: input(args)?,
            to: study(s, args, "to")?,
        },
        "place" => {
            let rows = sources(s, args)?;
            let below = s.study_map().sources.len();
            // One under the other, left of where the studies begin.
            let at = [-320.0, 200.0 * below as f64];
            MapEdit::Place { rows, at }
        }
        "remove" => MapEdit::Remove(study(s, args, "study")?),
        "move" => MapEdit::Move(vec![(moved(s, args)?, place(args)?)]),
        "arrange" => arrangement(&s.study_map()),
        other => return open(s, args, other).map(|()| None),
    }))
}

/// The study or the source card that is moved.
fn moved(s: &Session, args: &Args) -> Result<ItemId, String> {
    if let Some(id) = opt_study(s, args, "study")? {
        return Ok(id);
    }
    let card = args.get("card").and_then(Value::as_u64);
    let sources = s.study_map().sources;
    let found = card.filter(|id| sources.iter().any(|c| c.id == Some(*id)));
    found.ok_or_else(|| "'study' names a study, or 'card' one of source_cards by its id".into())
}

fn place(args: &Args) -> Result<[f64; 2], String> {
    let at = args.get("at").and_then(Value::as_array);
    let at = at.map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<_>>());
    let at = at.and_then(|a| <[f64; 2]>::try_from(a).ok());
    at.ok_or_else(|| "'at' is [x, y]".into())
}

/// Brings a page or a dialog to the front, or computes.
fn open(s: &mut Workspace, args: &Args, what: &str) -> Result<(), String> {
    let opened = match what {
        "show" => {
            s.show_study_map();
            true
        }
        "open" => {
            let id = study(s, args, "study")?;
            s.open_study(id)
        }
        "settings" => {
            let id = study(s, args, "study")?;
            s.edit_study(id)
        }
        "step" => {
            let id = study(s, args, "study")?;
            let step = step(s, id, string(args, "step")?)?;
            s.open_step(id, step)
        }
        "edit_source" => return edit_source(s, args),
        "compute" => {
            let id = opt_study(s, args, "study")?;
            return compute(s, id);
        }
        other => return Err(format!("no edit '{other}'")),
    };
    match opened {
        true => Ok(()),
        false => Err(format!("'{what}' cannot be done now")),
    }
}

/// The step `name` of study `id`; not every study has all.
fn step(s: &Session, id: ItemId, name: &str) -> Result<Step, String> {
    let cards = s.study_map().cards;
    let steps = cards.iter().filter(|c| c.id == id).flat_map(|c| &c.steps);
    let steps: Vec<Step> = steps.map(|row| row.step).collect();
    let found = steps.iter().find(|step| step_key(**step) == name);
    found.copied().ok_or_else(|| {
        let names: Vec<&str> = steps.iter().map(|step| step_key(*step)).collect();
        format!(
            "the study has no step '{name}'; it has {}",
            names.join(", ")
        )
    })
}

fn edit_source(s: &mut Workspace, args: &Args) -> Result<(), String> {
    let named = sources(s, args)?;
    let [base] = named[..] else {
        return Err("'source' names one source, as study_map lists them".into());
    };
    match s.open_source(base) {
        true => Ok(()),
        false => Err(tr(s.lang, "map_source_unused").to_owned()),
    }
}

/// Computes at once, as the button on a card does; what cannot be computed
/// leaves the dialog open, which says why.
fn compute(s: &mut Workspace, id: Option<ItemId>) -> Result<(), String> {
    if !s.compute_studies(id) {
        return Err(state::refusal(s, "ana_compute"));
    }
    if let Some(Err(why)) = s.ok_ready() {
        return Err(tr(s.lang, why).to_owned());
    }
    s.ok();
    match s.error {
        // With why each study failed, as a dialog refuses.
        Some(why) => Err(state::refused_text(s, why)),
        None => Ok(()),
    }
}

fn edit(s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    if !s.is_analysis() {
        return Err("the document in front is no analysis".into());
    }
    let Some(edit) = read_edit(s, args)? else {
        return Ok(Vec::new());
    };
    let made = s
        .map_edit(&edit)
        .map_err(|why| tr(s.lang, why).to_owned())?;
    let named = made.and_then(|id| {
        let card = s.study_map().cards.into_iter().find(|c| c.id == id)?;
        let open = open_keys(s, id).join(", ");
        Some(match open.is_empty() {
            true => format!("made '{}' (study {id})", card.name),
            false => format!("made '{}' (study {id}); open inputs: {open}", card.name),
        })
    });
    Ok(named.into_iter().collect())
}

pub(super) fn call(h: &mut Handler, s: &mut Workspace, name: &str, args: &Args) -> Option<Reply> {
    match name {
        "study_map_edit" => Some(mutate(h, s, |_, s| edit(s, args))),
        "study_map" => Some(match read(s, args) {
            Ok(v) => Reply::ok(v.to_string()),
            Err(why) => Reply::error(why),
        }),
        _ => None,
    }
}
