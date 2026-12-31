// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way through: open, change, compute, write. Each step is one the window
//! and the agent interface have too.

use crate::arguments::Order;
use crate::code;
use crate::told::{Answer, How, Number, StudyTold};
use kangal_commands::analysis_apart::put_into_list;
use kangal_commands::analysis_run_tables::last_numbers;
use kangal_core::analysis::{ItemId, Study};
use kangal_core::analysis_state::{status, Status};
use kangal_core::command::FileRequest;
use kangal_core::options::computing::{MEMORY, THREADS};
use kangal_core::options::RowValue;
use kangal_core::runs::State;
use kangal_core::session_params::Typed;
use kangal_core::workspace::{DocumentId, DocumentKind, Workspace};
use kangal_mcp::storage::FileSystem;
use kangal_mcp::Server;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

/// How often the computations are looked after.
const LOOK: Duration = Duration::from_millis(20);

pub fn run(order: &Order) -> Answer {
    // Its answer and its table are read by programs, the inputs of the order
    // are written by them: a point, whatever sign the person chose.
    let _reading = kangal_core::units::reader::program_reads();
    let mut answer = Answer::default();
    if let Err((code, why)) = go_through(order, &mut answer) {
        answer.code = code;
        answer.error = Some(why);
    }
    answer
}

type Refused = (u8, String);

fn go_through(order: &Order, answer: &mut Answer) -> Result<(), Refused> {
    let mut server = Server::with_storage(Box::new(FileSystem::default()));
    if let Some(store) = kangal_mcp::geometry_store::user() {
        server = server.with_kept_geometry(store);
    }
    call(&mut server, "open_file", json!({"path": order.file})).map_err(|e| (code::INPUT, e))?;
    let analysis = server.workspace.active_document();
    let analysis = analysis.filter(|_| server.workspace.cx.doc.analysis().is_some());
    let analysis = analysis.ok_or((code::INPUT, format!("{} is no analysis", order.file)))?;
    limit(&mut server.workspace, order);

    let asked = studies(&server.workspace, order).map_err(|e| (code::ARGUMENTS, e))?;
    let changed = change(&mut server.workspace, order, answer).map_err(|e| (code::INPUT, e))?;
    server.workspace.activate_document(analysis);
    server.handler.service(&mut server.workspace);

    compute(&mut server.workspace, order, &asked);
    answer.studies = tell(&server.workspace, &asked);
    if answer.studies.iter().any(|s| !s.how.is_good()) {
        answer.code = code::NOT_ALL;
    }
    write(&mut server, order, analysis, &changed, answer).map_err(|e| (code::NOT_WRITTEN, e))
}

/// A tool of the agent interface: opening and saving go through it, with the
/// files a document is made of and those kept beside it.
fn call(server: &mut Server, tool: &str, arguments: Value) -> Result<(), String> {
    let params = json!({"name": tool, "arguments": arguments});
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params});
    let reply = server.handle(&message.to_string()).unwrap_or_default();
    let reply: Value = serde_json::from_str(&reply).unwrap_or_default();
    let result = &reply["result"];
    if result["isError"] == false {
        return Ok(());
    }
    let text = result["content"][0]["text"].as_str();
    let text = text.or(reply["error"]["message"].as_str());
    let text = text.unwrap_or("the program gave no answer");
    // What failed stands in the answer beside the state.
    let failed: Option<Value> = serde_json::from_str(text).ok();
    let failed = failed.and_then(|v| v["failed"].as_str().map(str::to_owned));
    Err(failed.unwrap_or_else(|| text.to_owned()))
}

fn limit(ws: &mut Workspace, order: &Order) {
    let mut options = ws.options().clone();
    for (row, given) in [(&THREADS, order.threads), (&MEMORY, order.memory)] {
        if let Some(n) = given {
            // One an administrator set stays as it is.
            let _ = options.set(row, &RowValue::Whole(n as i64));
        }
    }
    ws.set_options(options);
    let mut list = ws.cx.runs.list();
    list.rules.memory = order.memory;
    list.rules.at_once = order.at_once.unwrap_or(list.rules.at_once);
}

/// The studies asked for.
fn studies(ws: &Workspace, order: &Order) -> Result<Vec<ItemId>, String> {
    let all = ws.cx.doc.analysis().map_or(&[][..], |a| &a.studies);
    if order.studies.is_empty() {
        return Ok(all.iter().map(|s| s.id).collect());
    }
    let find = |name: &String| {
        let found = all.iter().find(|s| s.name == *name).map(|s| s.id);
        found.ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
            format!("no study {name}; there are: {}", names.join(", "))
        })
    };
    order.studies.iter().map(find).collect()
}

