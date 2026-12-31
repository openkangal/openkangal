// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thick Surface (Part Design): the ThickSurface Definition dialog (made by `cargo xtask new-tool`).
//! The dialog takes the surface, the two offsets, the direction and faces with offsets of their own; the preview shows the slab with the body (docs/design/cutting-tools.md).
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.

use super::feature::{self, Outcome};
use super::own_body::body;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::cutting::{Corners, FaceOffsets, ThickSurface};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::naming::SubName;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FIRST: &str = "f_pd_thick_surface_first";
const SECOND: &str = "f_pd_thick_surface_second";
const SURFACE: &str = "f_pd_thick_surface_surface";
const NOTE: &str = "f_pd_thick_surface_state";
const FLIP: &str = "f_pd_thick_surface_flip";
const CORNERS: &str = "f_pd_thick_surface_corners";
/// The words of [`Corners::ALL`].
const CORNER_WORDS: [&str; 3] = [
    "w_thick_corners_open",
    "w_thick_corners_mitred",
    "w_thick_corners_round",
];
const OTHERS: &str = "f_pd_thick_surface_others";
const OTHER_FIRST: &str = "f_pd_thick_surface_other_first";
const OTHER_SECOND: &str = "f_pd_thick_surface_other_second";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Surface,
    Others,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: ThickSurface,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The ThickSurface Definition dialog; also used to redefine one.
pub struct ThickSurfaceCommand {
    editing: Option<FeatureId>,
    data: ThickSurface,
    active: Active,
    /// The offsets the next face with its own gets, when they were typed.
    next: [Option<f64>; 2],
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 2],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl Default for ThickSurfaceCommand {
    fn default() -> Self {
        ThickSurfaceCommand {
            editing: None,
            data: ThickSurface::new(),
            active: Active::Surface,
            next: [None; 2],
            filled: [None; 2],
            refused: None,
            computed: None,
        }
    }
}

impl ThickSurfaceCommand {
    pub fn edit(id: FeatureId, data: &ThickSurface) -> Self {
        ThickSurfaceCommand {
            editing: Some(id),
            data: data.clone(),
            ..ThickSurfaceCommand::default()
        }
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        items.extend(
            self.data
                .surface
                .as_ref()
                .and_then(crate::transformation::item_of),
        );
        if let Some(feature) = self.on() {
            items.extend(self.data.others.iter().map(|o| SelItem::Sub {
                feature,
                name: SubName::Face(o.face),
            }));
        }
        cx.selection = items;
    }

    /// The feature the surface is the result of.
    fn on(&self) -> Option<FeatureId> {
        self.data.references().next()
    }

    /// The offsets of the rows for faces with their own: the last such
    /// face's, else what the next one gets.
    fn other_offsets(&self) -> [f64; 2] {
        match self.data.others.last() {
            Some(o) => [o.first, o.second],
            None => [
                self.next[0].unwrap_or(self.data.first),
                self.next[1].unwrap_or(self.data.second),
            ],
        }
    }

    /// A face into the box of faces with their own offsets, or out of it.
    /// Without a surface yet, its surface is taken too.
    fn pick_other(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let SelItem::Sub {
            feature,
            name: SubName::Face(face),
        } = item
        else {
            return Err("err_thick_surface_other".into());
        };
        if self.data.surface.is_none() {
            self.data.surface = crate::cutting::whole(cx, item);
        }
        if self.on() != Some(*feature) {
            return Err("err_thick_surface_face".into());
        }
        match self.data.others.iter().position(|o| o.face == *face) {
            Some(k) => {
                self.data.others.remove(k);
            }
            None => {
                let [first, second] = self.other_offsets();
                self.data.others.push(FaceOffsets {
                    face: *face,
                    first,
                    second,
                });
            }
        }
        Ok(())
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    /// What is missing before the kernel can run: the i18n key. An empty
    /// box is only "missing"; what the kernel refuses comes back as
    /// `Outcome::Failed` from `update`, in words.
    fn check(&self) -> Result<(), &'static str> {
        if self.data.surface.is_none() {
            return Err("err_pd_thick_surface_no_surface");
        }
        Ok(())
    }

