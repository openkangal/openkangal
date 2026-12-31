// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows and clicks that give a region of a view (docs/design/
//! drawing-views.md): a half, a circle or a drawn outline. Limit View,
//! Broken-out Section and the outline of a detail use them.

use super::dim_rows::{choice, flag};
use crate::command::{Field, FieldValue};
use crate::drawing::View;
use crate::drawing_cut::{axis_at, centre_at};
use crate::drawing_dim::PICK_TOLERANCE;
use crate::drawing_shape::{rounded, Region, Side};
use glam::DVec2;
use kangal_kernel::draw2d::{Pen, Prim, Stroke};

/// How a region is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegionKind {
    Half,
    Circle,
    Outline,
}

/// A region as a dialog holds it.
#[derive(Clone, Debug)]
pub(super) struct RegionRows {
    pub kind: RegionKind,
    keep: Side,
    at: f64,
    center: DVec2,
    radius: f64,
    points: Vec<DVec2>,
    /// The outline runs in a smooth curve through its points.
    rounded: bool,
    /// Clicks taken for the circle.
    clicks: usize,
}

fn length(key: &'static str, v: f64) -> Field {
    Field {
        key,
        value: FieldValue::Length(v),
    }
}

impl RegionRows {
    pub fn new(kind: RegionKind, rounded: bool) -> RegionRows {
        RegionRows {
            kind,
            keep: Side::default(),
            at: 0.0,
            center: DVec2::ZERO,
            radius: 10.0,
            points: Vec::new(),
            rounded,
            clicks: 0,
        }
    }

    /// Starts again from what `region` says.
    pub fn show(&mut self, region: &Region) {
        self.clear();
        match region {
            Region::Half { keep, at } => {
                self.kind = RegionKind::Half;
                (self.keep, self.at) = (*keep, *at);
            }
            Region::Circle { center, radius } => {
                self.kind = RegionKind::Circle;
                (self.center, self.radius) = (DVec2::from_array(*center), *radius);
            }
            Region::Outline { points } => {
                self.kind = RegionKind::Outline;
                self.points = points.iter().map(|p| DVec2::from_array(*p)).collect();
                self.rounded = false;
            }
        }
    }

    pub fn clear(&mut self) {
        self.points.clear();
        self.clicks = 0;
    }

    pub fn take_kind(&mut self, kind: RegionKind) {
        if self.kind != kind {
            self.kind = kind;
            self.clear();
        }
    }

    pub fn prompt(&self) -> &'static str {
        match self.kind {
            RegionKind::Half => "prompt_drw_region_half",
            RegionKind::Circle => "prompt_drw_region_circle",
            RegionKind::Outline => "prompt_drw_region_outline",
        }
    }

    pub fn fields(&self, out: &mut Vec<Field>) {
        match self.kind {
            RegionKind::Half => {
                let side = Side::ALL.iter().position(|s| *s == self.keep);
                out.push(choice("f_drw_half_side", Side::KEYS, side.unwrap_or(0)));
                out.push(length("f_drw_half_at", self.at));
            }
            RegionKind::Circle => out.extend([
                length("f_drw_center_x", self.center.x),
                length("f_drw_center_y", self.center.y),
                length("f_drw_radius", self.radius),
            ]),
            RegionKind::Outline => out.extend([
                Field {
                    key: "f_drw_outline_points",
                    value: FieldValue::Count(self.points.len()),
                },
                flag("f_drw_outline_rounded", self.rounded),
            ]),
        }
    }

    pub fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_half_side", FieldValue::Choice { selected, .. }) => {
                self.keep = Side::ALL[selected.min(3)]
            }
            ("f_drw_half_at", FieldValue::Length(v)) => self.at = v,
            ("f_drw_center_x", FieldValue::Length(v)) => self.center.x = v,
            ("f_drw_center_y", FieldValue::Length(v)) => self.center.y = v,
            ("f_drw_radius", FieldValue::Length(v)) => self.radius = v,
            ("f_drw_outline_rounded", FieldValue::Bool(b)) => self.rounded = b,
            _ => {}
        }
    }

    /// A click at `q` of the plane of `v`; true when it completes the region.
    pub fn point(&mut self, v: &View, q: DVec2) -> bool {
        let near = PICK_TOLERANCE / v.scale;
        match self.kind {
            RegionKind::Half => {
                // On the axis or the centre of a hole or a round body, exactly.
                let across = self.keep.direction().abs();
                let centre = || centre_at(v, q, near).map(|c| c.point().dot(across));
                self.at = axis_at(v, q, across, near)
                    .or_else(centre)
                    .unwrap_or_else(|| q.dot(across));
                false
            }
            RegionKind::Circle if self.clicks == 0 => {
                self.center = q;
                self.clicks = 1;
                false
            }
            RegionKind::Circle => {
                self.radius = q.distance(self.center);
                self.clicks = 0;
                true
            }
            RegionKind::Outline => {
                // Back on the first point: closed.
                let closes = self.points.len() >= 3 && q.distance(self.points[0]) <= 2.0 * near;
                if !closes && self.points.last().is_none_or(|l| l.distance(q) > 1e-6) {
                    self.points.push(q);
                }
                closes
            }
        }
    }

    pub fn region(&self) -> Result<Region, &'static str> {
        let region = match self.kind {
            RegionKind::Half => Region::Half {
                keep: self.keep,
                at: self.at,
            },
            RegionKind::Circle => Region::Circle {
                center: self.center.to_array(),
                radius: self.radius,
            },
            RegionKind::Outline => {
                let points: Vec<_> = self.points.iter().map(|p| p.to_array()).collect();
                Region::Outline {
                    points: if self.rounded {
                        rounded(&points)
                    } else {
                        points
                    },
                }
            }
        };
        match (region.is_valid(), self.kind) {
            (true, _) => Ok(region),
            (false, RegionKind::Outline) => Err("err_drw_outline_few"),
            (false, _) => Err("err_drw_radius"),
        }
    }

    /// What is given so far, on the sheet, with the cursor at `hover`.
    pub fn preview(&self, v: &View, hover: Option<DVec2>) -> Vec<Stroke> {
        let to = |p: DVec2| v.to_sheet(p);
        let prim = match self.kind {
            RegionKind::Half => return Vec::new(),
            RegionKind::Circle if self.clicks == 0 => return Vec::new(),
            RegionKind::Circle => {
                let center = to(self.center);
                Prim::Circle {
                    center,
                    radius: hover.map_or(self.radius * v.scale, |h| h.distance(center)),
                }
            }
            RegionKind::Outline => {
                let mut points: Vec<DVec2> = self.points.iter().map(|p| to(*p)).collect();
                points.extend(hover);
                if points.len() < 2 {
                    return Vec::new();
                }
                let round = self.rounded && points.len() > 2;
                if round {
                    let given: Vec<_> = points.iter().map(|p| p.to_array()).collect();
                    points = rounded(&given).into_iter().map(DVec2::from_array).collect();
                }
                Prim::Polyline {
                    points,
                    closed: round,
                }
            }
        };
        let pen = Pen {
            width: 0.35,
            ..Pen::default()
        };
        super::drawing_dims::previewed(vec![Stroke { prim, pen }])
    }
}
