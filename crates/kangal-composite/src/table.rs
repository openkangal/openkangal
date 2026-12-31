// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of plies as rows of text, out and in again.
//!
//! One line a ply from the tool up: `group;sequence;ply;material;angle;thickness`,
//! the thickness empty when it is that of the material. Reading changes what a
//! ply is made of and the order; shapes stay with the names of the plies.

use crate::error::CompositeError;
use crate::layup::{Group, Layup, Ply, Sequence};
use crate::stack::Layer;
use crate::PlyMaterial;

const HEAD: &str = "group;sequence;ply;material;angle;thickness";

/// In quotes when it holds a character of the table.
fn cell(text: &str) -> String {
    if text.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.into()
    }
}

fn cells(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let last = out.last_mut().expect("starts with one");
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                last.push('"');
            }
            '"' => quoted = !quoted,
            ';' if !quoted => out.push(String::new()),
            c => last.push(c),
        }
    }
    out.into_iter().map(|c| c.trim().to_string()).collect()
}

pub fn write<S: Clone>(layup: &Layup<S>, materials: &[PlyMaterial]) -> String {
    let mut out = format!("{HEAD}\n");
    for ([g, s, _], ply) in layup.plies() {
        let material = materials.get(ply.layer.material);
        let thickness = ply.layer.thickness.map(|t| t.to_string());
        let row = [
            cell(&layup.groups[g].name),
            (s + 1).to_string(),
            cell(&ply.name),
            cell(material.map_or("", |m| &m.name)),
            ply.layer.angle.to_string(),
            thickness.unwrap_or_default(),
        ];
        out += &row.join(";");
        out.push('\n');
    }
    out
}

/// Reads the table into a layup. A ply whose name is in `old` keeps its shape
/// and rosette; another one gets `shape`.
pub fn read<S: Clone>(
    text: &str,
    materials: &[PlyMaterial],
    old: &Layup<S>,
    shape: &S,
) -> Result<Layup<S>, CompositeError> {
    let mut out: Layup<S> = Layup::default();
    let mut last: Option<(String, String)> = None;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() || (n == 0 && line.trim() == HEAD) {
            continue;
        }
        let refuse = |why: String| CompositeError::Row { line: n + 1, why };
        let row = cells(line);
        let [group, sequence, name, material, angle, thickness] = &row[..] else {
            return Err(refuse(format!("6 columns are expected, not {}", row.len())));
        };
        let number = |what: &str, text: &str| {
            let read = text.replace(',', ".").parse::<f64>().ok();
            read.filter(|v| v.is_finite())
                .ok_or_else(|| refuse(format!("the {what} \"{text}\" is no number")))
        };
        let known = materials.iter().position(|m| m.name == *material);
        let layer = Layer {
            material: known
                .ok_or_else(|| refuse(format!("the material \"{material}\" is not known")))?,
            angle: number("angle", angle)?,
            thickness: match thickness.as_str() {
                "" => None,
                t => Some(number("thickness", t)?),
            },
            shear: 0.0,
        };
        let before = old.plies().find(|(_, p)| p.name == *name);
        let ply = Ply {
            name: name.clone(),
            layer,
            rosette: before.and_then(|(_, p)| p.rosette),
            shape: before.map_or(shape, |(_, p)| &p.shape).clone(),
        };
        if out.groups.last().map(|g| &g.name) != Some(group) {
            let own = old.groups.iter().find(|g| g.name == *group);
            out.groups.push(Group {
                name: group.clone(),
                rosette: own.map_or(0, |g| g.rosette),
                sequences: Vec::new(),
            });
            last = None;
        }
        let here = Some((group.clone(), sequence.clone()));
        let sequences = &mut out.groups.last_mut().expect("just made").sequences;
        if here != last || sequence.is_empty() {
            sequences.push(Sequence { plies: Vec::new() });
        }
        sequences.last_mut().expect("just made").plies.push(ply);
        last = here;
    }
    Ok(out)
}
