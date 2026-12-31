// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trim (Part Design): the Trim Definition dialog (made by `cargo xtask new-tool`).
//! The dialog takes two or more surfaces or curves and the side each keeps; the preview shows what they make
//! (docs/design/cutting-tools.md, surface-options.md §13).
//!
//! Curves can be trimmed piece by piece too: Pieces to keep takes clicks on
//! them, or on the ring in the middle of each, and Outline keeps the line
//! round all of them.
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
use crate::cutting::{Trim, TrimNext, TrimPieces};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FIRST: &str = "f_gsd_trim_first";
const SECOND: &str = "f_gsd_trim_second";
const NEXT: &str = "f_gsd_trim_next";
const CUT: &str = "f_gsd_trim_cut";
const PIECES: &str = "f_gsd_trim_pieces";
const OUTLINE: &str = "f_gsd_trim_outline";
const NOTE: &str = "f_gsd_trim_state";
const OTHER_FIRST: &str = "f_gsd_trim_other_first";
const OTHER_SECOND: &str = "f_gsd_trim_other_second";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    First,
    Second,
    /// The elements after the second.
    Next,
    /// The pieces to keep, of curves.
    Pieces,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: Trim,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// The curves cut at their crossings, once a piece is to be chosen.
    pieces: Option<Result<TrimPieces, Failure>>,
}

/// The Trim Definition dialog; also used to redefine one.
pub struct TrimCommand {
    editing: Option<FeatureId>,
    data: Trim,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 3],
    /// The cut whose sides are shown: 0 of the first two elements, `k` of
    /// the next element `k`.
    cut: usize,
    computed: Option<Computed>,
    /// Why the last click or the outline gave nothing.
    refused: Option<Failure>,
}

impl Default for TrimCommand {
    fn default() -> Self {
        TrimCommand {
            editing: None,
            data: Trim::new(),
            active: Active::First,
            filled: [None; 3],
            cut: 0,
            computed: None,
            refused: None,
        }
    }
}

impl TrimCommand {
    pub fn edit(id: FeatureId, data: &Trim) -> Self {
        TrimCommand {
            editing: Some(id),
            data: data.clone(),
            ..TrimCommand::default()
        }
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let elements = self.data.elements();
        cx.selection = elements
            .filter_map(crate::transformation::item_of)
            .collect();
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

    fn pieces(&self) -> Option<&TrimPieces> {
        self.computed.as_ref()?.pieces.as_ref()?.as_ref().ok()
    }

    /// Keeps piece `k` or lets it go.
    fn turn(&mut self, k: usize) {
        let Some(name) = self.pieces().filter(|p| k < p.len()).map(|p| p.mark(k)) else {
            return;
        };
        match self.data.pieces.iter().position(|p| *p == name) {
            Some(i) => {
                self.data.pieces.remove(i);
            }
            None => self.data.pieces.push(name),
        }
    }

    /// What is missing before the kernel can run: the i18n key. An empty
    /// box is only "missing"; what the kernel refuses comes back as
    /// `Outcome::Failed` from `update`, in words.
    fn check(&self) -> Result<(), &'static str> {
        if self.data.first.is_none() {
            return Err("err_gsd_trim_no_first");
        }
        if self.data.second.is_none() {
            return Err("err_gsd_trim_no_second");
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
                Outcome::of(crate::cutting::trim(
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
            let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
            TrimPieces::of(&cx.doc, &cx.build, &self.data, &body_of)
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

    /// The box `active`, unless it is the list of the next elements.
    fn slot(&mut self) -> Option<&mut Option<Reference>> {
        match self.active {
            Active::First => Some(&mut self.data.first),
            Active::Second => Some(&mut self.data.second),
            Active::Next | Active::Pieces => None,
        }
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) {
        self.refused = None;
        if self.active == Active::Pieces {
            let k = cx.pick_at.zip(self.pieces());
            match k.and_then(|(at, pieces)| pieces.nearest(at)) {
                Some(k) => self.turn(k),
                None => self.refused = Some("err_gsd_trim_piece_click".into()),
            }
            return;
        }
        let Some(r) = crate::cutting::whole(cx, item) else {
            return;
        };
        if let Some(slot) = self.slot() {
            *slot = (slot.as_ref() != Some(&r)).then_some(r);
        } else if let Some(i) = self.data.more.iter().position(|n| n.element == r) {
            self.data.more.remove(i);
        } else {
            self.data.more.push(TrimNext {
                element: r,
                other_side: false,
                other_before: false,
            });
        }
        // Pieces are named by the places of the elements.
        self.data.pieces.clear();
        self.cut = self.data.more.len();
        self.advance();
    }

    /// After a pick the first empty of the two boxes becomes active; with
    /// both full the next picks add elements.
    fn advance(&mut self) {
        self.active = match (&self.data.first, &self.data.second) {
            (None, _) => Active::First,
            (_, None) => Active::Second,
            _ => Active::Next,
        };
    }

    /// The two sides of the cut shown: what was there before, and the
    /// element that came.
    fn sides(&mut self) -> [&mut bool; 2] {
        let cut = self.cut.min(self.data.more.len());
        match cut.checked_sub(1) {
            None => [&mut self.data.other_first, &mut self.data.other_second],
            Some(k) => {
                let next = &mut self.data.more[k];
                [&mut next.other_before, &mut next.other_side]
            }
        }
    }
}

impl Command for TrimCommand {
    fn id(&self) -> &'static str {
        "gsd_trim"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::First => "prompt_gsd_trim_first",
            Active::Second => "prompt_gsd_trim_second",
            Active::Next => "prompt_gsd_trim_next",
            Active::Pieces => "prompt_gsd_trim_pieces",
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
                key: FIRST,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::First,
                },
            },
            Field {
                key: SECOND,
                value: FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Second,
                },
            },
        ];
        rows.push(Field {
            key: NEXT,
            value: FieldValue::Slot {
                filled: self.filled[2],
                active: self.active == Active::Next,
            },
        });
        let kept = self.data.pieces.len();
        rows.push(Field {
            key: PIECES,
            value: FieldValue::Slot {
                filled: (kept > 0).then_some(Pick::Several(kept)),
                active: self.active == Active::Pieces,
            },
        });
        if self.active == Active::Pieces || kept > 0 {
            rows.push(Field {
                key: OUTLINE,
                value: FieldValue::Button {
                    enabled: self.pieces().is_some(),
                },
            });
        }
        if kept > 0 {
            rows.extend(feature::note_row(NOTE, self.note()));
            return rows;
        }
        let mut shown = [self.data.other_first, self.data.other_second];
        if !self.data.more.is_empty() {
            let cut = self.cut.min(self.data.more.len());
            if let Some(next) = cut.checked_sub(1).map(|k| &self.data.more[k]) {
                shown = [next.other_before, next.other_side];
            }
            rows.push(Field {
                key: CUT,
                value: FieldValue::Integer {
                    value: cut as i64 + 1,
                    min: 1,
                    max: self.data.more.len() as i64 + 1,
                },
            });
        }
        for (key, other) in [OTHER_FIRST, OTHER_SECOND].into_iter().zip(shown) {
            rows.push(Field {
                key,
                value: FieldValue::Bool(other),
            });
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let shown = |r: &Reference| crate::transformation::pick_of(cx, r);
        self.filled = [
            self.data.first.as_ref().map(shown),
            self.data.second.as_ref().map(shown),
            match self.data.more.as_slice() {
                [] => None,
                [one] => Some(shown(&one.element)),
                many => Some(Pick::Several(many.len())),
            },
        ];
        self.update(cx);
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == OUTLINE {
            self.refused = None;
            match self.pieces().map(TrimPieces::outline) {
                Some(Ok(line)) => self.data.pieces = line,
                Some(Err(why)) => self.refused = Some(why.into()),
                None => {}
            }
        }
        Ok(Flow::Continue)
    }