    /// Brings the result up to date; the kernel runs only when the data or
    /// the body before the feature changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let mut solid = None;
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            Ok(()) => {
                let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
                // The preview is the body with the new solid added.
                Outcome::noted(
                    crate::cutting::thick_tool(
                        &cx.doc,
                        &cx.build,
                        &self.data,
                        self.editing,
                        &body_of,
                    )
                    .and_then(|tool| match input.as_deref() {
                        None => Ok((tool, None)),
                        Some(body) => {
                            let mut note = None;
                            crate::effect::noted(
                                &cx.doc,
                                kangal_kernel::boolean::Operation::Unite,
                                body,
                                &tool,
                                &mut note,
                            )?
                            .map(|whole| (whole, note))
                            .ok_or_else(|| "err_bool_result".into())
                        }
                    }),
                )
                .map(|body| {
                    let mesh = preview_mesh(&body.solid);
                    solid = Some(body.solid);
                    mesh
                })
            }
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
        });
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        match self.active {
            Active::Surface => {
                if let Some(r) = crate::cutting::whole(cx, item) {
                    self.data.surface = if self.data.surface.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                    // They were faces of the surface before.
                    self.data.others.clear();
                }
            }
            Active::Others => self.pick_other(cx, item)?,
        }
        Ok(())
    }
}

impl Command for ThickSurfaceCommand {
    fn id(&self) -> &'static str {
        "pd_thick_surface"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Surface => "prompt_pd_thick_surface_surface",
            Active::Others => "prompt_pd_thick_surface_others",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            // A wrong kind of pick is refused by the build, in words.
            pick: Some(match self.active {
                Active::Surface => SelFilter::Wireframe,
                Active::Others => SelFilter::Face,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: FIRST,
                value: FieldValue::Length(self.data.first),
            },
            Field {
                key: SECOND,
                value: FieldValue::Length(self.data.second),
            },
            Field {
                key: SURFACE,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Surface,
                },
            },
        ];
        rows.push(Field {
            key: FLIP,
            value: FieldValue::Bool(self.data.flip),
        });
        let of = |c: &Corners| *c == self.data.corners;
        rows.push(Field {
            key: CORNERS,
            value: FieldValue::Choice {
                options: &CORNER_WORDS,
                selected: Corners::ALL.iter().position(of).unwrap_or(0),
            },
        });
        rows.push(Field {
            key: OTHERS,
            value: FieldValue::Slot {
                filled: self.filled[1],
                active: self.active == Active::Others,
            },
        });
        if self.active == Active::Others || !self.data.others.is_empty() {
            let [first, second] = self.other_offsets();
            for (key, v) in [(OTHER_FIRST, first), (OTHER_SECOND, second)] {
                rows.push(Field {
                    key,
                    value: FieldValue::Length(v),
                });
            }
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [
            (self.data.surface.as_ref()).map(|r| crate::transformation::pick_of(cx, r)),
            match (self.on(), self.data.others.as_slice()) {
                (_, []) | (None, _) => None,
                (Some(_), [one]) => Some(Pick::Face(one.face)),
                (Some(_), several) => Some(Pick::Several(several.len())),
            },
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (FIRST, FieldValue::Length(v)) => self.data.first = v,
            (SECOND, FieldValue::Length(v)) => self.data.second = v,
            (SURFACE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.surface = None;
                    self.data.others.clear();
                }
                if active {
                    self.active = Active::Surface;
                }
            }
            (OTHERS, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.others.clear();
                }
                if active {
                    self.active = Active::Others;
                }
            }
            (OTHER_FIRST, FieldValue::Length(v)) => {
                self.next[0] = Some(v);
                if let Some(last) = self.data.others.last_mut() {
                    last.first = v;
                }
            }
            (OTHER_SECOND, FieldValue::Length(v)) => {
                self.next[1] = Some(v);
                if let Some(last) = self.data.others.last_mut() {
                    last.second = v;
                }
            }
            (FLIP, FieldValue::Bool(v)) => self.data.flip = v,
            (CORNERS, FieldValue::Choice { selected, .. }) => {
                self.data.corners = Corners::ALL.get(selected).copied().unwrap_or_default();
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.pick_item(cx, item).err();
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        self.data.surface.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "ThickSurface",
            FeatureKind::ThickSurface(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
