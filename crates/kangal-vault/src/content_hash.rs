// SPDX-License-Identifier: AGPL-3.0-or-later
//! The content hash of a document (docs/format/kpart.md, "Content hash"):
//! `sha256:` and the hex SHA-256 of the canonical JSON text of the file's
//! `document` member. Canonical: object keys sorted, no insignificant
//! white space, numbers and strings as `serde_json` writes them, UTF-8. The
//! envelope (`modified`, `written_by`, `revision`, unknown fields) is left
//! out, so stamping metadata does not change the hash, and two saves of an
//! unchanged model hash the same.

use kangal_base::sha256::{hex, sha256};
use serde_json::Value;

/// The algorithm prefix of a hash written by this build.
pub const PREFIX: &str = "sha256:";

/// The canonical JSON text of `value`.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                write_canonical(&map[k], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(v, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}

/// `sha256:` and the hex digest of the canonical JSON text of `value`.
pub fn content_hash(value: &Value) -> String {
    format!("{PREFIX}{}", hex(&sha256(canonical_json(value).as_bytes())))
}

/// The content hash of a whole file (an envelope with a `document` member):
/// that of the `document` member alone. `None` when there is none.
pub fn file_content_hash(file: &Value) -> Option<String> {
    file.get("document").map(content_hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_test_vector_of_the_format_specification() {
        let value = json!({"b": 1, "a": [true, null, "x"]});
        assert_eq!(canonical_json(&value), r#"{"a":[true,null,"x"],"b":1}"#);
        assert_eq!(
            content_hash(&value),
            "sha256:54a65415ad370228851a1da4b31b6fd42dc58b19a50d35cae759325f7388ce64"
        );
    }

    #[test]
    fn only_the_document_member_counts() {
        let a = json!({"id": "1", "modified": "2026-01-01T00:00:00Z",
            "document": {"name": "Part1", "next_id": 1, "features": []}});
        let b = json!({"id": "1", "modified": "2027-05-05T10:00:00Z",
            "revision": {"label": "B.2"}, "extra": 7,
            "document": {"features": [], "next_id": 1, "name": "Part1"}});
        assert_eq!(file_content_hash(&a), file_content_hash(&b));
        assert_eq!(
            file_content_hash(&a).as_deref(),
            Some("sha256:15ac5519c0490215cadd796358c32d74a5559d2d435c20b8899607643ccf334e")
        );
        assert_eq!(file_content_hash(&json!({"id": "1"})), None);
    }
}
