// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet cut into cells that hang together, and faces that hang together
//! made into a solid (docs/design/cutting-tools.md, "Stepped wall").
//!
//! Both use the pipeline of the booleans without a decision which side is
//! kept: [`imprinted`] keeps every piece of the sheet, and [`enclosed`] takes
//! faces that share their edges already, so it intersects nothing.

use super::assemble::{assemble, assemble_sheet, OutFace};
use super::chart::FaceChart;
use super::imprint::{imprint, Input};
use super::split::{out_face, SplitError};
use super::workspace::Workspace;
use super::{BooleanError, EdgeOrigin, EdgeRef, FaceOrigin, FaceRef, Merge, Operand};
use crate::brep::{BodyKind, FaceId, Solid};
use crate::check::{check_sheet, check_solid};
use glam::DVec3;

/// The sheet `body` with an edge wherever the sheet `cutter` crosses it. Both
/// sides of such an edge stay and share it. A cut that ends within a face
/// parts nothing there and leaves no edge.
pub fn imprinted(body: &Solid, cutter: &Solid) -> Result<Solid, SplitError> {
    for (operand, sheet) in [(Operand::A, body), (Operand::B, cutter)] {
        if sheet.kind() != Some(BodyKind::Sheet) {
            return Err(SplitError::Kind);
        }
        check_sheet(sheet).map_err(|defects| SplitError::InvalidInput { operand, defects })?;
    }
    let inputs = [
        Input::new(Operand::A, body)?,
        Input::new(Operand::B, cutter)?,
    ];
    let imp = imprint(&inputs)?;
    if !imp.crosses() {
        return Err(SplitError::NoIntersection);
    }
    let own = imp.pieces.iter().filter(|p| p.op == Operand::A);
    let faces = own.map(|p| out_face(p, false)).collect();
    let (sheet, _) = assemble_sheet(&imp.ws, faces)?;
    check_sheet(&sheet).map_err(|d| SplitError::Boolean(BooleanError::InvalidResult(d)))?;
    Ok(sheet)
}

/// A point well inside face `f`; `None` when the face cannot be laid out in
/// the parameters of its surface.
pub fn inner_point(body: &Solid, f: FaceId) -> Option<DVec3> {
    let chart = FaceChart::shared(&body.vertices, &body.edges, body.faces.get(f)?).ok()?;
    let uv = *chart.interior().first()?;
    Some(chart.surface.eval(uv))
}

/// The solid that the faces of `faces` enclose, with their outward normals
/// away from the material. They share their edges and vertices; shells and
/// lumps are found here, and faces on one surface that lie side by side become
/// one, as in a union.
pub fn enclosed(faces: &Solid) -> Result<Solid, BooleanError> {
    let copied = |edge| {
        EdgeOrigin::Copied(EdgeRef {
            operand: Operand::A,
            edge,
        })
    };
    let mut ws = Workspace::default();
    ws.verts.clone_from(&faces.vertices);
    ws.edges.clone_from(&faces.edges);
    ws.origins = (0..faces.edges.len()).map(copied).collect();
    let own = (faces.faces.iter().enumerate())
        .map(|(face, f)| OutFace {
            surface: f.surface.clone(),
            reversed: f.reversed,
            loops: f.loops.clone(),
            origin: FaceOrigin {
                source: FaceRef {
                    operand: Operand::A,
                    face,
                },
                merged: Vec::new(),
                split: false,
                flipped: false,
            },
        })
        .collect();
    let (solid, _) = assemble(&ws, own, Merge::Yes)?;
    check_solid(&solid).map_err(BooleanError::InvalidResult)?;
    Ok(solid)
}

#[cfg(test)]
#[path = "cells_tests.rs"]
mod tests;
