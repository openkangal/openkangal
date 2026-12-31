// SPDX-License-Identifier: AGPL-3.0-or-later
//! A board and its parts as solids: the board as a plate with its bottom in the
//! XY plane, each kind of part once as a block of its outline and height, and
//! every part placed.

use super::{Files, Placed, Shape};
use crate::import::step::gaps::Healed;
use crate::import::step::{Assembly, Child, Instance, Look, Model, Of, Part};
use crate::import::taken::Limit;
use crate::import::ImportError;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::check::check_solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::tol;
use kangal_kernel::transform::Transform;
use std::f64::consts::PI;

const GREEN: [u8; 3] = [38, 110, 62];
const DARK: [u8; 3] = [52, 54, 58];

fn plate(outline: &[Curve2], height: f64, name: &str) -> Result<Solid, ImportError> {
    let refused = || ImportError::new("err_idf_outline", name.to_owned());
    let all = regions(&find_loops(outline, tol::LINEAR));
    if all.is_empty() || !(height > 0.0) {
        return Err(refused());
    }
    let (solid, _) = prism(&Plane::XY, &all, 0.0, height);
    check_solid(&solid).map_err(|_| refused())?;
    Ok(solid)
}

/// From the axes of the part to those of the board, whose top is at `top`.
fn placement(p: &Placed, top: f64) -> Option<Transform> {
    let turned = Transform::rotation(DVec3::ZERO, DVec3::Z, p.seen())?;
    if p.below {
        let over = Transform::rotation(DVec3::ZERO, DVec3::Y, PI)?;
        let to = Transform::translation(p.at.extend(-p.lifted));
        return Some(over.then(&turned).then(&to));
    }
    Some(turned.then(&Transform::translation(p.at.extend(top + p.lifted))))
}

fn painted(name: &str, solid: Solid, colour: [u8; 3]) -> Part {
    Part {
        name: name.to_owned(),
        solid,
        body_name: None,
        more: Vec::new(),
        loose: Vec::new(),
        notes: Vec::new(),
        look: Look {
            body: Some(colour),
            ..Look::default()
        },
        healed: Healed::default(),
        limit: Limit::of(None),
    }
}

/// The board of `files` with its parts, and what was left out: parts the
/// library does not have, holes of the wiring. `name`: when it has none.
pub fn model(files: &Files, name: &str) -> Result<(Model, Option<ImportError>), ImportError> {
    let none = || ImportError::new("err_idf_no_board", name.to_owned());
    let board = files.board.as_ref().ok_or_else(none)?;
    let title = match board.name.trim() {
        "" => name,
        own => own,
    };
    let solid = plate(&board.outline, board.thickness, title)?;
    let mut parts = vec![painted(title, solid, GREEN)];
    let mut kinds: Vec<&(String, String)> = Vec::new();
    let mut instances = Vec::new();
    let mut missing = 0;
    for p in &board.placed {
        let Some(shape) = files.library.get(&p.kind).filter(|s| s.height > 0.0) else {
            missing += 1;
            continue;
        };
        let part = match kinds.iter().position(|k| **k == p.kind) {
            Some(n) => n + 1,
            None => {
                parts.push(block(&p.kind, shape)?);
                kinds.push(&p.kind);
                kinds.len()
            }
        };
        let placement = placement(p, board.thickness).ok_or_else(none)?;
        instances.push(Instance {
            name: p.name.clone(),
            part,
            placement,
        });
    }
    if !instances.is_empty() {
        let own = Instance {
            name: format!("{title}.1"),
            part: 0,
            placement: Transform::identity(),
        };
        instances.insert(0, own);
    }
    let child = |i: &Instance| Child {
        name: i.name.clone(),
        placement: i.placement,
        of: Of::Part(i.part),
    };
    let assemblies = match instances.is_empty() {
        true => Vec::new(),
        false => vec![Assembly {
            name: title.to_owned(),
            children: instances.iter().map(child).collect(),
        }],
    };
    let mut left = Vec::new();
    if missing > 0 {
        left.push(format!("parts: {missing}"));
    }
    if board.wiring > 0 {
        left.push(format!("holes of pins and vias: {}", board.wiring));
    }
    let note = (!left.is_empty()).then(|| ImportError::new("note_idf_left_out", left.join(", ")));
    let model = Model {
        name: title.to_owned(),
        parts,
        instances,
        assemblies,
        refused: Vec::new(),
        lacking: Default::default(),
    };
    Ok((model, note))
}

fn block(kind: &(String, String), shape: &Shape) -> Result<Part, ImportError> {
    let name = match (kind.0.trim(), kind.1.trim()) {
        (own, "") => own.to_owned(),
        ("", own) => own.to_owned(),
        (a, b) => format!("{a} {b}"),
    };
    let solid = plate(&shape.outline, shape.height, &name)?;
    Ok(painted(&name, solid, DARK))
}
