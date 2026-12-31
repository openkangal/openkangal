// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a tool is asked to be: its names, parameters and boxes.

use super::names::*;
use crate::edit::Result;
use crate::Args;
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Unit {
    Length,
    Angle,
}

pub(super) struct Param {
    pub field: String,
    pub unit: Unit,
    /// mm, or degrees for an angle.
    pub default: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum BoxKind {
    Faces,
    Edges,
    Element,
}

pub(super) struct PickBox {
    pub field: String,
    pub kind: BoxKind,
}

pub(super) struct Spec {
    pub id: String,
    pub file: String,
    pub kind: String,
    pub name: String,
    pub title: String,
    pub module: String,
    /// The crate of commands that holds the module (`kangal-cmd-part`).
    pub krate: String,
    pub group: String,
    pub params: Vec<Param>,
    pub boxes: Vec<PickBox>,
}

impl Spec {
    /// The test program its behaviour tests go to: the workbench's.
    pub fn area(&self) -> &str {
        self.krate.trim_start_matches("kangal-cmd-")
    }

    pub fn key(&self, field: &str) -> String {
        format!("f_{}_{field}", self.id)
    }

    pub fn command(&self) -> String {
        format!("{}Command", self.kind)
    }

    /// Fields that hold names of faces or edges (numbers that are not
    /// values, for the parameter test).
    pub fn name_fields(&self) -> impl Iterator<Item = &PickBox> {
        self.boxes.iter().filter(|b| b.kind != BoxKind::Element)
    }

    pub fn has(&self, kind: BoxKind) -> bool {
        self.boxes.iter().any(|b| b.kind == kind)
    }
}

/// The crate of commands whose `modules/` has `module`.
pub(super) fn command_crate(root: &Path, module: &str) -> Result<String> {
    let dir = root.join("crates");
    let crates = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    crates
        .flatten()
        .filter(|c| c.path().join(format!("src/modules/{module}.rs")).is_file())
        .map(|c| c.file_name().to_string_lossy().into_owned())
        .find(|name| name.starts_with("kangal-cmd-"))
        .ok_or_else(|| {
            format!("no crates/kangal-cmd-*/src/modules/{module}.rs: is `{module}` a module?")
        })
}

pub(super) fn spec(root: &Path, a: &Args) -> Result<Spec> {
    let id = match a.positional.as_slice() {
        [id] => id.clone(),
        [] => {
            return Err(
                "new-tool needs the tool id, e.g. `cargo xtask new-tool draft_angle`".into(),
            )
        }
        _ => return Err(format!("new-tool takes one id, got {:?}", a.positional)),
    };
    if !is_snake(&id) {
        return Err(format!("the id `{id}` must be snake_case (draft_angle)"));
    }
    let name = a
        .one("name")
        .ok_or("--name is required (\"Draft Angle\")")?
        .to_owned();
    let kind = a.one("kind").map_or_else(|| camel(&id), str::to_owned);
    if !kind.starts_with(|c: char| c.is_ascii_uppercase())
        || !kind.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(format!("the kind `{kind}` must be CamelCase"));
    }
    let file = a.one("file").unwrap_or(&id).to_owned();
    if !is_snake(&file) || KEYWORDS.contains(&file.as_str()) {
        return Err(format!("the file name `{file}` must be snake_case"));
    }
    let mut params = Vec::new();
    for (key, unit) in [("length", Unit::Length), ("angle", Unit::Angle)] {
        for v in a.all(key) {
            let (field, default) = v
                .split_once('=')
                .ok_or_else(|| format!("--{key} {v}: write <field>=<default>"))?;
            let default: f64 = default
                .parse()
                .map_err(|_| format!("--{key} {v}: `{default}` is no number"))?;
            params.push(Param {
                field: field_name(field)?,
                unit,
                default,
            });
        }
    }
    let mut boxes = Vec::new();
    for (key, kind) in [
        ("faces", BoxKind::Faces),
        ("edges", BoxKind::Edges),
        ("element", BoxKind::Element),
    ] {
        for f in a.all(key) {
            boxes.push(PickBox {
                field: field_name(f)?,
                kind,
            });
        }
    }
    if params.is_empty() && boxes.is_empty() {
        return Err(
            "give the tool at least one input (--length, --angle, --faces, --edges, --element)"
                .into(),
        );
    }
    let mut fields: Vec<&str> = params
        .iter()
        .map(|p| p.field.as_str())
        .chain(boxes.iter().map(|b| b.field.as_str()))
        .collect();
    fields.sort();
    if let Some(w) = fields.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("the field `{}` is given twice", w[0]));
    }
    let module = a.one("module").unwrap_or("part_design").to_owned();
    Ok(Spec {
        title: a
            .one("title")
            .map_or_else(|| format!("{name} Definition"), str::to_owned),
        name,
        kind,
        file,
        krate: command_crate(root, &module)?,
        module,
        group: a.one("group").unwrap_or("tb_dress_up").to_owned(),
        params,
        boxes,
        id,
    })
}
