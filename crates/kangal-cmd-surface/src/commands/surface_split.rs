// SPDX-License-Identifier: AGPL-3.0-or-later
//! Split (Part Design): the Split Definition dialog (made by `cargo xtask new-tool`).
//! The dialog takes the element to cut, the cutting elements (a list)
//! and the side each keeps; the preview shows the kept piece
//! (docs/design/cutting-tools.md). Other side acts on the current cutting
//! element (the last picked, or the one chosen by number); Keep both sides
//! makes a second Split keeping the other side of every cutting element.
//!
//! Pieces to keep takes clicks on the pieces themselves, or on the ring in
//! the middle of each: a click keeps a piece, another one lets it go. While
//! it is empty the sides decide.
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.

use super::feature::{self, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::cut_pieces::{at_point, cut_pieces, meant, CutPiece};
use crate::cutting::SurfaceSplit;
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const ELEMENT: &str = "f_gsd_split_element";
const CUTTER: &str = "f_gsd_split_cutter";
const PIECES: &str = "f_gsd_split_pieces";
const NOTE: &str = "f_gsd_split_state";
const OTHER: &str = "f_gsd_split_other";
const CURRENT: &str = "f_gsd_split_current";
const BOTH: &str = "f_gsd_split_both";
const EXTEND: &str = "f_gsd_split_extend";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Element,
    Cutter,
    /// The pieces to keep.
    Pieces,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: SurfaceSplit,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// Every piece the cuts leave, once one is to be chosen.
    pieces: Option<Result<Vec<CutPiece>, Failure>>,
}

/// The Split Definition dialog; also used to redefine one.
pub struct SurfaceSplitCommand {
    editing: Option<FeatureId>,
    data: SurfaceSplit,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 2],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
    /// The cutting element Other side acts on (an index into the list).
    current: usize,
    /// Keep both sides: OK also makes the Split of the other sides (a new
    /// Split only; the dialog's own state, not stored).
    both: bool,
}

impl Default for SurfaceSplitCommand {
    fn default() -> Self {
        SurfaceSplitCommand {
            editing: None,
            data: SurfaceSplit::new(),
            active: Active::Element,
            filled: [None; 2],
            refused: None,
            computed: None,
            current: 0,
            both: false,
        }
    }
}

impl SurfaceSplitCommand {
    pub fn edit(id: FeatureId, data: &SurfaceSplit) -> Self {
        SurfaceSplitCommand {
            editing: Some(id),
            data: data.clone(),
            ..SurfaceSplitCommand::default()
        }
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        items.extend(
            self.data
                .element
                .as_ref()
                .and_then(crate::transformation::item_of),
        );
        for (r, _) in self.data.cuts() {
            items.extend(crate::transformation::item_of(&r));
        }
        cx.selection = items;
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        let pieces = || match self.computed.as_ref()?.pieces.as_ref()? {
            Err(why) => Some(why),
            Ok(_) => None,
        };
        (self.refused.as_ref())
            .or(self.outcome().failure())
            .or_else(pieces)
    }

    /// The pieces shown to choose from.
    fn pieces(&self) -> &[CutPiece] {
        let made = self.computed.as_ref().and_then(|c| c.pieces.as_ref());
        made.and_then(|p| p.as_ref().ok())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Keeps piece `k` or lets it go.
    fn turn(&mut self, k: usize) {
        let Some(mark) = self.pieces().get(k).map(|p| p.mark.clone()) else {
            return;
        };
        let stands = |own: &crate::cutting::SplitPiece| meant(self.pieces(), own) == Some(k);
        match self.data.pieces.iter().position(stands) {
            Some(i) => {
                self.data.pieces.remove(i);
            }
            None => self.data.pieces.push(mark),
        }
    }

    /// What is missing before the kernel can run: the i18n key. An empty
    /// box is only "missing"; what the kernel refuses comes back as
    /// `Outcome::Failed` from `update`, in words.
    fn check(&self) -> Result<(), &'static str> {
        if self.data.element.is_none() {
            return Err("err_gsd_split_no_element");
        }
        if self.data.cutter.is_none() {
            return Err("err_gsd_split_no_cutter");
        }
        Ok(())
    }

