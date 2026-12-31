// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clicks on the sheet for a view: a cut line, a detail's region, the line
//! an auxiliary view is square to; and what is drawn meanwhile.

use super::super::click_refusal::after_click;
use super::{DetailShape, ViewCommand, Which};
use crate::command::{Command, Cx, Flow};
use crate::drawing;
use crate::drawing_cut::{self, CutLine};
use crate::drawing_view as dv;
use glam::DVec2;
use kangal_kernel::draw2d::{LineType, Pen, Prim, Stroke};

impl ViewCommand {
    /// A point clicked on the sheet (sheet mm): a section's cut line ends,
    /// a detail's centre then a point of its circle; the second one makes
    /// the view.
    pub(super) fn clicked(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        // What was offered was for the points before this one.
        self.offer = None;
        let Some(v) = self.parent_view(cx) else {
            return Flow::Continue;
        };
        let q = v.from_sheet(p);
        if self.which == Which::Auxiliary {
            return self.aim(cx, p);
        }
        if self.which == Which::Detail && self.shape == DetailShape::Outline {
            let closed = self.outline.point(&v.clone(), q);
            self.clicks = 1;
            return if closed {
                self.made_by_click(cx)
            } else {
                Flow::Continue
            };
        }
        match (self.which, self.clicks) {
            (Which::Section, 0) => {
                self.from = q;
                self.clicks = 1;
            }
            (Which::Section, 1) => {
                self.to = q;
                self.clicks = 2;
            }
            (Which::Section, _) => {
                // A further cut must run on; a click back along the last
                // waits for another.
                let line = CutLine {
                    points: self.cut_points(),
                    flip: self.flip,
                    aligned: self.aligned,
                };
                if line.takes(q) {
                    self.steps.push(q.to_array());
                }
            }
            (Which::Detail, 0) => {
                self.center = q;
                self.clicks = 1;
            }
            (Which::Detail, _) if self.shape == DetailShape::Rectangle => {
                self.half = (q - self.center).abs();
                self.clicks = 2;
            }
            (Which::Detail, _) => {
                self.radius = q.distance(self.center);
                self.clicks = 2;
            }
            _ => return Flow::Continue,
        }
        // A cut in several legs goes on until OK.
        let more = self.which == Which::Section && (self.stepped || self.aligned);
        if self.clicks < 2 || more {
            return Flow::Continue;
        }
        let flow = self.made_by_click(cx);
        if self.refused.is_some() {
            self.keep_centres(cx);
            // The next click starts the line or the region again.
            self.clicks = 0;
        }
        flow
    }

    /// The view the last click asks for, as with OK; what is in its way is
    /// that click's error.
    fn made_by_click(&mut self, cx: &mut Cx) -> Flow {
        let made = self.ok(cx);
        after_click(&mut self.refused, made)
    }

    /// Puts the points clicked onto the hole centres they were beside: a
    /// button that makes the view after all makes it there, though no click
    /// is left to look around.
    fn keep_centres(&mut self, cx: &Cx) {
        let Some(v) = self.parent_view(cx) else {
            return;
        };
        if self.which == Which::Section {
            let (points, _) = self.pinned_cut(v);
            (self.from, self.to) = (points[0], points[1]);
        } else if let Some(at) = self.pinned_centre(v, self.center) {
            self.center = at.point();
        }
    }

    /// A click on the parent for an auxiliary view: first the line it is
    /// square to, then the side it goes on, which makes it.
    fn aim(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((edge, square, v)) = self.edge.as_ref().zip(self.parent_view(cx)).map(|(e, v)| {
            (
                e.point(),
                dv::across_look(dv::angle_dir(self.angle.to_degrees()), false),
                v,
            )
        }) else {
            if let Some((_, r, _)) = super::super::drawing_dims::edge_at(cx, p, self.parent) {
                if let Some(a) = r.line().and_then(|l| drawing_cut::square_to(l, 0.0)) {
                    self.angle = a.to_radians();
                    self.edge = Some(r);
                }
            }
            return Flow::Continue;
        };
        let method = cx.doc.drawing().map(|d| d.active().projection);
        let side = (v.from_sheet(p) - edge).dot(square) < 0.0;
        self.flip = side != (method == Some(drawing::Projection::ThirdAngle));
        self.made_by_click(cx)
    }

    /// The cut line or the outline as clicked so far.
    pub(super) fn drawn_so_far(&self, cx: &Cx) -> Vec<Stroke> {
        let Some(v) = self.parent_view(cx) else {
            return Vec::new();
        };
        if self.which == Which::Detail && self.shape == DetailShape::Outline {
            return self.outline.preview(v, self.hover);
        }
        if self.which != Which::Section || self.clicks == 0 {
            return Vec::new();
        }
        let mut points = self.cut_points();
        points.truncate(self.clicks + self.steps.len());
        points.extend(self.hover.map(|h| v.from_sheet(h)));
        let line = CutLine {
            points,
            flip: self.flip,
            aligned: self.aligned || !self.stepped,
        };
        let pen = Pen {
            line: LineType::Chain,
            ..Pen::default()
        };
        let points = line.corners().into_iter().map(|p| v.to_sheet(p)).collect();
        let prim = Prim::Polyline {
            points,
            closed: false,
        };
        super::super::drawing_dims::previewed(vec![Stroke { prim, pen }])
    }
}
