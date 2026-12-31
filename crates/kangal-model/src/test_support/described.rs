// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walks a written document along the description of its format
//! (docs/format/): what the file holds and the description lacks, and the
//! other way round.

use crate::format::{Field, Payload, Shape, Ty, TypeDef, Variant};
use serde_json::Value;
use std::collections::BTreeSet;

/// Everything the description says exists: `Type.key`, `Type::Variant`
/// and `Type::Variant.key`.
pub(crate) fn described(types: &[TypeDef]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for t in types {
        match &t.shape {
            Shape::Object(fields) => {
                out.extend(fields.iter().map(|f| format!("{}.{}", t.name, f.key)))
            }
            Shape::Choice(variants) => {
                for v in *variants {
                    out.insert(format!("{}::{}", t.name, v.name));
                    if let Payload::Fields(fields) = &v.payload {
                        out.extend(
                            fields
                                .iter()
                                .map(|f| format!("{}::{}.{}", t.name, v.name, f.key)),
                        );
                    }
                }
            }
        }
    }
    out
}

/// A walk along the description `types`: what it met, and where the file and
/// the description disagree.
pub(crate) struct Walk {
    types: &'static [TypeDef],
    pub seen: BTreeSet<String>,
    pub problems: Vec<String>,
}

impl Walk {
    /// Over a whole file; its envelope is the first of `types`.
    pub(crate) fn over(types: &'static [TypeDef], file: &Value) -> Walk {
        let mut walk = Walk::new(types);
        walk.ty(&Ty::Obj(types[0].name), file, "");
        walk
    }

    fn new(types: &'static [TypeDef]) -> Walk {
        Walk {
            types,
            seen: BTreeSet::new(),
            problems: Vec::new(),
        }
    }

    fn fields(&mut self, owner: &str, fields: &[Field], v: &Value, path: &str) {
        let Some(obj) = v.as_object() else {
            self.problems
                .push(format!("{path}: an object was expected"));
            return;
        };
        for (key, member) in obj {
            match fields.iter().find(|f| f.key == key) {
                Some(f) => {
                    self.seen.insert(format!("{owner}.{key}"));
                    self.ty(&f.ty, member, &format!("{path}/{key}"));
                }
                None => self
                    .problems
                    .push(format!("{path}: key '{key}' is not described for {owner}")),
            }
        }
        for f in fields.iter().filter(|f| f.required) {
            if !obj.contains_key(f.key) {
                self.problems
                    .push(format!("{path}: required key '{}' is missing", f.key));
            }
        }
    }

    fn ty(&mut self, ty: &Ty, v: &Value, path: &str) {
        match ty {
            Ty::Obj(name) => {
                let Some(t) = self.types.iter().find(|t| t.name == *name) else {
                    self.problems
                        .push(format!("{path}: no type '{name}' in the description"));
                    return;
                };
                match &t.shape {
                    Shape::Object(fields) => self.fields(name, fields, v, path),
                    Shape::Choice(variants) => self.choice(name, variants, v, path),
                }
            }
            Ty::Arr(t) => match v.as_array() {
                Some(items) => {
                    for (i, item) in items.iter().enumerate() {
                        self.ty(t, item, &format!("{path}/{i}"));
                    }
                }
                None => self.problems.push(format!("{path}: an array was expected")),
            },
            Ty::Opt(t) => {
                if !v.is_null() {
                    self.ty(t, v, path)
                }
            }
            Ty::Map(t) => match v.as_object() {
                Some(map) => {
                    for (k, item) in map {
                        self.ty(t, item, &format!("{path}/{k}"));
                    }
                }
                None => self
                    .problems
                    .push(format!("{path}: an object was expected")),
            },
            Ty::Either(ts) => {
                // The first alternative the value fits; its findings
                // count, or the last one's when none fits.
                let mut last = Vec::new();
                for t in *ts {
                    let mut trial = Walk::new(self.types);
                    trial.ty(t, v, path);
                    let fits = trial.problems.is_empty();
                    if fits {
                        self.seen.extend(trial.seen);
                        return;
                    }
                    last = trial.problems;
                }
                self.problems.extend(last);
            }
            Ty::Bool => assert_kind(&mut self.problems, path, v.is_boolean(), "a boolean"),
            Ty::Uint => assert_kind(&mut self.problems, path, v.is_u64(), "an unsigned integer"),
            Ty::Int => assert_kind(
                &mut self.problems,
                path,
                v.is_i64() || v.is_u64(),
                "an integer",
            ),
            Ty::Num => assert_kind(&mut self.problems, path, v.is_number(), "a number"),
            Ty::Str => assert_kind(&mut self.problems, path, v.is_string(), "a string"),
            Ty::Any => {}
            Ty::Vec2 | Ty::Vec3 => {
                let n = if matches!(ty, Ty::Vec2) { 2 } else { 3 };
                let ok = v
                    .as_array()
                    .is_some_and(|a| a.len() == n && a.iter().all(Value::is_number));
                assert_kind(
                    &mut self.problems,
                    path,
                    ok,
                    "an array of numbers of the right length",
                );
            }
        }
    }

    fn choice(&mut self, owner: &str, variants: &[Variant], v: &Value, path: &str) {
        let (name, payload) = match v {
            Value::String(s) => (s.as_str(), None),
            Value::Object(o) if o.len() == 1 => {
                let (k, p) = o.iter().next().unwrap();
                (k.as_str(), Some(p))
            }
            _ => {
                self.problems
                    .push(format!("{path}: a {owner} is a string or a one-key object"));
                return;
            }
        };
        let Some(variant) = variants.iter().find(|x| x.name == name) else {
            self.problems
                .push(format!("{path}: '{name}' is not a described {owner}"));
            return;
        };
        self.seen.insert(format!("{owner}::{name}"));
        match (&variant.payload, payload) {
            (Payload::Unit, None) => {}
            (Payload::Value(ty), Some(p)) => self.ty(ty, p, &format!("{path}/{name}")),
            (Payload::Fields(fields), Some(p)) => self.fields(
                &format!("{owner}::{name}"),
                fields,
                p,
                &format!("{path}/{name}"),
            ),
            _ => self
                .problems
                .push(format!("{path}: {owner}::{name} has the wrong form")),
        }
    }
}

fn assert_kind(problems: &mut Vec<String>, path: &str, ok: bool, what: &str) {
    if !ok {
        problems.push(format!("{path}: {what} was expected"));
    }
}

/// The keys and the names of choices `file` holds and `types` does not
/// describe. The schema lets a file have members it does not know, so it says
/// nothing of them.
pub(crate) fn undescribed(types: &'static [TypeDef], file: &Value) -> Vec<String> {
    let mut problems = Walk::over(types, file).problems;
    problems.retain(|p| p.contains("not described for") || p.contains("is not a described"));
    problems
}