/// Gives the inputs their values, those of a document at once. Which documents
/// changed.
fn change(
    ws: &mut Workspace,
    order: &Order,
    answer: &mut Answer,
) -> Result<Vec<DocumentId>, String> {
    let mut by_document: BTreeMap<DocumentId, Vec<(&str, &str)>> = BTreeMap::new();
    for (name, value) in &order.inputs {
        let (document, name) = owner(ws, name)?;
        by_document
            .entry(document)
            .or_default()
            .push((name, value.as_str()));
    }
    let lang = ws.lang;
    for (&id, inputs) in &by_document {
        ws.activate_document(id);
        let mut values: Vec<(_, Typed)> = Vec::new();
        for &(name, text) in inputs {
            let refused = |why: String| format!("{name}={text}: {why}");
            let target = ws.cx.doc.resolve_param(name);
            let target = target.ok_or_else(|| refused("no such input".into()))?;
            if values.iter().any(|v| v.0 == target) {
                return Err(refused("it is given twice".into()));
            }
            let kind = ws.cx.doc.param_value(&target).map(|p| p.1);
            let typed = ws.read_typed(kind.unwrap_or_default(), text);
            values.push((target, typed.map_err(|e| refused(e.text(lang)))?));
        }
        ws.set_parameters(&values).map_err(|errors| {
            let told = |(target, e): &(_, kangal_core::params::ParamError)| {
                format!("{}: {}", ws.cx.doc.param_label(target), e.text(lang))
            };
            errors.iter().map(told).collect::<Vec<_>>().join("; ")
        })?;
        let document = ws.cx.doc.state.name.clone();
        for (target, _) in &values {
            let label = ws.cx.doc.param_label(target);
            let now = ws.held_text(target);
            answer.inputs.push([document.clone(), label, now]);
        }
    }
    if !by_document.is_empty() {
        follow(ws)?;
    }
    Ok(by_document.into_keys().collect())
}

/// The document `name` belongs to, and the name in it: `Wall`, or
/// `Bracket/Wall` where several have it.
fn owner<'a>(ws: &Workspace, name: &'a str) -> Result<(DocumentId, &'a str), String> {
    let having = |name: &str, of: Option<&str>| -> Vec<(DocumentId, String)> {
        let docs = ws.documents().into_iter();
        docs.filter(|d| of.is_none_or(|of| d.name == of))
            .filter(|d| {
                let session = ws.document(d.id);
                session.is_some_and(|s| s.cx.doc.resolve_param(name).is_some())
            })
            .map(|d| (d.id, d.name))
            .collect()
    };
    let mut found = having(name, None);
    let mut own = name;
    if let (true, Some((document, rest))) = (found.is_empty(), name.split_once('/')) {
        found = having(rest, Some(document));
        own = rest;
    }
    match found.as_slice() {
        [] => Err(format!("no input is called {name}")),
        [(id, _)] => Ok((*id, own)),
        several => {
            let ways = several.iter().map(|(_, d)| format!("{d}/{own}"));
            let ways: Vec<String> = ways.collect();
            Err(format!("several have {name}: write {}", ways.join(" or ")))
        }
    }
}

/// Every document goes with the new values; else the first feature that
/// cannot be made, and why.
fn follow(ws: &mut Workspace) -> Result<(), String> {
    let documents = ws.documents();
    // Parts first, then the products they stand in.
    for product in [false, true] {
        for d in &documents {
            if (d.kind == DocumentKind::Product) != product {
                continue;
            }
            ws.activate_document(d.id);
            if ws.needs_update() {
                ws.run(if product { "asm_update" } else { "update" });
            }
            let why = ws
                .error
                .take()
                .map(|key| kangal_core::i18n::tr(ws.lang, key));
            if let Some(why) = why {
                return Err(format!("{}: {why}", d.name));
            }
            if let Some(why) = ws.first_failure() {
                return Err(format!("{}: {why}", d.name));
            }
        }
    }
    Ok(())
}

