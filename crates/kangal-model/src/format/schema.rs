// SPDX-License-Identifier: AGPL-3.0-or-later
//! The JSON Schema generated from a description.

use super::types::TYPES;
use super::{Field, Payload, Shape, Ty, TypeDef, FORMAT_NAME};
use crate::doc::FORMAT_VERSION;
use serde_json::{json, Map, Value};

// ---- JSON Schema ------------------------------------------------------------------

fn ty_schema(ty: &Ty) -> Value {
    match ty {
        Ty::Bool => json!({"type": "boolean"}),
        Ty::Uint => json!({"type": "integer", "minimum": 0}),
        Ty::Int => json!({"type": "integer"}),
        Ty::Num => json!({"type": "number"}),
        Ty::Str => json!({"type": "string"}),
        Ty::Any => json!({}),
        Ty::Vec2 => {
            json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2})
        }
        Ty::Vec3 => {
            json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3})
        }
        Ty::Obj(name) => json!({"$ref": format!("#/$defs/{name}")}),
        Ty::Arr(t) => json!({"type": "array", "items": ty_schema(t)}),
        Ty::Opt(t) => json!({"anyOf": [ty_schema(t), {"type": "null"}]}),
        Ty::Map(t) => json!({"type": "object", "additionalProperties": ty_schema(t)}),
        Ty::Either(ts) => json!({"anyOf": ts.iter().map(ty_schema).collect::<Vec<_>>()}),
    }
}

fn fields_schema(fields: &[Field], doc: &str) -> Value {
    let mut properties = Map::new();
    for field in fields {
        let mut s = ty_schema(&field.ty);
        s["description"] = Value::from(field.doc);
        properties.insert(field.key.into(), s);
    }
    let required: Vec<&str> = fields
        .iter()
        .filter(|f| f.required)
        .map(|f| f.key)
        .collect();
    json!({"type": "object", "description": doc, "properties": properties, "required": required})
}

fn type_schema(t: &TypeDef) -> Value {
    match &t.shape {
        Shape::Object(fields) => fields_schema(fields, t.doc),
        Shape::Choice(variants) if variants.iter().all(|v| matches!(v.payload, Payload::Unit)) => {
            let names: Vec<&str> = variants.iter().map(|v| v.name).collect();
            json!({"description": t.doc, "enum": names})
        }
        Shape::Choice(variants) => {
            let one_of: Vec<Value> = variants
                .iter()
                .map(|v| {
                    let payload = match &v.payload {
                        Payload::Unit => return json!({"const": v.name, "description": v.doc}),
                        Payload::Value(ty) => ty_schema(ty),
                        Payload::Fields(fields) => fields_schema(fields, v.doc),
                    };
                    json!({
                        "type": "object",
                        "description": v.doc,
                        "properties": {v.name: payload},
                        "required": [v.name],
                        "minProperties": 1,
                        "maxProperties": 1,
                    })
                })
                .collect();
            json!({"description": t.doc, "oneOf": one_of})
        }
    }
}

/// The JSON Schema (draft 2020-12) of the files this version writes. Unknown
/// members are allowed everywhere, as the specification requires of readers.
pub fn schema() -> Value {
    schema_for(
        TYPES,
        FORMAT_NAME,
        FORMAT_VERSION,
        &format!("OpenKangal part file (.kpart), format version {FORMAT_VERSION}"),
    )
}

/// The JSON Schema of a format described by `types` (the envelope first):
/// the part's, or the product's (`product_format.rs`).
pub(crate) fn schema_for(types: &[TypeDef], format: &str, version: u32, title: &str) -> Value {
    let mut defs = Map::new();
    for t in types.iter().skip(1) {
        defs.insert(t.name.into(), type_schema(t));
    }
    let mut root = type_schema(&types[0]);
    root["properties"]["format"] =
        json!({"const": format, "description": format!("Always {format}.")});
    root["properties"]["version"] = json!({
        "const": version,
        "description": "The format version; the schema describes this one.",
    });
    let mut out = Map::new();
    out.insert(
        "$schema".into(),
        "https://json-schema.org/draft/2020-12/schema".into(),
    );
    out.insert(
        "$id".into(),
        format!("urn:openkangal:schema:{format}").into(),
    );
    out.insert("title".into(), title.into());
    if let Value::Object(map) = root {
        out.extend(map);
    }
    out.insert("$defs".into(), Value::Object(defs));
    Value::Object(out)
}

/// The schema as committed: pretty printed, with a final newline.
pub fn schema_text() -> String {
    pretty(&schema())
}

/// A schema as committed: pretty printed, with a final newline.
pub fn pretty(schema: &Value) -> String {
    let mut text = serde_json::to_string_pretty(schema).expect("schema is serialisable");
    text.push('\n');
    text
}
