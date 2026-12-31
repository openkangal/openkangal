// SPDX-License-Identifier: AGPL-3.0-or-later
//! Close Surface (Part Design): the CloseSurface Definition dialog (made by `cargo xtask new-tool`).
//! The dialog takes the surface to fill; the preview shows the filled solid with the body (docs/design/cutting-tools.md).
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.

use super::feature::{self, Outcome};
use super::own_body::body;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::cutting::CloseSurface;
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const SURFACE: &str = "f_pd_close_surface_surface";
const NOTE: &str = "f_pd_close_surface_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Surface,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: CloseSurface,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The CloseSurface Definition dialog; also used to redefine one.
pub struct CloseSurfaceCommand {
    editing: Option<FeatureId>,
    data: CloseSurface,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 1],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl Default for CloseSurfaceCommand {
    fn default() -> Self {
        CloseSurfaceCommand {
            editing: None,
            data: CloseSurface::new(),
            active: Active::Surface,
            filled: [None; 1],
            refused: None,
            computed: None,
        }
    }
}

impl CloseSurfaceCommand {
    pub fn edit(id: FeatureId, data: &CloseSurface) -> Self {
        CloseSurfaceCommand {
            editing: Some(id),
            data: data.clone(),
            ..CloseSurfaceCommand::default()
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
        cx.selection = items;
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
            return Err("err_pd_close_surface_no_surface");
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
                    crate::cutting::close_tool(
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
                }
            }
        }
        Ok(())
    }
}

impl Command for CloseSurfaceCommand {
    fn id(&self) -> &'static str {
        "pd_close_surface"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Surface => "prompt_pd_close_surface_surface",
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
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: SURFACE,
            value: FieldValue::Slot {
                filled: self.filled[0],
                active: self.active == Active::Surface,
            },
        }];
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [self
            .data
            .surface
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r))];
        self.update(cx);
    }

    #[allow(clippy::single_match)]
    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (SURFACE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.surface = None;
                }
                if active {
                    self.active = Active::Surface;
                }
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
            "CloseSurface",
            FeatureKind::CloseSurface(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