    /// Brings the result up to date; the kernel runs only when the data or
    /// the body before the feature changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let wants = self.active == Active::Pieces || !self.data.pieces.is_empty();
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && (c.pieces.is_some() || !wants)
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
                Outcome::of(crate::cutting::surface_split(
                    &cx.doc,
                    &cx.build,
                    &self.data,
                    self.editing,
                    &body_of,
                ))
                .map(|body| {
                    let mesh = preview_mesh(&body.solid);
                    solid = Some(body.solid);
                    mesh
                })
            }
        };
        let pieces = (wants && self.check().is_ok()).then(|| {
            // The cuts are the same whatever is kept of them.
            let before = self.computed.as_ref().filter(|c| {
                let bare = |x: &SurfaceSplit| SurfaceSplit {
                    pieces: Vec::new(),
                    other_side: false,
                    ..x.clone()
                };
                bare(&c.data) == bare(&self.data)
            });
            match before.and_then(|c| c.pieces.clone()) {
                Some(Ok(pieces)) => Ok(pieces),
                _ => {
                    let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
                    cut_pieces(&cx.doc, &cx.build, &self.data, self.editing, &body_of)
                }
            }
        });
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
            pieces,
        });
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        match self.active {
            Active::Element => {
                if let Some(r) = crate::cutting::whole(cx, item) {
                    self.data.pieces.clear();
                    self.data.element = if self.data.element.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                }
            }
            Active::Cutter => {
                // A list: a pick adds a cutting element (keeping its own
                // side), a second pick takes it out.
                if let Some(r) = crate::cutting::whole(cx, item) {
                    let mut cuts = self.data.cuts();
                    match cuts.iter().position(|(c, _)| *c == r) {
                        Some(i) => {
                            cuts.remove(i);
                            self.current = cuts.len().saturating_sub(1);
                        }
                        None => {
                            cuts.push((r, false));
                            self.current = cuts.len() - 1;
                        }
                    }
                    self.data.set_cuts(&cuts);
                    self.data.pieces.clear();
                    // The list stays active for more cutting elements.
                    return Ok(());
                }
            }
            Active::Pieces => {
                let on_element = match item {
                    SelItem::Sub { feature, .. } => Some(*feature),
                    SelItem::Feature(id) => Some(*id),
                    _ => None,
                };
                let element = (self.data.element.iter()).flat_map(|r| r.features()).last();
                let at = cx.pick_at.filter(|_| on_element == element);
                let k = at.and_then(|p| at_point(self.pieces(), p));
                self.turn(k.ok_or("err_gsd_split_piece_click")?);
                return Ok(());
            }
        }
        self.advance();
        Ok(())
    }

    /// After a pick fills the active box, the next empty box becomes
    /// active (wrapping round), so the dialog moves on; with every
    /// box full the active one stays.
    fn advance(&mut self) {
        let order = [Active::Element, Active::Cutter];
        let empty = |a: Active, s: &Self| match a {
            Active::Element => s.data.element.is_none(),
            Active::Cutter => s.data.cutter.is_none(),
            Active::Pieces => false,
        };
        if empty(self.active, self) {
            return;
        }
        let at = order.iter().position(|a| *a == self.active).unwrap_or(0);
        if let Some(next) = order[at + 1..]
            .iter()
            .chain(&order[..at])
            .copied()
            .find(|a| empty(*a, self))
        {
            self.active = next;
        }
    }
}

