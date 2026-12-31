// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values a macro asks for: `ask("Diameter", 8.5)`, with limits
//! `ask("Holes", 6, 2, 60)`.

use kangal_script::{Program, Value};

/// A question of a macro.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub text: String,
    /// The value it has unless another is given; the answer is of its kind.
    pub value: Value,
    pub least: Option<f64>,
    pub most: Option<f64>,
}

impl Question {
    pub(crate) fn read(arguments: &[Value]) -> Result<Question, String> {
        let Some(text) = arguments.first().and_then(Value::as_text) else {
            return Err("ask needs the question as a text: ask(\"Diameter\", 8.5)".into());
        };
        let value = arguments.get(1).cloned().unwrap_or_default();
        if !matches!(value, Value::Number(_) | Value::Text(_) | Value::Bool(_)) {
            return Err("ask needs a first value: a number, a text, true or false".into());
        }
        Ok(Question {
            text: text.to_owned(),
            value,
            least: arguments.get(2).and_then(Value::as_number),
            most: arguments.get(3).and_then(Value::as_number),
        })
    }

    /// Why `answer` is none, in words.
    pub fn refusal(&self, answer: &Value) -> Option<String> {
        let text = &self.text;
        if std::mem::discriminant(answer) != std::mem::discriminant(&self.value) {
            return Some(format!("{text}: {} is asked for", self.value.kind()));
        }
        let n = answer.as_number()?;
        if let Some(least) = self.least.filter(|l| n < *l) {
            return Some(format!(
                "{text}: at least {}",
                kangal_script::number_text(least)
            ));
        }
        if let Some(most) = self.most.filter(|m| n > *m) {
            return Some(format!(
                "{text}: at most {}",
                kangal_script::number_text(most)
            ));
        }
        None
    }
}

/// The questions of `program` that can be asked before it runs, each once.
pub(crate) fn before_the_run(program: &Program) -> Vec<Question> {
    let mut out: Vec<Question> = Vec::new();
    for (_, values) in program.plain_calls("ask") {
        if let Ok(q) = Question::read(&values) {
            if out.iter().all(|o| o.text != q.text) {
                out.push(q);
            }
        }
    }
    out
}
