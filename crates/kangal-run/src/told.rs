// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out, as text for people, as JSON for programs and as a table for
//! a spreadsheet.

use crate::arguments::Order;
use kangal_base::csv;
use serde_json::{json, Value};

/// How it went with a study.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Computed,
    /// Its solution was up to date before.
    UpToDate,
    Failed,
    /// Something is missing.
    NotComputed,
}

impl How {
    fn key(self) -> &'static str {
        match self {
            How::Computed => "computed",
            How::UpToDate => "up_to_date",
            How::Failed => "failed",
            How::NotComputed => "not_computed",
        }
    }

    pub fn is_good(self) -> bool {
        matches!(self, How::Computed | How::UpToDate)
    }
}

pub struct Number {
    pub id: &'static str,
    /// In a list, counted from 1; 0: it stands alone.
    pub place: usize,
    pub name: String,
    pub value: f64,
    pub unit: String,
    /// Rounded, with its unit.
    pub shown: String,
}

pub struct StudyTold {
    pub name: String,
    pub kind: &'static str,
    pub how: How,
    pub reason: Option<String>,
    pub seconds: Option<f64>,
    pub elements: Option<usize>,
    pub numbers: Vec<Number>,
}

#[derive(Default)]
pub struct Answer {
    pub code: u8,
    pub error: Option<String>,
    /// Document, name and value of what was changed.
    pub inputs: Vec<[String; 3]>,
    pub studies: Vec<StudyTold>,
    pub written: Vec<String>,
}

impl Answer {
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        for [document, name, value] in &self.inputs {
            lines.push(format!("{document}: {name} = {value}"));
        }
        for s in &self.studies {
            let how = s.how.key().replace('_', " ");
            lines.push(match &s.reason {
                Some(why) => format!("{}: {how}: {why}", s.name),
                None => format!("{}: {how}", s.name),
            });
            lines.extend(
                s.numbers
                    .iter()
                    .map(|n| format!("  {}: {}", n.name, n.shown)),
            );
        }
        lines.extend(self.written.iter().map(|file| format!("written: {file}")));
        lines.join("\n")
    }

    pub fn json(&self, order: &Order) -> String {
        let input = |[document, name, value]: &[String; 3]| json!({"document": document, "name": name, "value": value});
        let studies = self.studies.iter().map(|s| {
            let mut out = json!({
                "study": s.name,
                "kind": s.kind,
                "state": s.how.key(),
                "values": s.numbers.iter().map(number).collect::<Vec<_>>(),
            });
            let mut more = |key: &str, value: Option<Value>| {
                if let Some(value) = value {
                    out[key] = value;
                }
            };
            more("reason", s.reason.clone().map(Value::from));
            more("seconds", s.seconds.map(Value::from));
            more("elements", s.elements.map(Value::from));
            out
        });
        let mut out = json!({
            "file": order.file,
            "code": self.code,
            "inputs": self.inputs.iter().map(input).collect::<Vec<_>>(),
            "studies": studies.collect::<Vec<_>>(),
            "written": self.written,
        });
        if let Some(why) = &self.error {
            out["error"] = json!(why);
        }
        serde_json::to_string_pretty(&out).unwrap_or_default()
    }
}

/// A line for each value, every digit of it.
pub fn table(studies: &[StudyTold]) -> String {
    let mut out = csv::line(&["Study", "Value", "Number", "Unit"], ',');
    for s in studies {
        for n in &s.numbers {
            let cells = [
                s.name.clone(),
                n.name.clone(),
                n.value.to_string(),
                n.unit.clone(),
            ];
            out += &csv::line(&cells, ',');
        }
    }
    out
}

fn number(n: &Number) -> Value {
    let mut out = json!({"id": n.id, "name": n.name, "value": n.value, "unit": n.unit});
    if n.place > 0 {
        out["place"] = json!(n.place);
    }
    out
}
