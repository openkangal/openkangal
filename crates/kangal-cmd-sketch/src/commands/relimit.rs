// SPDX-License-Identifier: AGPL-3.0-or-later
//! Close and Complement (Relimitations): Close makes an arc
//! its whole circle and an elliptic arc its whole ellipse; Complement replaces
//! an arc or elliptic arc by the rest of its circle or ellipse.
//!
//! Both act on the arcs selected when they start, or on the arc clicked
//! next; a selection or click without an arc does nothing. Constraints
//! follow: Close keeps those on the curve and the centre and drops those on
//! the ends (a circle has none); Complement keeps everything, the ends
//! trading names (the arc runs the other way round, its ends stay where
//! they are), and a Fix of the curve is taken again where it now is.

use super::modify::{element_at, linked, map_refs};
use crate::command::{Command, Cx, Flow, Request, SelItem};
use crate::constrain::on_current_branch;
use crate::sketch::{ConstraintKind, ElementId, Geom, Part, Ref, Sketch, SketchEntity};

pub struct Relimit {
    /// Complement; otherwise Close.
    complement: bool,
}

impl Relimit {
    pub fn close() -> Self {
        Relimit { complement: false }
    }

    pub fn complement() -> Self {
        Relimit { complement: true }
    }
}

/// The whole circle or ellipse of an arc or elliptic arc.
pub fn closed(curve: &SketchEntity) -> Option<SketchEntity> {
    match *curve {
        SketchEntity::Arc { center, start, .. } => Some(SketchEntity::Circle {
            center,
            radius: start.distance(center),
        }),
        SketchEntity::Ellipse {
            center,
            major,
            minor,
            arc: Some(_),
        } => Some(SketchEntity::Ellipse {
            center,
            major,
            minor,
            arc: None,
        }),
        _ => None,
    }
}

/// The rest of the circle or ellipse of an arc or elliptic arc.
pub fn complemented(curve: &SketchEntity) -> Option<SketchEntity> {
    match *curve {
        SketchEntity::Arc { center, start, end } => Some(SketchEntity::Arc {
            center,
            start: end,
            end: start,
        }),
        SketchEntity::Ellipse {
            center,
            major,
            minor,
            arc: Some([s, e]),
        } => Some(SketchEntity::Ellipse {
            center,
            major,
            minor,
            arc: Some([e, s]),
        }),
        _ => None,
    }
}

/// Closes element `id`; `false` when it is no arc.
pub fn close(sketch: &mut Sketch, id: ElementId) -> bool {
    let Some(new) = sketch.element(id).and_then(|e| closed(&e.curve)) else {
        return false;
    };
    let on_end = |r: &Ref| r.element() == Some(id) && matches!(r.part, Part::Start | Part::End);
    sketch
        .constraints
        .retain(|c| !c.kind.refs().iter().any(on_end));
    if let Some(e) = sketch.elements.iter_mut().find(|e| e.id == id) {
        e.curve = new;
    }
    true
}

/// Complements element `id`; `false` when it is no arc.
pub fn complement(sketch: &mut Sketch, id: ElementId) -> bool {
    let Some(new) = sketch.element(id).and_then(|e| complemented(&e.curve)) else {
        return false;
    };
    if let Some(e) = sketch.elements.iter_mut().find(|e| e.id == id) {
        e.curve = new;
    }
    let swap = |r: Ref| match (r.geom, r.part) {
        (Geom::Element(e), Part::Start) if e == id => Ref::end(id),
        (Geom::Element(e), Part::End) if e == id => Ref::start(id),
        _ => r,
    };
    let kinds: Vec<(usize, ConstraintKind)> = sketch
        .constraints
        .iter()
        .enumerate()
        .map(|(i, c)| (i, map_refs(&c.kind, swap)))
        .collect();
    for (i, kind) in kinds {
        let kind = match kind {
            ConstraintKind::Fix { geom, .. } if geom == Ref::curve(id) => on_current_branch(
                sketch,
                ConstraintKind::Fix {
                    geom,
                    values: Vec::new(),
                },
            ),
            kind => kind,
        };
        sketch.constraints[i].kind = kind;
    }
    true
}

