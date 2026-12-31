// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch: opens the Sketcher on a new sketch, or again on one that is there
//! (docs/design/sketch-options.md, "Opening a sketch").
//!
//! One click does: a plane, a planar face, a plane of an axis system, or a
//! sketch. More can be selected before the command: a plane with a line, a
//! point or two lines gives a positioned sketch, and lines and points that
//! define a plane without one make that plane first. The settings window
//! offers the same after the command ("Plane from").

use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem, SketchOpening, ToolMemory,
    ToolSettings,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::reference::PlaneDef;
use crate::sketch::{Sketch, Support};
use crate::sketch_positioning::Positioning;
use crate::transformation::{item_geometry, reference_of, Geometry};

/// Settings: what the plane is taken from (i18n keys).
const PLANE: &str = "sk_plane_from";
pub const PLANES: [&str; 5] = [
    "sk_plane_one",
    "sk_plane_two_lines",
    "sk_plane_point_line",
    "sk_plane_three_points",
    "sk_plane_curve_normal",
];
const TURN: &str = "sk_turn_view";

pub struct SketchCommand {
    opening: SketchOpening,
    picks: Vec<Reference>,
}

/// Where a sketch goes: on something that is there, or on a plane to make.
enum Place {
    On(Support),
    New(PlaneDef),
}

impl SketchCommand {
    pub fn remembered(memory: &ToolMemory) -> Self {
        SketchCommand {
            opening: SketchOpening {
                // A plane or face is one click: it is the way to start.
                plane: 0,
                ..memory.sketch_opening
            },
            picks: Vec::new(),
        }
    }

    /// What the next pick of the chosen way is.
    fn wanted(&self) -> SelFilter {
        match (self.opening.plane, self.picks.len()) {
            (1, _) | (2, 1) => SelFilter::RefLine,
            (2, _) | (3, _) => SelFilter::RefPoint,
            (4, _) => SelFilter::RefCurve,
            _ => SelFilter::SketchSupport,
        }
    }

    /// The plane the picks give, once there are enough.
    fn plane(&self) -> Option<PlaneDef> {
        Some(match (self.opening.plane, self.picks.as_slice()) {
            (1, [first, second]) => PlaneDef::TwoLines {
                first: first.clone(),
                second: second.clone(),
            },
            (2, [point, line]) => PlaneDef::PointLine {
                point: point.clone(),
                line: line.clone(),
            },
            (3, [first, second, third]) => PlaneDef::ThreePoints {
                first: first.clone(),
                second: second.clone(),
                third: third.clone(),
            },
            (4, [curve]) => PlaneDef::NormalToCurve {
                curve: curve.clone(),
                point: None,
            },
            _ => return None,
        })
    }
}

/// Makes the sketch (and its plane) in one undo step and opens it.
fn open(cx: &mut Cx, place: Place, positioning: Option<Positioning>) -> FeatureId {
    cx.doc.checkpoint();
    let support = match place {
        Place::On(support) => support,
        Place::New(def) => Support::Plane(cx.doc.add("Plane", FeatureKind::RefPlane(def))),
    };
    let mut sketch = Sketch::new(support);
    sketch.positioning = positioning.map(Box::new);
    let id = cx.doc.add("Sketch", FeatureKind::Sketch(sketch));
    cx.enter_sketch(id);
    id
}

