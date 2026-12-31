// SPDX-License-Identifier: AGPL-3.0-or-later
//! A validator for the JSON Schema keywords the schemas of the file formats
//! use.

use serde_json::Value;

/// Checks `value` against the schema keywords [`schema`] emits: `$ref`,
/// `type`, `properties`, `required`, `items`, `minItems`, `maxItems`,
/// `minimum`, `enum`, `const`, `oneOf`, `anyOf`, `additionalProperties`,
/// `minProperties`, `maxProperties`. A keyword it does not know fails the
/// test, so the validator cannot silently accept what it does not check.
pub(crate) fn validate(
    root: &Value,
    schema: &Value,
    v: &Value,
    path: &str,
    errs: &mut Vec<String>,
) {
    let Some(s) = schema.as_object() else {
        errs.push(format!("{path}: the schema is not an object"));
        return;
    };
    macro_rules! push {
            ($($a:tt)*) => {
                errs.push(format!("{path}: {}", format!($($a)*)))
            };
        }
    for (key, arg) in s {
        match key.as_str() {
            "$schema" | "$id" | "title" | "description" | "$defs" => {}
            "$ref" => {
                let target = arg
                    .as_str()
                    .and_then(|r| r.strip_prefix("#/$defs/"))
                    .and_then(|n| root["$defs"].get(n));
                match target {
                    Some(t) => validate(root, t, v, path, errs),
                    None => push!("unresolved $ref {arg}"),
                }
                return;
            }
            "type" => {
                let ok = match arg.as_str().unwrap_or("") {
                    "object" => v.is_object(),
                    "array" => v.is_array(),
                    "string" => v.is_string(),
                    "boolean" => v.is_boolean(),
                    "number" => v.is_number(),
                    "integer" => v.is_i64() || v.is_u64(),
                    "null" => v.is_null(),
                    other => panic!("validator: unknown type {other}"),
                };
                if !ok {
                    push!("expected {arg}, found {v}");
                    return;
                }
            }
            "minimum" => {
                if v.as_f64().is_some_and(|x| x < arg.as_f64().unwrap()) {
                    push!("{v} is below {arg}");
                }
            }
            "const" => {
                if v != arg {
                    push!("expected {arg}, found {v}");
                }
            }
            "enum" => {
                if !arg.as_array().unwrap().contains(v) {
                    push!("{v} is not one of {arg}");
                }
            }
            "required" => {
                if let Some(o) = v.as_object() {
                    for k in arg.as_array().unwrap() {
                        if !o.contains_key(k.as_str().unwrap()) {
                            push!("missing {k}");
                        }
                    }
                }
            }
            "properties" => {
                if let Some(o) = v.as_object() {
                    for (k, sub) in arg.as_object().unwrap() {
                        if let Some(member) = o.get(k) {
                            validate(root, sub, member, &format!("{path}/{k}"), errs);
                        }
                    }
                }
            }
            "additionalProperties" => {
                if let Some(o) = v.as_object() {
                    for (k, member) in o {
                        validate(root, arg, member, &format!("{path}/{k}"), errs);
                    }
                }
            }
            "minProperties" | "maxProperties" => {
                if let Some(o) = v.as_object() {
                    let n = arg.as_u64().unwrap() as usize;
                    if (key == "minProperties" && o.len() < n)
                        || (key == "maxProperties" && o.len() > n)
                    {
                        push!("{} members violate {key} {n}", o.len());
                    }
                }
            }
            "items" => {
                if let Some(a) = v.as_array() {
                    for (i, item) in a.iter().enumerate() {
                        validate(root, arg, item, &format!("{path}/{i}"), errs);
                    }
                }
            }
            "minItems" | "maxItems" => {
                if let Some(a) = v.as_array() {
                    let n = arg.as_u64().unwrap() as usize;
                    if (key == "minItems" && a.len() < n) || (key == "maxItems" && a.len() > n) {
                        push!("{} items violate {key} {n}", a.len());
                    }
                }
            }
            "oneOf" | "anyOf" => {
                let matching = arg
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|alt| {
                        let mut e = Vec::new();
                        validate(root, alt, v, path, &mut e);
                        e.is_empty()
                    })
                    .count();
                let ok = if key == "oneOf" {
                    matching == 1
                } else {
                    matching >= 1
                };
                if !ok {
                    push!("{matching} alternatives of {key} match {v}");
                }
            }
            other => panic!("the test validator does not know the keyword {other}"),
        }
    }
}

/// What the part schema has against a file.
pub(crate) fn schema_errors(text: &str) -> Vec<String> {
    let schema = crate::format::schema();
    let v: Value = serde_json::from_str(text).unwrap();
    let mut errs = Vec::new();
    validate(&schema, &schema, &v, "", &mut errs);
    errs
}

/// What the product schema has against a file, and what of the file the
/// description lacks.
pub(crate) fn product_schema_errors(file: &Value) -> Vec<String> {
    let schema = crate::product_format::schema();
    let mut errs = Vec::new();
    validate(&schema, &schema, file, "", &mut errs);
    let types = crate::product_format::TYPES;
    errs.extend(super::described::undescribed(types, file));
    errs
}
