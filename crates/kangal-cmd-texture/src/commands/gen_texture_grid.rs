// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Voxel Grid rows of the Generative Texture dialog
//! (docs/design/voxel-grid.md): the voxel, the band, how far the distances
//! are evened out, what is done to a mesh, and whether the grid itself is kept
//! in the part.

use super::{length, number, GenTextureCommand, GtTool};
use crate::command::{Cx, Field, FieldValue, Unit};
use crate::doc::FeatureId;
use crate::implicit::{self, ImplicitBody, MeshInput, MeshReport, Param, StoredGrid};

pub const VOXEL: &str = "f_gt_voxel";
pub const BAND: &str = "f_gt_band";
/// How far the distances are evened out (0: not).
pub const SMOOTH: &str = "f_gt_smooth";
/// Of a mesh: the largest hole to close (0: all).
pub const HOLES: &str = "f_gt_holes";
/// Of a mesh: the share of the largest piece's area under which a piece is
/// left out, percent.
pub const PIECES: &str = "f_gt_pieces";
/// Of a mesh: the holes closed, the largest, and the pieces left out.
pub const HOLES_CLOSED: &str = "f_gt_holes_closed";
pub const LARGEST_HOLE: &str = "f_gt_largest_hole";
pub const PIECES_GONE: &str = "f_gt_pieces_gone";
/// OK stores the numbers of the grid; it no longer follows its body.
pub const KEEP_GRID: &str = "f_gt_keep_grid";
/// How much the kept grids take, kB.
pub const KEPT_SIZE: &str = "f_gt_kept_size";

/// What the dialog knows of the mesh in its box.
#[derive(Clone, Debug, Default)]
pub(super) struct MeshRows {
    /// The box holds a mesh.
    there: bool,
    report: Option<MeshReport>,
    /// The voxel was typed: it is not chosen for the mesh any more.
    own_voxel: bool,
}

impl GenTextureCommand {
    fn mesh_input(&self, cx: &Cx) -> Option<MeshInput> {
        let first = self.inputs[0].filter(|_| self.tool == GtTool::VoxelGrid)?;
        MeshInput::of(&cx.doc, &cx.build, first)
    }

    /// A row of the grid is about to change: its parameter is made if the
    /// feature has none yet.
    pub(super) fn grid_field(&mut self, key: &str) {
        self.mesh.own_voxel |= key == VOXEL;
        if self.tool == GtTool::VoxelGrid && [SMOOTH, HOLES, PIECES].contains(&key) {
            if let Some(name) = Self::param_of_key(key) {
                self.need_param(name, 0.0);
            }
        }
    }

    fn need_param(&mut self, name: &str, value: f64) {
        if self.data.param(name).is_none() {
            self.data.params.push(Param {
                name: name.into(),
                value,
            });
        }
    }

    /// A mesh came into the box: its own parameters, and a voxel as fine as
    /// its triangles unless one was typed.
    pub(super) fn start_mesh(&mut self, cx: &Cx) {
        let Some(mesh) = self.mesh_input(cx) else {
            return;
        };
        self.need_param(implicit::SMOOTH, 0.0);
        self.need_param(implicit::HOLES, 0.0);
        self.need_param(implicit::PIECES, implicit::USUAL_PIECES);
        if !self.mesh.own_voxel && self.editing.is_none() {
            if let Some(v) = mesh.usual_voxel() {
                self.data.set_param("Voxel", v);
            }
        }
    }

    /// Reads what the last sampling did to the mesh.
    pub(super) fn look_at_mesh(&mut self, cx: &Cx) {
        let mesh = self.mesh_input(cx);
        self.mesh.there = mesh.is_some();
        self.mesh.report = mesh.and_then(|m| implicit::mesh_report(&self.made_data(), &m));
    }

    fn mesh_rows(&self) -> Vec<Field> {
        if !self.mesh.there {
            return Vec::new();
        }
        let p = |n: &str, usual: f64| self.data.param(n).unwrap_or(usual);
        let mut rows = vec![
            length(HOLES, p(implicit::HOLES, 0.0)),
            number(PIECES, p(implicit::PIECES, implicit::USUAL_PIECES)),
        ];
        if let Some(r) = self.mesh.report {
            let count = |key, n| Field {
                key,
                value: FieldValue::Count(n),
            };
            rows.push(count(HOLES_CLOSED, r.holes));
            rows.push(Field {
                key: LARGEST_HOLE,
                value: FieldValue::Reading {
                    value: r.largest,
                    unit: Unit::Length,
                    approx: true,
                },
            });
            rows.push(count(PIECES_GONE, r.pieces));
        }
        rows
    }

    pub(super) fn grid_rows(&self) -> Vec<Field> {
        let p = |n: &str| self.data.param(n).unwrap_or(0.0);
        let mut rows = vec![
            length(VOXEL, p("Voxel")),
            length(BAND, p("Band")),
            length(SMOOTH, p(implicit::SMOOTH)),
        ];
        rows.extend(self.mesh_rows());
        rows.push(Field {
            key: KEEP_GRID,
            value: FieldValue::Bool(self.keep_grid),
        });
        let bytes = |g: &StoredGrid| g.data.as_slice().len();
        let kept: usize = self.data.grids.iter().map(bytes).sum();
        if kept > 0 {
            rows.push(Field {
                key: KEPT_SIZE,
                value: FieldValue::Count(kept.div_ceil(1024)),
            });
        }
        rows
    }

    /// A body in the box is sampled anew; without one the kept grid stays,
    /// as long as it is to be kept.
    pub(super) fn settle_grid(&self, data: &mut ImplicitBody) {
        if self.tool == GtTool::VoxelGrid && (!data.inputs.is_empty() || !self.keep_grid) {
            data.grids.clear();
            data.origin = None;
        }
    }

    /// Puts the sampled grid into `data` in place of the body it came from,
    /// if it is to be kept.
    pub(super) fn keep_in_part(
        &self,
        cx: &Cx,
        data: &mut ImplicitBody,
    ) -> Result<(), &'static str> {
        if self.tool != GtTool::VoxelGrid || !self.keep_grid || data.inputs.is_empty() {
            return Ok(());
        }
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let grid =
            crate::implicit::kept_grid(&cx.doc, &cx.build, data, &body).map_err(|f| f.key)?;
        data.grids = vec![grid];
        data.inputs.clear();
        Ok(())
    }
}
