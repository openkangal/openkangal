// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `.kgraph` file against its description, and the generated parts of
//! the specification.

use super::*;
use crate::doc::Document;
use crate::format::{Payload, Shape, Ty};
use serde_json::json;
use std::collections::BTreeSet;

fn example() -> Value {
    serde_json::from_str(include_str!("example.kgraph")).unwrap()
}

fn check(file: &Value) -> Vec<String> {
    let schema = schema();
    let mut errs = Vec::new();
    crate::test_support::schema_validator::validate(&schema, &schema, file, "", &mut errs);
    errs
}

/// The example read and written again.
fn again(file: &Value) -> Value {
    let doc = Document::read(&file.to_string()).unwrap();
    let mut out: Value = serde_json::from_str(&crate::design_loop::to_json_at(&doc, None)).unwrap();
    out.as_object_mut().unwrap().remove("written_by");
    out
}

#[test]
fn the_example_fits_the_schema_and_is_written_as_it_was_read() {
    let file = example();
    assert_eq!(check(&file), Vec::<String>::new());
    // A member the program does not know, or names otherwise, would be gone.
    assert_eq!(again(&file)["document"], file["document"]);
    assert_eq!(again(&file)["revision"], file["revision"]);
    let written: Value = serde_json::from_str(&crate::design_loop::to_json_at(
        &Document::new_design_loop("New".into()),
        None,
    ))
    .unwrap();
    assert_eq!(check(&written), Vec::<String>::new());
}

#[test]
fn every_end_of_a_run_is_described() {
    let failed = json!({"Failed": {"why": "no mesh"}});
    let circles = json!({"Circles": {"with": 0}});
    let settled = json!({"Settled": {"holds": true}});
    let plain = ["Once", "Holds", "Searched", "Most", "Stopped"].map(Value::from);
    for end in [failed, circles, settled].into_iter().chain(plain) {
        let mut file = example();
        file["document"]["history"]["end"] = end.clone();
        assert_eq!(check(&file), Vec::<String>::new(), "{end}");
        assert_eq!(again(&file)["document"]["history"]["end"], end);
    }
}

#[test]
fn a_broken_file_does_not_fit() {
    let broken = |edit: &dyn Fn(&mut Value)| {
        let mut file = example();
        edit(&mut file);
        assert!(!check(&file).is_empty());
    };
    broken(&|f| f["version"] = 0.into());
    broken(&|f| f["document"]["graph"]["feedback"][0]["start"] = json!([4.5]));
    broken(&|f| f["document"]["documents"][0]["kind"] = "drawing".into());
    broken(&|f| f["document"]["history"]["tasks"][0]["made"] = json!({}));
    broken(&|f| {
        let document = f["document"].as_object_mut().unwrap();
        document.remove("graph");
    });
}

/// Walks `value` along the description: what it holds without a description
/// goes to `unknown`, the members met to `met`.
struct Walk {
    met: BTreeSet<(&'static str, &'static str)>,
    unknown: Vec<String>,
}

impl Walk {
    fn ty(&mut self, ty: &Ty, v: &Value) {
        match ty {
            Ty::Obj(name) => self.named(name, v),
            Ty::Arr(t) => v.as_array().unwrap().iter().for_each(|i| self.ty(t, i)),
            Ty::Map(t) => v.as_object().unwrap().values().for_each(|i| self.ty(t, i)),
            Ty::Opt(t) if !v.is_null() => self.ty(t, v),
            // Of the pairs of this format, one is a list or a choice.
            Ty::Either([Ty::Obj(first), second]) => {
                let is_first = v.get("node").is_some() || v.get("block").is_some();
                match is_first {
                    true => self.named(first, v),
                    false => self.ty(second, v),
                }
            }
            _ => {}
        }
    }

    fn named(&mut self, name: &str, v: &Value) {
        let t = TYPES.iter().find(|t| t.name == name);
        let t = t.unwrap_or_else(|| panic!("{name} is not described"));
        match t.shape {
            Shape::Object(fields) => self.fields(t.name, fields, v),
            Shape::Choice(variants) => {
                let own = v.as_object().and_then(|o| o.iter().next());
                let (key, inner) = match own {
                    Some((key, inner)) => (key.as_str(), inner),
                    None => (v.as_str().unwrap(), v),
                };
                let Some(variant) = variants.iter().find(|x| x.name == key) else {
                    return self.unknown.push(format!("{name}.{key}"));
                };
                self.met.insert((t.name, variant.name));
                match &variant.payload {
                    Payload::Unit => {}
                    Payload::Value(ty) => self.ty(ty, inner),
                    Payload::Fields(fields) => self.fields(variant.name, fields, inner),
                }
            }
        }
    }

    fn fields(&mut self, of: &'static str, fields: &'static [crate::format::Field], v: &Value) {
        for (key, inner) in v.as_object().unwrap() {
            match fields.iter().find(|f| f.key == key) {
                Some(field) => {
                    self.met.insert((of, field.key));
                    self.ty(&field.ty, inner);
                }
                None => self.unknown.push(format!("{of}.{key}")),
            }
        }
    }
}

#[test]
fn every_member_is_described_and_every_description_has_a_member() {
    let mut file = example();
    file["written_by"] = json!({"application": "OpenKangal", "version": "0"});
    let mut walk = Walk {
        met: BTreeSet::new(),
        unknown: Vec::new(),
    };
    walk.named(TYPES[0].name, &file);
    assert_eq!(walk.unknown, Vec::<String>::new());
    let mut never = Vec::new();
    for t in TYPES {
        // The ends have a test of their own.
        if t.name == "End" {
            continue;
        }
        let names: Vec<&'static str> = match t.shape {
            Shape::Object(fields) => fields.iter().map(|f| f.key).collect(),
            Shape::Choice(variants) => variants.iter().map(|v| v.name).collect(),
        };
        never.extend(
            (names.into_iter())
                .filter(|n| !walk.met.contains(&(t.name, *n)))
                .map(|n| format!("{}.{n}", t.name)),
        );
    }
    assert_eq!(never, Vec::<String>::new());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_design_graph_specification_and_schema_are_up_to_date() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/format");
    let read = |path: &std::path::Path| {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.replace("\r\n", "\n")
    };
    let path = folder.join("kgraph.md");
    let stored = read(&path);
    let wanted = crate::format::splice_reference_with(&stored, &reference_markdown())
        .expect("docs/format/kgraph.md has the generated-reference markers");
    let schema_path = folder.join("kgraph.schema.json");
    if std::env::var_os("UPDATE_FORMAT_DOC").is_some() {
        std::fs::write(&path, &wanted).expect("the specification can be written");
        std::fs::write(&schema_path, schema_text()).expect("the schema can be written");
        return;
    }
    let again = "run UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file";
    assert!(stored == wanted, "docs/format/kgraph.md: {again}");
    assert!(
        read(&schema_path) == schema_text(),
        "docs/format/kgraph.schema.json: {again}"
    );
}