/// Computes what of `asked`, and of what goes into it, is not up to date.
fn compute(ws: &mut Workspace, order: &Order, asked: &[ItemId]) {
    put_into_list(&ws.cx, asked);
    let mut said: BTreeMap<u64, State> = BTreeMap::new();
    loop {
        ws.follow_runs();
        if !order.quiet {
            let list = ws.cx.runs.list();
            for run in &list.runs {
                let before = said.insert(run.id, run.state.clone());
                if before.as_ref() != Some(&run.state) && run.state != State::Waiting {
                    eprintln!("{}: {}", run.name, run.text(ws.lang));
                }
            }
        }
        if !ws.runs_go() {
            return;
        }
        std::thread::sleep(LOOK);
    }
}

fn tell(ws: &Workspace, asked: &[ItemId]) -> Vec<StudyTold> {
    let Some(a) = ws.cx.doc.analysis() else {
        return Vec::new();
    };
    let cards = ws.study_map().cards;
    let list = ws.cx.runs.list();
    let told = |study: &Study| {
        let run = list.runs.iter().find(|r| r.subject() == study.id);
        let holds = status(a, study, &ws.cx.analysis) == Status::UpToDate;
        let lacks = || {
            let card = cards.iter().find(|c| c.id == study.id)?;
            Some(card.reason.as_ref()?.1.clone())
        };
        let (how, reason) = match run.map(|r| &r.state) {
            Some(State::Done) if holds => (How::Computed, None),
            Some(State::Failed(why)) => (How::Failed, Some(why.clone())),
            None if holds => (How::UpToDate, None),
            _ => (How::NotComputed, lacks()),
        };
        StudyTold {
            name: study.name.clone(),
            kind: study.kind.command(),
            how,
            reason,
            seconds: run.and_then(|r| r.seconds()),
            elements: study.solution.as_ref().map(|s| s.elements),
            numbers: match how.is_good() {
                true => numbers(ws, study),
                false => Vec::new(),
            },
        }
    };
    let studies = asked.iter().filter_map(|id| a.study(*id));
    studies.map(told).collect()
}

fn numbers(ws: &Workspace, study: &Study) -> Vec<Number> {
    let format = ws.cx.options.reading_format();
    let told = last_numbers(study, ws.lang, &format).into_iter();
    told.map(|n| Number {
        id: n.id,
        place: n.place,
        value: format.to_display(n.quantity, n.value),
        unit: format.result_suffix(n.quantity).trim().to_owned(),
        shown: format.result(n.quantity, n.value),
        name: n.name,
    })
    .collect()
}

/// The files asked for. All are tried; the first that cannot be written is
/// told.
fn write(
    server: &mut Server,
    order: &Order,
    analysis: DocumentId,
    changed: &[DocumentId],
    answer: &mut Answer,
) -> Result<(), String> {
    let mut refused = None;
    let mut note = |file: &str, done: Result<(), String>| match done {
        Ok(()) => answer.written.push(file.to_owned()),
        Err(why) => {
            refused.get_or_insert(format!("{file}: {why}"));
        }
    };
    // The analysis last: it notes what it was computed from.
    let saved = changed.iter().chain([&analysis]);
    for &id in saved.filter(|_| order.save) {
        server.workspace.activate_document(id);
        let file = server.workspace.location.clone().unwrap_or_default();
        note(&file, call(server, "save_file", json!({})));
    }
    server.workspace.activate_document(analysis);
    let page = order.report.as_ref().map(|file| {
        let page = report(&mut server.workspace);
        (file, page)
    });
    if let Some((file, page)) = page {
        note(file, page.and_then(|page| store(file, &page)));
    }
    if let Some(file) = &order.table {
        let table = crate::told::table(&answer.studies);
        note(file, store(file, table.as_bytes()));
    }
    refused.map_or(Ok(()), Err)
}

fn store(file: &str, bytes: &[u8]) -> Result<(), String> {
    // Not over a file another version of the program made.
    use kangal_mcp::disk::{why, write_file};
    write_file(std::path::Path::new(file), bytes).map_err(|e| why(&e))
}

/// What the command Report hands over.
fn report(ws: &mut Workspace) -> Result<Vec<u8>, String> {
    ws.run("ana_report");
    ws.ok();
    if let Some(key) = ws.error.take() {
        ws.cancel();
        return Err(kangal_core::i18n::tr(ws.lang, key).to_owned());
    }
    match ws.take_file_request() {
        Some(FileRequest::Export { bytes, .. }) => Ok(bytes),
        _ => Err("the report was not made".into()),
    }
}