    /// A ring on every piece to click it by, a point on those kept.
    fn overlay(&self) -> Overlay {
        let Some(pieces) = self.pieces().filter(|_| self.active == Active::Pieces) else {
            return Overlay::default();
        };
        let handles = pieces.middles();
        let kept = (self.data.pieces.iter()).filter_map(|p| pieces.meant(p));
        Overlay {
            points: kept.map(|k| handles[k]).collect(),
            handles,
            ..Default::default()
        }
    }

    fn click_handle(&mut self, _cx: &mut Cx, index: usize) -> bool {
        let there = self.pieces().is_some_and(|p| index < p.len());
        let taken = there && self.active == Active::Pieces;
        if taken {
            self.refused = None;
            self.turn(index);
        }
        taken
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (FIRST, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.first = None;
                    self.data.pieces.clear();
                }
                if active {
                    self.active = Active::First;
                }
            }
            (SECOND, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.second = None;
                    self.data.pieces.clear();
                }
                if active {
                    self.active = Active::Second;
                }
            }
            (NEXT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.more.clear();
                    self.data.pieces.clear();
                }
                if active {
                    self.active = Active::Next;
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
            (CUT, FieldValue::Integer { value, .. }) => {
                self.cut = (value.max(1) as usize - 1).min(self.data.more.len());
            }
            (OTHER_FIRST, FieldValue::Bool(v)) => *self.sides()[0] = v,
            (OTHER_SECOND, FieldValue::Bool(v)) => *self.sides()[1] = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.pick_item(cx, item);
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        self.data.first.is_some() || self.data.second.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let kind = FeatureKind::Trim(self.data.clone());
        let editing = self.editing;
        // A new Trim hides its inputs.
        let hide = crate::cutting::hidden_inputs(&kind);
        feature::commit_with(cx, editing, "Trim", |cx| {
            if editing.is_none() {
                for id in hide {
                    if let Some(f) = cx.doc.feature_mut(id) {
                        f.hidden = true;
                    }
                }
            }
            kind
        });
        Ok(Flow::Finish)
    }
}
