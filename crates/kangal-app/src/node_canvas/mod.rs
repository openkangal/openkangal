// SPDX-License-Identifier: AGPL-3.0-or-later
//! What canvases with boxes and wires have in common: the block editor
//! (docs/design/artisan-core.md §11) and the study map
//! (docs/design/study-map.md): the view and the ways of wires round boxes
//! (docs/design/canvas-wires.md; boxes in columns are in
//! `kangal_artisan::columns`). What the boxes are and what a gesture does is up
//! to each.

mod camera;
mod grid;
mod route;
mod wire;

pub(crate) use camera::Camera;
pub(crate) use grid::paint_grid;
pub(crate) use route::{BoxId, End, Net, Wiring};
pub(crate) use wire::{
    is_near_line, paint_arrow, paint_dots, paint_loose_wire, paint_split, paint_way_back,
    paint_wire, WireShape,
};
