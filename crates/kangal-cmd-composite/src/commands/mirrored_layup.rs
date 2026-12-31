// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mirrored Layup: the plies of a layup again on the other side of a plane, as
//! for the left and the right half of a vehicle (docs/design/composites.md,
//! "A mirrored layup").

use super::feature::{self, Outcome};
use super::with_body::with_body;
use super::{chosen, own_body};
use crate::body::Body;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::Lang;
use crate::layup::{Layup, Mirrored};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FIRST: &str = "f_lmir_layup";
const PLANE: &str = "f_lmir_plane";
const SOLID: &str = "f_layup_solid";
const NOTE: &str = "f_lmir_note";

/// What came of the values, and from what.
struct Made {
    data: Layup,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<Solid>,
    /// 0 degrees in the middle of the picture.
    drawn: Overlay,
}

#[derive(Default)]
pub struct MirroredLayup {
    editing: Option<FeatureId>,
    first: Option<FeatureId>,
    plane: Option<Reference>,
    plane_pick: Option<Pick>,
    picks_plane: bool,
    /// The plies alone, without their solid.
    bare: bool,
    made: Option<Made>,
    refusal: Option<&'static str>,
}

impl MirroredLayup {
    /// `None`: it is a layup of its own.
    pub fn edit(id: FeatureId, data: &Layup) -> Option<MirroredLayup> {
        let own = data.mirrored.as_ref()?;
        Some(MirroredLayup {
            editing: Some(id),
            first: Some(own.layup),
            plane: Some(own.plane.clone()),
            bare: !data.solid,
            ..MirroredLayup::default()
        })
    }

    fn data(&self) -> Result<Layup, &'static str> {
        let layup = self.first.ok_or("err_layup_mirror_none")?;
        let plane = self.plane.clone().ok_or("err_layup_mirror_plane")?;
        Ok(Layup {
            // Those of the first one count.
            materials: Vec::new(),
            mirrored: Some(Mirrored { layup, plane }),
            solid: !self.bare,
            ..Layup::default()
        })
    }

    /// The kernel runs only when something changed.
    fn update(&mut self, cx: &Cx) {
        let data = match self.data() {
            Ok(data) => data,
            Err(_) => {
                self.made = None;
                return;
            }
        };
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.made.as_ref().is_some_and(|m| {
            let body = match (&m.input, &input) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            body && m.data == data
        });
        if same {
            return;
        }
        let (mut solid, mut drawn) = (None, Overlay::default());
        let made = with_body(cx, self.editing, &data, input.as_deref());
        let made = made.map(|(laid, body)| {
            if let Some((at, along)) = chosen::zero(&laid) {
                drawn.lines.push([at, along]);
                drawn.labels.push((along, "0°".into()));
            }
            let mesh = preview_mesh(&body.solid);
            solid = Some(body.solid);
            mesh
        });
        // Stopped: the last result stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.made = Some(Made {
            data,
            input,
            outcome: Outcome::of(made),
            solid,
            drawn,
        });
    }

    /// A layup that is there before this one.
    fn take_layup(&mut self, cx: &Cx, item: &SelItem) {
        let Some(id) = chosen::picked(cx, item) else {
            self.refusal = Some("err_layup_mirror_none");
            return;
        };
        let later = |me: FeatureId| id == me || cx.doc.is_downstream(id, me);
        let first = chosen::layup(cx, id).is_some_and(|l| l.mirrored.is_none() && !l.makes_core());
        if self.editing.is_some_and(later) {
            self.refusal = Some("err_ref_later");
        } else if !first {
            self.refusal = Some("err_layup_mirror_first");
        } else {
            (self.first, self.picks_plane) = (Some(id), true);
        }
    }
}

impl Command for MirroredLayup {
    fn id(&self) -> &'static str {
        "cmp_layup_mirror"
    }

    fn prompt(&self) -> &'static str {
        match self.picks_plane {
            true => "prompt_lmir_plane",
            false => "prompt_lmir_layup",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.picks_plane {
                true => SelFilter::Plane,
                false => SelFilter::TreeNode,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.editing.is_none() {
            if let Some(id) = chosen::first(cx) {
                self.take_layup(cx, &SelItem::Feature(id));
                // It was not picked, so it is no slip to be told.
                self.refusal = None;
            }
        }
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let plane = self.plane.as_ref();
        self.plane_pick = plane.map(|r| crate::transformation::pick_of(cx, r));
        self.update(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let slot = |filled, active| FieldValue::Slot { filled, active };
        let first = self.first.map(Pick::Feature);
        let mut out = vec![
            row(FIRST, slot(first, !self.picks_plane)),
            row(PLANE, slot(self.plane_pick, self.picks_plane)),
            row(SOLID, FieldValue::Bool(!self.bare)),
        ];
        let failure = self.made.as_ref().and_then(|m| m.outcome.failure());
        out.extend(feature::note_row(NOTE, failure));
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let failure = self.made.as_ref().and_then(|m| m.outcome.failure());
        feature::note_text(key, NOTE, failure, lang)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (FIRST, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.first = None;
                }
                self.picks_plane = !active;
            }
            (PLANE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.plane = None;
                }
                self.picks_plane = active;
            }
            (SOLID, FieldValue::Bool(on)) => self.bare = !on,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refusal = None;
        if self.picks_plane {
            self.plane = crate::transformation::reference_of(item);
        } else {
            self.take_layup(cx, item);
        }
        self.sync(cx);
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refusal.take()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.made.as_ref()?.outcome.made().cloned()
    }

    /// The preview is the whole changed body.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        own_body::body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&Solid> {
        self.made.as_ref()?.solid.as_ref()
    }

    fn overlay(&self) -> Overlay {
        (self.made.as_ref()).map_or_else(Overlay::default, |m| m.drawn.clone())
    }

    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.first.is_some() || self.plane.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let data = self.data()?;
        self.update(cx);
        if let Some(made) = &self.made {
            made.outcome.ready()?;
        }
        let kind = FeatureKind::Layup(Box::new(data));
        feature::commit(cx, self.editing, "Layup", kind);
        Ok(Flow::Finish)
    }
}
