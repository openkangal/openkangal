// SPDX-License-Identifier: AGPL-3.0-or-later
//! `run_macro`: a macro of the user or a text, with the values it asks for
//! (docs/design/macros.md). It never waits: what has no value is an error
//! that names it.

use super::arguments::{opt_string, Args};
use kangal_core::workspace::Workspace;
use kangal_macro::{Progress, Question, Run};
use kangal_script::Value as Given;
use serde_json::{Map, Value};

pub(super) fn run_macro(s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    let (name, text) = chosen(s, args)?;
    let mut run = Run::new(s, &name, &text).map_err(|e| format!("{name}: {e}"))?;
    let answers: Map<String, Value> = match args.get("answers") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(answers)) => answers.clone(),
        Some(_) => return Err("'answers' is an object: the question and its value".into()),
    };
    let questions = run.open_questions();
    let mut missing = Vec::new();
    for q in &questions {
        let Some(answer) = answers.get(&q.text) else {
            missing.push(described(q));
            continue;
        };
        if let Some(why) = q.refusal(&given(answer)) {
            return Err(why);
        }
    }
    if !missing.is_empty() {
        return Err(unanswered(&name, &missing));
    }
    // Also those to questions the text only puts together while it runs.
    for (question, answer) in &answers {
        run.answer(question, given(answer));
    }
    loop {
        match run.advance(s, u64::MAX) {
            Progress::Running | Progress::Paused(_) => {}
            Progress::Asking => {
                let open: Vec<String> = run.open_questions().iter().map(described).collect();
                run.stop(s);
                return Err(format!(
                    "{}; what it did before stays, one undo takes it back",
                    unanswered(&name, &open)
                ));
            }
            Progress::Done => return Ok(notes(&run, format!("{name}: done"))),
            Progress::Failed(e) => {
                let notes = notes(&run, format!("{name}: stopped at {e}"));
                return Err(notes.join("; "));
            }
        }
    }
}

/// The name and text of the macro meant: `text`, `macro` by its command or
/// its name, or `kept`, one of the part the user has agreed to.
fn chosen(s: &Workspace, args: &Args) -> Result<(String, String), String> {
    let of = |key| opt_string(args, key);
    match (of("text")?, of("macro")?, of("kept")?) {
        (Some(text), None, None) => Ok(("Macro".into(), checked(text)?)),
        (None, Some(id), None) => {
            let m = super::macros::own(s, id)?;
            Ok((m.name.clone(), checked(&m.text)?))
        }
        (None, None, Some(name)) => {
            let (name, text) = super::macros::agreed(s, name)?;
            Ok((name, checked(&text)?))
        }
        _ => Err("give one of 'macro', 'kept' and 'text'".into()),
    }
}

/// Steps in the journal's form are for the other tool.
fn checked(text: &str) -> Result<String, String> {
    if text.trim_start().starts_with('{') {
        return Err("this is a journal, not the text of a macro: use run_journal".into());
    }
    Ok(text.to_owned())
}

fn given(value: &Value) -> Given {
    match value {
        Value::Bool(b) => Given::from(*b),
        Value::String(t) => Given::from(t.as_str()),
        value => value.as_f64().map_or(Given::Nil, Given::from),
    }
}

/// A question with the kind of its answer, its limits and its first value.
fn described(q: &Question) -> String {
    let mut out = format!("'{}' ({}", q.text, q.value.kind());
    if let Some(least) = q.least {
        out += &format!(", at least {}", kangal_script::number_text(least));
    }
    if let Some(most) = q.most {
        out += &format!(", at most {}", kangal_script::number_text(most));
    }
    let first = q.value.written(&|_| String::new());
    out + &format!(", first value {first})")
}

fn unanswered(name: &str, questions: &[String]) -> String {
    format!(
        "{name} asks for values: give them in 'answers': {}",
        questions.join(", ")
    )
}

fn notes(run: &Run, first: String) -> Vec<String> {
    let printed = run.printed().iter();
    let printed = printed.map(|(line, text)| format!("line {line} printed: {text}"));
    std::iter::once(first).chain(printed).collect()
}
