// SPDX-License-Identifier: AGPL-3.0-or-later
//! What was changed by hand in the result of a plugin since its script made
//! it (docs/design/plugin-results.md, "Changed by hand"): the part keeps a
//! short sum of every feature and parameter as the script left it.

use super::PluginResult;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::params::{fields, ParamId, ParamRef};
use serde_json::{json, Value};

impl Document {
    /// The names of what the script would replace although it is no longer
    /// as the script left it, or was deleted since; `at` is a feature of the
    /// result. Names, looks and what is hidden are kept, so they do not
    /// count.
    pub fn changed_by_hand(&self, at: FeatureId) -> Vec<String> {
        let Some(result) = self.plugin_result(at) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for m in &result.made {
            match self.feature(m.feature) {
                None => out.push(m.name.clone()),
                Some(f) if self.feature_state(m.feature) != m.state => out.push(f.name.clone()),
                Some(_) => {}
            }
        }
        for m in &result.parameters {
            let state = self.parameter_state(m.id);
            if state.is_empty() {
                out.push(m.name.clone());
            } else if state != m.state {
                let user = self.state.parameters.user(m.id);
                out.push(user.map_or(&m.name, |p| &p.name).clone());
            }
        }
        out
    }

    /// Keeps in `result` how its features and parameters are now.
    pub(super) fn note_states(&self, result: &mut PluginResult) {
        for m in &mut result.made {
            m.state = self.feature_state(m.feature);
        }
        for m in &mut result.parameters {
            m.state = self.parameter_state(m.id);
        }
    }

    /// The sum of what feature `id` is made from; empty when it is not there.
    fn feature_state(&self, id: FeatureId) -> String {
        let Some(f) = self.feature(id) else {
            return String::new();
        };
        let mut kind = f.kind.clone();
        // The program numbers constraints, and a formula gives its number.
        if let FeatureKind::Sketch(sketch) = &mut kind {
            for c in &mut sketch.constraints {
                c.number = 0;
            }
        }
        for r in &self.state.parameters.relations {
            if let ParamRef::Feature { feature, path } = &r.target {
                if *feature == id {
                    fields::set(&mut kind, path, 1.0);
                }
            }
        }
        sum(&serde_json::to_value(&kind).unwrap_or_default())
    }

    /// The sum of a parameter or a formula; empty when it is not there.
    fn parameter_state(&self, id: ParamId) -> String {
        let table = &self.state.parameters;
        if let Some(p) = table.user(id) {
            let driven = table.relation_of(&ParamRef::User(id)).is_some();
            let value = (!driven).then_some(p.value);
            return sum(&json!([p.kind, value, p.comment, p.limits]));
        }
        table.relation(id).map_or_else(String::new, |r| {
            sum(&json!([r.target, r.formula, r.deactivated]))
        })
    }
}

/// A sum of `value` that is the same in every version of the program and on
/// every computer. Numbers count to 1e-7: solving a sketch again moves a
/// point by less, and nobody by hand.
fn sum(value: &Value) -> String {
    // FNV-1a, 64 bits.
    let mut hash = 0xcbf2_9ce4_8422_2325;
    add(&mut hash, value);
    format!("{hash:016x}")
}

fn add(hash: &mut u64, value: &Value) {
    match value {
        Value::Null => eat(hash, b'n', &[]),
        Value::Bool(b) => eat(hash, b'b', &[u8::from(*b)]),
        Value::Number(n) => match n.as_f64().filter(|x| x.abs() < 1e9) {
            Some(x) => eat(hash, b'x', &((x * 1e7).round() as i64).to_le_bytes()),
            None => eat(hash, b'l', n.to_string().as_bytes()),
        },
        Value::String(s) => eat(hash, b's', s.as_bytes()),
        Value::Array(items) => {
            eat(hash, b'a', &(items.len() as u64).to_le_bytes());
            for item in items {
                add(hash, item);
            }
        }
        Value::Object(members) => {
            eat(hash, b'o', &(members.len() as u64).to_le_bytes());
            let mut members: Vec<_> = members.iter().collect();
            members.sort_by_key(|m| m.0);
            for (key, value) in members {
                eat(hash, b'k', key.as_bytes());
                add(hash, value);
            }
        }
    }
}

fn eat(hash: &mut u64, tag: u8, bytes: &[u8]) {
    let length = (bytes.len() as u64).to_le_bytes();
    for b in [tag].iter().chain(&length).chain(bytes) {
        *hash = (*hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
}
