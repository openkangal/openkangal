// SPDX-License-Identifier: AGPL-3.0-or-later
//! All corners of a chain at once (docs/design/sketch-options.md, "Corners of
//! a chain"): Corner and Chamfer with three or more elements selected work on
//! every place where two of them meet, and the drawing tools of rectangles
//! round their corners with it. The first corner has the size's dimension,
//! the others are equal to it.

use super::{Corner, Plan};
use crate::command::{Cx, FieldValue, Flow, SelItem};
use crate::geom2;
use crate::sketch::{ElementId, Sketch, SketchEntity};
use glam::DVec2;

/// Ends this close are one corner.
const MEET: f64 = 1.0e-6;

/// Two elements and the point where they meet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Joint {
    first: ElementId,
    second: ElementId,
    at: DVec2,
}

impl Corner {
    /// The corners between the elements `ids`: where the ends of just two of
    /// them meet and they do not go on smoothly.
    fn joints(&self, sketch: &Sketch, ids: &[ElementId]) -> Vec<Joint> {
        let mut ends: Vec<(ElementId, DVec2, DVec2)> = Vec::new();
        for id in ids {
            let Some(curve) = sketch.element(*id).map(|e| &e.curve) else {
                continue;
            };
            let Some((a, b)) = geom2::ends(curve).filter(|_| self.fits(curve)) else {
                continue;
            };
            let out = |reversed| geom2::travel_dir(curve, reversed, false).unwrap_or(DVec2::ZERO);
            ends.push((*id, a, out(false)));
            ends.push((*id, b, out(true)));
        }
        let mut joints = Vec::new();
        for (i, (first, at, u)) in ends.iter().enumerate() {
            let here: Vec<usize> = (0..ends.len())
                .filter(|k| ends[*k].1.distance(*at) <= MEET)
                .collect();
            let [a, b] = here[..] else {
                continue;
            };
            let (second, _, v) = ends[b];
            // Each once; two that go on in a line make no corner.
            if a == i && *first != second && u.perp_dot(v).abs() > 1.0e-6 {
                joints.push(Joint {
                    first: *first,
                    second,
                    at: *at,
                });
            }
        }
        joints
    }

    /// Takes the chain of the elements selected before the tool: three or
    /// more of them that make two corners or more.
    pub(super) fn take_chain(&mut self, cx: &Cx) {
        let Some(id) = cx.active_sketch else {
            return;
        };
        let ids: Vec<ElementId> = cx
            .selection
            .iter()
            .filter_map(|i| match i {
                SelItem::Element { sketch, id: e } if *sketch == id => Some(*e),
                _ => None,
            })
            .collect();
        let Some(sketch) = cx.doc.sketch(id).filter(|_| ids.len() >= 3) else {
            return;
        };
        let joints = self.joints(sketch, &ids);
        if joints.len() >= 2 {
            self.chain = joints;
            self.shown = Some(Box::new(sketch.clone()));
        }
    }

    /// The elements of a corner as they are in `sketch`.
    fn at_joint(sketch: &Sketch, j: &Joint) -> Option<Vec<(ElementId, SketchEntity)>> {
        let curve = |id: ElementId| Some((id, sketch.element(id)?.curve.clone()));
        Some(vec![curve(j.first)?, curve(j.second)?])
    }

    /// The corner nearest to the cursor becomes the pick whose size shows.
    pub(super) fn follow_chain(&mut self) {
        let Some(sketch) = &self.shown else {
            return;
        };
        let near = self.chain.iter().min_by(|a, b| {
            let to = |j: &Joint| j.at.distance(self.cursor);
            to(a).total_cmp(&to(b))
        });
        if let Some(picked) = near.and_then(|j| Self::at_joint(sketch, j)) {
            self.picked = picked;
        }
    }

    /// The typed values, or those the corner at the cursor has.
    fn sizes(&self) -> Vec<(&'static str, f64)> {
        use crate::command::Command;
        self.live_fields()
            .into_iter()
            .filter_map(|f| match f.value {
                FieldValue::Length(v) | FieldValue::Angle(v) => Some((f.key, v)),
                _ => None,
            })
            .collect()
    }

    /// The plan of a corner with the size set, on the inside of the corner.
    fn plan_at(&mut self, sketch: &Sketch, j: &Joint) -> Option<Plan> {
        self.picked = Self::at_joint(sketch, j)?;
        self.candidates().into_iter().min_by(|p, q| {
            let to = |p: &Plan| p.t1.distance(j.at) + p.t2.distance(j.at);
            to(p).total_cmp(&to(q))
        })
    }

    /// The arcs or lines of every corner, for the preview. Each is worked
    /// out by itself; where two meet on a short element the click decides
    /// what fits.
    pub(super) fn chain_preview(&self) -> Vec<SketchEntity> {
        let Some(sketch) = self.shown.as_deref() else {
            return Vec::new();
        };
        let mut trial = self.copy_with(self.sizes());
        self.chain
            .iter()
            .filter_map(|j| trial.plan_at(sketch, j).map(Plan::drawn))
            .flatten()
            .collect()
    }

    /// A tool like this one with the values `locks`.
    fn copy_with(&self, locks: Vec<(&'static str, f64)>) -> Corner {
        Corner {
            mode: self.mode,
            trim: self.trim,
            second: self.second,
            locks,
            ..Corner::new(self.chamfer)
        }
    }

    /// Makes every corner of the chain, as one undo step. Those the size does
    /// not fit stay as they are.
    pub(super) fn commit_chain(&mut self, cx: &mut Cx) -> Flow {
        let typed = self.determined();
        let sizes = self.sizes();
        let mut tool = self.copy_with(sizes);
        let made = tool.make_all(cx, &self.chain, typed, false);
        if made == 0 {
            return Flow::Continue;
        }
        cx.selection.clear();
        Flow::Finish
    }

    /// Returns how many were made. `held`: the undo step is taken already.
    fn make_all(&mut self, cx: &mut Cx, chain: &[Joint], typed: bool, held: bool) -> usize {
        let keep = self.locks.clone();
        self.repeat = true;
        self.held = held;
        self.typed = Some(typed);
        let mut made = 0;
        for j in chain {
            self.locks.clone_from(&keep);
            let sketch = cx.active_sketch.and_then(|s| cx.doc.sketch(s)).cloned();
            let Some(plan) = sketch.and_then(|s| self.plan_at(&s, j)) else {
                continue;
            };
            let count = |cx: &Cx| {
                let sketch = cx.active_sketch.and_then(|s| cx.doc.sketch(s));
                sketch.map_or(0, |s| s.elements.len())
            };
            let before = count(cx);
            self.commit(cx, plan);
            if count(cx) > before {
                made += 1;
                self.held = true;
            }
        }
        made
    }

    /// Rounds the corners between the new elements `ids` with radius `r`,
    /// inside the undo step that made them.
    pub fn round(cx: &mut Cx, ids: &[ElementId], r: f64) {
        let mut tool = Corner::new(false);
        let Some(sketch) = cx.active_sketch.and_then(|s| cx.doc.sketch(s)) else {
            return;
        };
        let chain = tool.joints(sketch, ids);
        tool.locks = vec![(super::RADIUS, r)];
        tool.make_all(cx, &chain, true, true);
    }
}