impl Command for SurfaceSplitCommand {
    fn id(&self) -> &'static str {
        "gsd_split"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Element => "prompt_gsd_split_element",
            Active::Cutter => "prompt_gsd_split_cutter",
            Active::Pieces => "prompt_gsd_split_pieces",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            // A wrong kind of pick is refused by the build, in words.
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: ELEMENT,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Element,
                },
            },
            Field {
                key: CUTTER,
                value: FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Cutter,
                },
            },
        ];
        let kept = self.data.pieces.len();
        rows.push(Field {
            key: PIECES,
            value: FieldValue::Slot {
                filled: (kept > 0).then_some(Pick::Several(kept)),
                active: self.active == Active::Pieces,
            },
        });
        let cuts = self.data.cuts();
        if cuts.len() > 1 && kept == 0 {
            rows.push(Field {
                key: CURRENT,
                value: FieldValue::Integer {
                    value: self.current.min(cuts.len() - 1) as i64 + 1,
                    min: 1,
                    max: cuts.len() as i64,
                },
            });
        }
        if kept == 0 {
            rows.push(Field {
                key: OTHER,
                value: FieldValue::Bool(
                    cuts.get(self.current.min(cuts.len().saturating_sub(1)))
                        .map_or(self.data.other_side, |c| c.1),
                ),
            });
        }
        rows.push(Field {
            key: EXTEND,
            value: FieldValue::Bool(!self.data.as_it_is),
        });
        if self.editing.is_none() && kept == 0 {
            rows.push(Field {
                key: BOTH,
                value: FieldValue::Bool(self.both),
            });
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [
            self.data
                .element
                .as_ref()
                .map(|r| crate::transformation::pick_of(cx, r)),
            match self.data.cuts().as_slice() {
                [] => None,
                [(r, _)] => Some(crate::transformation::pick_of(cx, r)),
                many => Some(Pick::Several(many.len())),
            },
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (ELEMENT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.element = None;
                    self.data.pieces.clear();
                }
                if active {
                    self.active = Active::Element;
                }
            }
            (CUTTER, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.set_cuts(&[]);
                    self.data.pieces.clear();
                    self.current = 0;
                }
                if active {
                    self.active = Active::Cutter;
                }
            }
            (PIECES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.pieces.clear();
                }
                if active {
                    self.active = Active::Pieces;
                }
            }
            (OTHER, FieldValue::Bool(v)) => {
                let mut cuts = self.data.cuts();
                match cuts.len() {
                    0 => self.data.other_side = v,
                    n => {
                        cuts[self.current.min(n - 1)].1 = v;
                        self.data.set_cuts(&cuts);
                    }
                }
            }
            (CURRENT, FieldValue::Integer { value, .. }) => {
                let n = self.data.cuts().len().max(1);
                self.current = (value.max(1) as usize - 1).min(n - 1);
            }
            (BOTH, FieldValue::Bool(v)) => self.both = v,
            (EXTEND, FieldValue::Bool(v)) => self.data.as_it_is = !v,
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

    /// A ring on every piece to click it by, a point on those kept.
    fn overlay(&self) -> Overlay {
        if self.active != Active::Pieces {
            return Overlay::default();
        }
        let at = |k: usize| glam::DVec3::from(self.pieces()[k].mark.at);
        let kept = (self.data.pieces.iter()).filter_map(|m| meant(self.pieces(), m));
        Overlay {
            points: kept.map(at).collect(),
            handles: (0..self.pieces().len()).map(at).collect(),
            ..Default::default()
        }
    }

    fn click_handle(&mut self, _cx: &mut Cx, index: usize) -> bool {
        let taken = self.active == Active::Pieces && index < self.pieces().len();
        if taken {
            self.refused = None;
            self.turn(index);
        }
        taken
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        self.data.element.is_some() || self.data.cutter.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let kind = FeatureKind::SurfaceSplit(self.data.clone());
        let editing = self.editing;
        // A new Split hides its inputs.
        let hide = crate::cutting::hidden_inputs(&kind);
        // Keep both sides: the other sides as a second Split, which must
        // work too (checked before anything is committed).
        let second = (editing.is_none() && self.both && self.data.pieces.is_empty())
            .then(|| self.data.other_sides());
        if let Some(other) = &second {
            let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
            crate::cutting::surface_split(&cx.doc, &cx.build, other, None, &body_of)
                .map_err(|e| e.key)?;
        }
        feature::commit_with(cx, editing, "Split", |cx| {
            if editing.is_none() {
                for id in hide {
                    if let Some(f) = cx.doc.feature_mut(id) {
                        f.hidden = true;
                    }
                }
            }
            kind
        });
        if let Some(other) = second {
            cx.doc.add("Split", FeatureKind::SurfaceSplit(other));
        }
        Ok(Flow::Finish)
    }
}