/// What two or more selected objects say about a new sketch; `None` when
/// they are not all used.
fn from_selection(cx: &Cx, items: &[SelItem]) -> Option<(Place, Option<Positioning>)> {
    if items.len() < 2 {
        return None;
    }
    let mut support = None;
    let (mut lines, mut points) = (Vec::new(), Vec::new());
    for item in items {
        let reference = reference_of(item);
        match item_geometry(cx, item)? {
            Geometry::Plane(_) if support.is_none() => support = Some(Support::of_item(item)?),
            Geometry::Line { .. } => lines.push(reference?),
            Geometry::Point(_) => points.push(reference?),
            _ => return None,
        }
    }
    let mut position = Positioning::default();
    let place = match (support, lines.as_slice(), points.as_slice()) {
        (Some(s), [first, second], []) => {
            // H along the first, the origin where they cross.
            position.origin = Some(first.clone());
            position.origin_cross = Some(second.clone());
            position.along = Some(first.clone());
            Place::On(s)
        }
        (Some(s), [line], points) if points.len() < 2 => {
            position.origin = points.first().cloned();
            position.along = Some(line.clone());
            Place::On(s)
        }
        (Some(s), [], [origin]) => {
            position.origin = Some(origin.clone());
            Place::On(s)
        }
        (Some(s), [], [origin, toward]) => {
            position.origin = Some(origin.clone());
            position.along = Some(toward.clone());
            Place::On(s)
        }
        (None, [first, second], []) => {
            position.along = Some(first.clone());
            Place::New(PlaneDef::TwoLines {
                first: first.clone(),
                second: second.clone(),
            })
        }
        (None, [line], [point]) => {
            position.origin = Some(point.clone());
            position.along = Some(line.clone());
            Place::New(PlaneDef::PointLine {
                point: point.clone(),
                line: line.clone(),
            })
        }
        (None, [], [first, second, third]) => {
            position.origin = Some(first.clone());
            position.along = Some(second.clone());
            Place::New(PlaneDef::ThreePoints {
                first: first.clone(),
                second: second.clone(),
                third: third.clone(),
            })
        }
        _ => return None,
    };
    // A plane that is there tells at once whether the positioning works;
    // when it does not, the plane is taken as before.
    if let Place::On(s) = &place {
        let plane = crate::build::support_plane(&cx.doc, &cx.build, s).ok()?;
        let body = crate::reference::final_body(&cx.build);
        crate::sketch_positioning::placed(&cx.doc, &cx.build, &body, Some(&position), plane)
            .ok()?;
    }
    Some((place, Some(position)))
}

impl Command for SketchCommand {
    fn id(&self) -> &'static str {
        "sketch"
    }

    fn prompt(&self) -> &'static str {
        match self.wanted() {
            SelFilter::RefLine if self.picks.is_empty() => "prompt_sketch_line1",
            SelFilter::RefLine => "prompt_sketch_line2",
            SelFilter::RefPoint => "prompt_sketch_point",
            SelFilter::RefCurve => "prompt_sketch_curve",
            _ => "prompt_sketch_plane",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(self.wanted()),
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some((place, positioning)) = from_selection(cx, &cx.selection.clone()) {
            open(cx, place, positioning);
            return Ok(Flow::Finish);
        }
        // A sketch selected before the command (it stays selected after
        // Finish Sketch) is not opened again: a new one is wanted.
        let sketches: Vec<SelItem> = cx
            .selection
            .iter()
            .filter(|i| matches!(i, SelItem::Feature(id) if cx.doc.sketch(*id).is_some()))
            .cloned()
            .collect();
        cx.selection.retain(|i| !sketches.contains(i));
        Ok(Flow::Continue)
    }

    fn settings(&self) -> ToolSettings {
        ToolSettings {
            rows: vec![Field {
                key: PLANE,
                value: FieldValue::Choice {
                    options: &PLANES,
                    selected: self.opening.plane,
                },
            }],
            more: vec![Field {
                key: TURN,
                value: FieldValue::Bool(self.opening.turn_view),
            }],
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            (PLANE, FieldValue::Choice { selected, .. }) if selected < PLANES.len() => {
                if self.opening.plane != selected {
                    self.opening.plane = selected;
                    self.picks.clear();
                }
                true
            }
            (TURN, FieldValue::Bool(on)) => {
                self.opening.turn_view = on;
                true
            }
            _ => false,
        }
    }

    fn remember(&self, memory: &mut ToolMemory) {
        memory.sketch_opening = self.opening;
    }

    fn holds_pick(&self) -> bool {
        !self.picks.is_empty()
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.opening.plane == 0 {
            if let SelItem::Feature(id) = item {
                if cx.doc.sketch(*id).is_some() {
                    cx.enter_sketch(*id);
                    return Flow::Finish;
                }
            }
            let Some(support) = Support::of_item(item) else {
                return Flow::Continue;
            };
            open(cx, Place::On(support), None);
            return Flow::Finish;
        }
        let Some(reference) = reference_of(item).filter(|r| !self.picks.contains(r)) else {
            return Flow::Continue;
        };
        self.picks.push(reference);
        cx.selection.push(item.clone());
        match self.plane() {
            Some(def) => {
                open(cx, Place::New(def), None);
                Flow::Finish
            }
            None => Flow::Continue,
        }
    }
}
