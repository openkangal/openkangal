// SPDX-License-Identifier: AGPL-3.0-or-later
//! The semantic diff of two document files: features of a part by id,
//! components and links of a product, anything else by member. Reads JSON
//! only; the front end shows the list and selects by `id` in the tree.

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Renamed,
    /// A parameter or other content changed.
    Changed,
    /// A component placed elsewhere.
    Moved,
    /// The order of the features changed.
    Reordered,
    /// A link pinned to another iteration.
    Repinned,
}

impl ChangeKind {
    pub fn key(self) -> &'static str {
        match self {
            ChangeKind::Added => "diff_added",
            ChangeKind::Removed => "diff_removed",
            ChangeKind::Renamed => "diff_renamed",
            ChangeKind::Changed => "diff_changed",
            ChangeKind::Moved => "diff_moved",
            ChangeKind::Reordered => "diff_reordered",
            ChangeKind::Repinned => "diff_repinned",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: ChangeKind,
    /// `feature`, `component`, `link` or `document`.
    pub scope: &'static str,
    /// The feature or component id; the link's permanent id.
    pub id: String,
    pub name: String,
    pub detail: String,
}

/// What changed from `a` to `b` (two document files).
pub fn compare(a: &str, b: &str) -> Result<Vec<Change>, String> {
    let a: Value = serde_json::from_str(a).map_err(|e| e.to_string())?;
    let b: Value = serde_json::from_str(b).map_err(|e| e.to_string())?;
    let (da, db) = (
        a.get("document").ok_or("no content")?,
        b.get("document").ok_or("no content")?,
    );
    let mut out = Vec::new();
    list_diff(da, db, "features", "feature", &mut out);
    list_diff(da, db, "components", "component", &mut out);
    links_diff(da, db, &mut out);
    // Every other member of the document, as one line each.
    let (ma, mb) = (da.as_object(), db.as_object());
    if let (Some(ma), Some(mb)) = (ma, mb) {
        let mut keys: Vec<&String> = ma.keys().chain(mb.keys()).collect();
        keys.sort();
        keys.dedup();
        for k in keys {
            if matches!(
                k.as_str(),
                "features" | "components" | "documents" | "next_id" | "counters"
            ) {
                continue;
            }
            let (x, y) = (ma.get(k), mb.get(k));
            if x != y {
                let mut leaves = Vec::new();
                leaf_diffs(
                    x.unwrap_or(&Value::Null),
                    y.unwrap_or(&Value::Null),
                    k,
                    &mut leaves,
                );
                out.push(Change {
                    kind: ChangeKind::Changed,
                    scope: "document",
                    id: k.clone(),
                    name: k.clone(),
                    detail: leaves.into_iter().take(4).collect::<Vec<_>>().join("; "),
                });
            }
        }
    }
    Ok(out)
}

fn key_of(v: &Value) -> String {
    match v.get("id") {
        Some(Value::String(s)) => s.clone(),
        Some(n) => n.to_string(),
        None => String::new(),
    }
}

fn name_of(v: &Value) -> String {
    ["name", "instance"]
        .iter()
        .find_map(|k| v.get(k).and_then(Value::as_str))
        .unwrap_or("")
        .to_owned()
}

fn list_diff(da: &Value, db: &Value, member: &str, scope: &'static str, out: &mut Vec<Change>) {
    let empty = Vec::new();
    let xs = da.get(member).and_then(Value::as_array).unwrap_or(&empty);
    let ys = db.get(member).and_then(Value::as_array).unwrap_or(&empty);
    for y in ys {
        let id = key_of(y);
        match xs.iter().find(|x| key_of(x) == id) {
            None => out.push(Change {
                kind: ChangeKind::Added,
                scope,
                id,
                name: name_of(y),
                detail: String::new(),
            }),
            Some(x) if x != y => {
                let (nx, ny) = (name_of(x), name_of(y));
                let mut leaves = Vec::new();
                let strip = |v: &Value| {
                    let mut v = v.clone();
                    if let Some(o) = v.as_object_mut() {
                        o.remove("name");
                        o.remove("instance");
                        o.remove("id");
                    }
                    v
                };
                leaf_diffs(&strip(x), &strip(y), "", &mut leaves);
                if nx != ny {
                    out.push(Change {
                        kind: ChangeKind::Renamed,
                        scope,
                        id: id.clone(),
                        name: ny.clone(),
                        detail: format!("{nx} -> {ny}"),
                    });
                }
                if !leaves.is_empty() {
                    let moved =
                        scope == "component" && leaves.iter().all(|l| l.starts_with("placement"));
                    out.push(Change {
                        kind: if moved {
                            ChangeKind::Moved
                        } else {
                            ChangeKind::Changed
                        },
                        scope,
                        id,
                        name: ny,
                        detail: leaves.into_iter().take(4).collect::<Vec<_>>().join("; "),
                    });
                }
            }
            Some(_) => {}
        }
    }
    for x in xs {
        let id = key_of(x);
        if !ys.iter().any(|y| key_of(y) == id) {
            out.push(Change {
                kind: ChangeKind::Removed,
                scope,
                id,
                name: name_of(x),
                detail: String::new(),
            });
        }
    }
    if scope == "feature" {
        // Same features, other order.
        let common = |l: &Vec<Value>, other: &Vec<Value>| -> Vec<String> {
            l.iter()
                .map(key_of)
                .filter(|k| other.iter().any(|o| key_of(o) == *k))
                .collect()
        };
        if common(xs, ys) != common(ys, xs) {
            out.push(Change {
                kind: ChangeKind::Reordered,
                scope,
                id: String::new(),
                name: String::new(),
                detail: String::new(),
            });
        }
    }
}

fn links_diff(da: &Value, db: &Value, out: &mut Vec<Change>) {
    let empty = Vec::new();
    let xs = da
        .get("documents")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let ys = db
        .get("documents")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let label = |v: &Value| {
        v.get("revision")
            .and_then(|r| r.get("label"))
            .and_then(Value::as_str)
            .unwrap_or("-")
            .to_owned()
    };
    for y in ys {
        let id = key_of(y);
        match xs.iter().find(|x| key_of(x) == id) {
            None => out.push(Change {
                kind: ChangeKind::Added,
                scope: "link",
                id,
                name: name_of(y),
                detail: String::new(),
            }),
            Some(x) if label(x) != label(y) => out.push(Change {
                kind: ChangeKind::Repinned,
                scope: "link",
                id,
                name: name_of(y),
                detail: format!("{} -> {}", label(x), label(y)),
            }),
            Some(_) => {}
        }
    }
    for x in xs {
        if !ys.iter().any(|y| key_of(y) == key_of(x)) {
            out.push(Change {
                kind: ChangeKind::Removed,
                scope: "link",
                id: key_of(x),
                name: name_of(x),
                detail: String::new(),
            });
        }
    }
}

/// The paths of the leaves that differ, as `path: old -> new`.
fn leaf_diffs(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                leaf_diffs(
                    x.get(k).unwrap_or(&Value::Null),
                    y.get(k).unwrap_or(&Value::Null),
                    &p,
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                leaf_diffs(p, q, &format!("{path}[{i}]"), out);
            }
        }
        _ if a != b => out.push(format!("{path}: {} -> {}", short(a), short(b))),
        _ => {}
    }
}

fn short(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 24 {
        format!("{}...", s.chars().take(24).collect::<String>())
    } else {
        s
    }
}
