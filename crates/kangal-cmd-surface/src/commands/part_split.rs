// SPDX-License-Identifier: AGPL-3.0-or-later
//! Split (Part Design): the Split Definition dialog (made by `cargo xtask new-tool`).
//! The dialog takes the splitting elements and the side to keep, or keeps every piece in a body of its own (docs/adr/0013-several-bodies.md); the preview shows what is kept (docs/design/cutting-tools.md).
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.

use super::feature::{self, Outcome};
use super::own_body::body;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::cutting::Split;
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::pieces::{self, SplitTool, MORE_TOOLS};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const CUTTER: &str = "f_pd_split_cutter";
const NOTE: &str = "f_pd_split_state";
const OTHER: &str = "f_pd_split_other";
const MORE: &str = "f_pd_split_more";
const ALL: &str = "f_pd_split_all";
const GAP: &str = "f_pd_split_gap";
/// The other side of each element of the second box.
const OTHERS: [&str; MORE_TOOLS] = [
    "f_pd_split_other_1",
    "f_pd_split_other_2",
    "f_pd_split_other_3",
    "f_pd_split_other_4",
];

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Cutter,
    More,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: Split,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// The keys of the pieces, when all are kept.
    found: Vec<Vec<u32>>,
}

/// The Split Definition dialog; also used to redefine one.
pub struct SplitCommand {
    editing: Option<FeatureId>,
    data: Split,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 1],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl Default for SplitCommand {
    fn default() -> Self {
        SplitCommand {
            editing: None,
            data: Split::new(),
            active: Active::Cutter,
            filled: [None; 1],
            refused: None,
            computed: None,
        }
    }
}

impl SplitCommand {
    pub fn edit(id: FeatureId, data: &Split) -> Self {
        SplitCommand {
            editing: Some(id),
            data: data.clone(),
            ..SplitCommand::default()
        }
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        items.extend(
            self.data
                .cutter
                .as_ref()
                .and_then(crate::transformation::item_of),
        );
        let more = self.data.more.iter();
        items.extend(more.filter_map(|t| crate::transformation::item_of(&t.cutter)));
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
        if self.data.cutter.is_none() {
            return Err("err_pd_split_no_cutter");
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
        let mut found = Vec::new();
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            Ok(()) => {
                let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
                let input = input.as_deref();
                let (doc, build) = (&cx.doc, &cx.build);
                if self.data.all {
                    let all =
                        pieces::cut_all(doc, build, &self.data, self.editing, input, &body_of);
                    let own = self.data.own_key();
                    let all = all.and_then(|all| match all.iter().any(|f| f.behind == own) {
                        true => Ok(all),
                        false => Err("err_pd_split_own_gone".into()),
                    });
                    Outcome::of(all).map(|all| {
                        let mut mesh = Mesh::default();
                        for piece in all {
                            let part = preview_mesh(&piece.body.solid);
                            mesh.tris.extend(part.tris);
                            mesh.edges.extend(part.edges);
                            mesh.edge_of.extend(part.edge_of);
                            mesh.exact.extend(part.exact);
                            if piece.behind == own {
                                solid = Some(piece.body.solid);
                            }
                            found.push(piece.behind);
                        }
                        mesh
                    })
                } else {
                    let (data, note) = (&self.data, &mut None);
                    let made = crate::cutting::split_noted(
                        doc,
                        build,
                        data,
                        self.editing,
                        input,
                        &body_of,
                        note,
                    );
                    Outcome::of(made).map(|body| {
                        let mesh = preview_mesh(&body.solid);
                        solid = Some(body.solid);
                        mesh
                    })
                }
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
            found,
        });
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        match self.active {
            Active::Cutter => {
                if let Some(r) = crate::cutting::whole(cx, item) {
                    self.data.cutter = if self.data.cutter.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                }
            }
            Active::More => {
                let more = &mut self.data.more;
                let Some(cutter) = crate::cutting::whole(cx, item) else {
                    return Ok(());
                };
                if let Some(at) = more.iter().position(|t| t.cutter == cutter) {
                    more.remove(at);
                } else if more.len() == MORE_TOOLS {
                    return Err("err_pd_split_many".into());
                } else {
                    let id = more.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                    more.push(SplitTool {
                        id,
                        cutter,
                        other_side: false,
                    });
                }
            }
        }
        Ok(())
    }
}

impl Command for SplitCommand {
    fn id(&self) -> &'static str {
        "pd_split"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Cutter => "prompt_pd_split_cutter",
            Active::More => "prompt_pd_split_more",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            // A wrong kind of pick is refused by the build, in words.
            pick: Some(match self.active {
                Active::Cutter | Active::More => SelFilter::Wireframe,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: CUTTER,
            value: FieldValue::Slot {
                filled: self.filled[0],
                active: self.active == Active::Cutter,
            },
        }];
        rows.push(Field {
            key: OTHER,
            value: FieldValue::Bool(self.data.other_side),
        });
        let more = &self.data.more;
        rows.push(Field {
            key: MORE,
            value: FieldValue::Slot {
                filled: (!more.is_empty()).then_some(Pick::Several(more.len())),
                active: self.active == Active::More,
            },
        });
        rows.extend(more.iter().zip(OTHERS).map(|(t, key)| Field {
            key,
            value: FieldValue::Bool(t.other_side),
        }));
        rows.push(Field {
            key: ALL,
            value: FieldValue::Bool(self.data.all),
        });
        if self.data.all {
            rows.push(Field {
                key: GAP,
                value: FieldValue::Length(self.data.gap),
            });
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [self
            .data
            .cutter
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r))];
        self.update(cx);
    }

    #[allow(clippy::single_match)]
    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (CUTTER, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.cutter = None;
                }
                if active {
                    self.active = Active::Cutter;
                }
            }
            (OTHER, FieldValue::Bool(v)) => self.data.other_side = v,
            (MORE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.more.clear();
                }
                if active {
                    self.active = Active::More;
                }
            }
            (ALL, FieldValue::Bool(v)) => self.data.all = v,
            (GAP, FieldValue::Length(v)) => self.data.gap = v,
            (key, FieldValue::Bool(v)) => {
                let at = OTHERS.iter().position(|k| *k == key);
                if let Some(t) = at.and_then(|i| self.data.more.get_mut(i)) {
                    t.other_side = v;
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
        self.data.cutter.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let before = self.editing.and_then(|id| match &cx.doc.feature(id)?.kind {
            FeatureKind::Split(before) => Some(before.clone()),
            _ => None,
        });
        let kind = FeatureKind::Split(self.data.clone());
        let id = feature::commit(cx, self.editing, "Split", kind);
        let found = self.computed.as_ref().map_or(&[][..], |c| &c.found[..]);
        cx.doc.settle_pieces(id, before.as_ref(), found);
        Ok(Flow::Finish)
    }
}