impl Relimit {
    /// Acts on `ids`; `true` when one of them was an arc.
    fn apply(&self, cx: &mut Cx, ids: &[ElementId]) -> bool {
        let Some(sketch_id) = cx.active_sketch else {
            return false;
        };
        let arcs: Vec<ElementId> = {
            let Some(s) = cx.doc.sketch(sketch_id) else {
                return false;
            };
            ids.iter()
                .copied()
                .filter(|id| s.element(*id).is_some_and(|e| closed(&e.curve).is_some()))
                .collect()
        };
        if arcs.is_empty() {
            return false;
        }
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let from = s.next_constraint;
            for id in arcs {
                let whole = linked::release(s, id);
                if self.complement {
                    complement(s, id);
                } else {
                    close(s, id);
                }
                // The complement runs from the end of the arc to its start.
                if let Some(whole) = whole {
                    let ends = [
                        (Ref::start(id), Ref::end(whole), true),
                        (Ref::end(id), Ref::start(whole), true),
                    ];
                    linked::tie(s, whole, id, ends);
                }
            }
            linked::settle(s, from);
        }
        cx.selection.clear();
        true
    }
}

impl Command for Relimit {
    fn id(&self) -> &'static str {
        if self.complement {
            "complement"
        } else {
            "close_arc"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.complement {
            "prompt_complement"
        } else {
            "prompt_close_arc"
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let sketch = cx.active_sketch;
        let ids: Vec<ElementId> = cx
            .selection
            .iter()
            .filter_map(|item| match item {
                SelItem::Element { sketch: s, id } if Some(*s) == sketch => Some(*id),
                _ => None,
            })
            .collect();
        Ok(if self.apply(cx, &ids) {
            Flow::Finish
        } else {
            Flow::Continue
        })
    }

    fn point(&mut self, cx: &mut Cx, p: glam::DVec2) -> Flow {
        match element_at(cx, p) {
            Some(id) if self.apply(cx, &[id]) => Flow::Finish,
            _ => Flow::Continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::Support;
    use glam::DVec2;

    fn sketch_with_arc() -> (Sketch, ElementId, ElementId) {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let arc = s.add(SketchEntity::Arc {
            center: DVec2::ZERO,
            start: DVec2::new(5.0, 0.0),
            end: DVec2::new(0.0, 5.0),
        });
        let line = s.add(SketchEntity::Line {
            a: DVec2::new(0.0, 5.0),
            b: DVec2::new(-10.0, 5.0),
        });
        s.constrain(ConstraintKind::Coincident {
            a: Ref::end(arc),
            b: Ref::start(line),
        });
        s.constrain(ConstraintKind::Radius {
            circle: Ref::curve(arc),
            value: 5.0,
        });
        s.constrain(ConstraintKind::Coincident {
            a: Ref::center(arc),
            b: Ref::ORIGIN,
        });
        (s, arc, line)
    }

    #[test]
    fn close_makes_the_circle_and_drops_constraints_on_the_ends() {
        let (mut s, arc, _) = sketch_with_arc();
        assert!(close(&mut s, arc));
        assert!(matches!(
            s.element(arc).unwrap().curve,
            SketchEntity::Circle { radius, .. } if (radius - 5.0).abs() < 1e-12
        ));
        assert_eq!(s.constraints.len(), 2, "radius and centre stay");
        assert!(!close(&mut s, arc), "a circle is closed already");
    }

    #[test]
    fn complement_keeps_the_ends_where_they_are_under_swapped_names() {
        let (mut s, arc, line) = sketch_with_arc();
        assert!(complement(&mut s, arc));
        let SketchEntity::Arc { start, end, .. } = s.element(arc).unwrap().curve else {
            panic!()
        };
        assert_eq!((start, end), (DVec2::new(0.0, 5.0), DVec2::new(5.0, 0.0)));
        assert!(s.constraints.iter().any(|c| c.kind
            == ConstraintKind::Coincident {
                a: Ref::start(arc),
                b: Ref::start(line),
            }));
        let solved = crate::constrain::solve(&mut s, &[]);
        assert!(solved.conflicting.is_empty());
        let SketchEntity::Arc { start, .. } = s.element(arc).unwrap().curve else {
            panic!()
        };
        assert!(start.distance(DVec2::new(0.0, 5.0)) < 1e-9, "nothing moved");
    }

    #[test]
    fn an_elliptic_arc_closes_and_complements() {
        let arc = SketchEntity::Ellipse {
            center: DVec2::ZERO,
            major: DVec2::new(8.0, 0.0),
            minor: 3.0,
            arc: Some([DVec2::new(8.0, 0.0), DVec2::new(0.0, 3.0)]),
        };
        assert!(matches!(
            closed(&arc),
            Some(SketchEntity::Ellipse { arc: None, .. })
        ));
        let rest = complemented(&arc).unwrap();
        let total = crate::geom2::param_span(&arc) + crate::geom2::param_span(&rest);
        assert!((total - std::f64::consts::TAU).abs() < 1e-9);
        assert!(closed(&SketchEntity::Line {
            a: DVec2::ZERO,
            b: DVec2::X
        })
        .is_none());
    }
}
