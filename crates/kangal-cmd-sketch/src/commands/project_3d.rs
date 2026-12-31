// SPDX-License-Identifier: AGPL-3.0-or-later
//! Project 3D Elements, Intersect 3D Elements and Project 3D Silhouette
//! Edges (the 3D Geometry
//! group of the Sketcher): one tool with three modes, a dialog with one
//! selection box that takes several elements (docs/design/sketch-projection.md).
//! What a source gives is `crate::projection`; this is the dialog around it.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::Reference;
use crate::naming::SubName;
use crate::projection;
use crate::sketch::{ElementRole, LinkKind, SketchEntity};

const BOX: &str = "f_p3d_elements";
const NOTE: &str = "f_p3d_state";

/// One picked element and the sketch geometry it gives (a face: its
/// boundary edges; a face that is cut twice: both curves).
struct Held {
    item: SelItem,
    /// What the box shows for it.
    pick: Option<Pick>,
    made: Vec<(Reference, SketchEntity)>,
}

pub struct Project3d {
    kind: LinkKind,
    held: Vec<Held>,
    /// Why the last pick gave nothing (or less than asked), an i18n key.
    refused: Option<&'static str>,
}

impl Project3d {
    pub fn new(kind: LinkKind) -> Self {
        Project3d {
            kind,
            held: Vec::new(),
            refused: None,
        }
    }

    /// What `item` gives in the edited sketch, or why it gives nothing.
    fn make(
        &self,
        cx: &Cx,
        item: &SelItem,
    ) -> Result<Vec<(Reference, SketchEntity)>, &'static str> {
        let sketch = cx.active_sketch.ok_or("err_p3d_kind")?;
        let source = crate::transformation::reference_of(item).ok_or("err_p3d_kind")?;
        // Project takes a face as its boundary edges; a whole sketch stands
        // for its elements.
        let sources = match (&source, self.kind) {
            (Reference::Plane(id), _) if cx.doc.sketch(*id).is_some() => {
                projection::sketch_elements(&cx.doc, *id)
            }
            (Reference::Sub(SubName::Face(face)), LinkKind::Projection) => {
                let edges = projection::face_edges(&cx.build, sketch, face);
                if edges.is_empty() {
                    return Err("err_p3d_after");
                }
                edges
            }
            _ => vec![source],
        };
        let mut made = Vec::new();
        let mut first_error = None;
        for s in sources {
            match projection::make_all(&cx.doc, &cx.build, sketch, self.kind, &s) {
                Ok(curves) => made.extend(curves.into_iter().map(|c| (s.clone(), c))),
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        // A face whose edges partly project: the others are taken (the
        // note then says that some were not).
        match first_error {
            Some(e) if made.is_empty() => Err(e),
            _ => Ok(made),
        }
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) {
        // A picked element again leaves the box (a toggle).
        if let Some(i) = self.held.iter().position(|h| h.item == *item) {
            self.held.remove(i);
            self.refused = None;
            return;
        }
        let sketch = cx.active_sketch;
        let source = crate::transformation::reference_of(item);
        let face_refused = |made: &[(Reference, SketchEntity)]| {
            // Tell the user when a face gave only some of its edges.
            matches!(
                (&source, self.kind),
                (Some(Reference::Sub(SubName::Face(face))), LinkKind::Projection)
                    if sketch.is_some_and(|s| projection::face_edges(&cx.build, s, face).len() > made.len())
            )
        };
        match self.make(cx, item) {
            Ok(made) => {
                self.refused = face_refused(&made).then_some("err_p3d_some_edges");
                self.held.push(Held {
                    item: item.clone(),
                    pick: crate::measure::pick_of(cx, item),
                    made,
                });
            }
            Err(e) => self.refused = Some(e),
        }
    }

    fn select_note(&self) -> &'static str {
        match self.kind {
            LinkKind::Projection => "p3d_select",
            LinkKind::Intersection => "x3d_select",
            LinkKind::Silhouette => "s3d_select",
        }
    }
}

impl Command for Project3d {
    fn id(&self) -> &'static str {
        match self.kind {
            LinkKind::Projection => "project_3d",
            LinkKind::Intersection => "intersect_3d",
            LinkKind::Silhouette => "silhouette_3d",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.kind {
            LinkKind::Projection => "prompt_project_3d",
            LinkKind::Intersection => "prompt_intersect_3d",
            LinkKind::Silhouette => "prompt_silhouette_3d",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.kind {
                LinkKind::Projection => SelFilter::Project3d,
                LinkKind::Intersection => SelFilter::Intersect3d,
                LinkKind::Silhouette => SelFilter::Face,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if cx.active_sketch.is_none() {
            return Err("err_no_sketch");
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let filled = match &self.held[..] {
            [] => None,
            [one] => one.pick,
            many => Some(Pick::Several(many.len())),
        };
        vec![
            Field {
                key: BOX,
                value: FieldValue::Slot {
                    filled,
                    active: true,
                },
            },
            Field {
                key: NOTE,
                value: FieldValue::Info(match (self.refused, self.held.is_empty()) {
                    (Some(e), _) => e,
                    (None, true) => self.select_note(),
                    (None, false) => "p3d_ready",
                }),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (BOX, FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.held.clear();
            self.refused = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.take(cx, item);
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        self.held.iter().map(|h| h.item.clone()).collect()
    }

    /// The other mode takes over what the box holds, as far as it suits it.
    fn adopt(&mut self, cx: &mut Cx, items: Vec<SelItem>) {
        for item in items {
            if cx.accepts(self.request().pick.unwrap_or(SelFilter::Project3d), &item) {
                self.take(cx, &item);
            }
        }
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        self.held
            .iter()
            .flat_map(|h| h.made.iter().map(|m| m.1.clone()))
            .collect()
    }

    /// OK: the elements, each linked to its source, in one undo step.
    /// Nothing picked: nothing to do, not an error.
    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(sketch) = cx.active_sketch else {
            return Ok(Flow::Finish);
        };
        if self.held.is_empty() {
            return Ok(Flow::Finish);
        }
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch) {
            for (source, curve) in self.held.iter().flat_map(|h| h.made.iter()) {
                let id = s.add_linked(curve.clone(), role, self.kind, source.clone());
                if crate::projection::is_plane_line(self.kind, curve) {
                    s.set_infinite(id);
                }
            }
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
