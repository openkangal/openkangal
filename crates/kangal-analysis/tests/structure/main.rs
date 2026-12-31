// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several bodies computed together, against closed forms and against the
//! same shape in one piece (docs/design/analysis-bodies.md).

mod bolts;
mod by_place;
#[path = "../../../kangal-volmesh/tests/common/mod.rs"]
mod common;
mod condensed;
mod detail;
mod fastened;
mod finer;
mod flange;
mod halves;
mod holds;
mod leaning;
mod linear;
mod loaded;
mod looked;
mod modes;
mod moving;
mod nonlinear;
mod nonlinear_joints;
mod opening;
mod parts;
mod point_supports;
mod points;
mod refused;
mod running_gap;
mod spread;
mod squeal;
mod swinging;
mod warm;
mod wheel_load;
mod wheel_response;
mod wheel_stream;
