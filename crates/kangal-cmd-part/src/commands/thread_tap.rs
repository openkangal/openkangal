// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thread/Tap (Part Design): the Thread/Tap Definition dialog
//! (docs/design/thread_tap.md). Thread/Tap: the Geometric
//! Definition (Lateral Face, Limit Face, Reverse Direction, the type Thread
//! or Tap read from the face), the Numerical Definition (No Standard or an
//! ISO metric table with its sizes that fit the support, Thread Diameter,
//! Support Diameter, Thread Depth with its bottom type, Support Height,
//! Pitch, Right- or Left-Threaded). The solid does not change; the preview
//! is the cosmetic thread drawn over the model.
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.

use super::dress_up_command::{not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::doc::{FeatureId, FeatureKind, Reference, ThreadBottom, ThreadStandard, ThreadTap};
use crate::i18n::Lang;
use crate::naming::SubName;
use crate::thread;
use crate::thread_tap::ThreadGeometry;
use std::sync::Arc;

const GEOMETRIC: &str = "f_thread_tap_geometric";
const LATERAL: &str = "f_thread_tap_lateral";
/// More faces with the same thread.
const MORE: &str = "f_thread_tap_more";
const LIMIT: &str = "f_thread_tap_limit";
const REVERSE: &str = "f_reversed";
const TYPE: &str = "f_thread_tap_type";
const NUMERICAL: &str = "f_thread_tap_numerical";
const STANDARD: &str = "f_thread_standard";
const SIZE: &str = "f_thread_size";
const DIAMETER: &str = "f_thread_tap_diameter";
const SUPPORT_DIAMETER: &str = "f_thread_tap_support_diameter";
const BOTTOM: &str = "f_thread_tap_bottom";
const DEPTH: &str = "f_thread_tap_depth";
const BOTTOM_LIMIT: &str = "f_thread_tap_bottom_limit";
const SUPPORT_HEIGHT: &str = "f_thread_tap_support_height";
const PITCH: &str = "f_thread_tap_pitch";
const HAND: &str = "f_thread_tap_hand";
const NOTE: &str = "f_thread_tap_state";

/// The Bottom Type list, in `ThreadBottom::ALL` order.
pub const THREAD_BOTTOMS: &[&str] = &[
    "thread_bottom_dimension",
    "thread_bottom_support_depth",
    "thread_bottom_up_to_plane",
];
/// Right-Threaded / Left-Threaded.
pub const THREAD_HANDS: &[&str] = &["thread_right", "thread_left"];

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Lateral,
    More,
    Limit,
    BottomLimit,
}

/// The inputs a result was computed from.
struct Computed {
    data: ThreadTap,
    input: Option<Arc<Body>>,
    outcome: Outcome<ThreadGeometry>,
    /// What the lateral face is, once it is a cylinder of the body: a
    /// hole, its diameter and height.
    support: Option<(bool, f64, f64)>,
}

/// The Thread/Tap Definition dialog; also used to redefine one.
pub struct ThreadTapCommand {
    editing: Option<FeatureId>,
    data: ThreadTap,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 3],
    more: Option<Pick>,
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
    /// With no standard, the Thread Diameter and pitch follow the support
    /// (`thread::custom_default`) until the user types one or picks a
    /// standard; a redefinition keeps its values.
    follow: bool,
    /// A thread with no standard that does not fit its support: the note
    /// says so, and OK takes it unless no tap can cut it.
    misfit: Option<Failure>,
}

impl Default for ThreadTapCommand {
    fn default() -> Self {
        ThreadTapCommand {
            editing: None,
            data: ThreadTap::new(),
            active: Active::Lateral,
            filled: [None; 3],
            more: None,
            refused: None,
            computed: None,
            follow: true,
            misfit: None,
        }
    }
}

impl ThreadTapCommand {
    pub fn edit(id: FeatureId, data: &ThreadTap) -> Self {
        ThreadTapCommand {
            editing: Some(id),
            data: data.clone(),
            follow: false,
            ..ThreadTapCommand::default()
        }
    }

    fn references(&self) -> [&Option<Reference>; 3] {
        [
            &self.data.lateral,
            &self.data.limit,
            &self.data.bottom_limit,
        ]
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self
            .references()
            .into_iter()
            .flatten()
            .chain(&self.data.more)
            .filter_map(crate::transformation::item_of)
            .collect();
    }

    fn outcome(&self) -> &Outcome<ThreadGeometry> {
        const NONE: &Outcome<ThreadGeometry> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused
            .as_ref()
            .or(self.outcome().failure())
            .or(self.misfit.as_ref())
    }

    /// The lateral face, once it is a cylinder: a hole, its diameter and
    /// height.
    fn support(&self) -> Option<(bool, f64, f64)> {
        self.computed.as_ref()?.support
    }

    /// What is missing before the thread can be placed: the i18n key. An
    /// empty box is only "missing".
    fn check(&self) -> Result<(), &'static str> {
        if self.data.lateral.is_none() {
            return Err("err_thread_tap_no_lateral");
        }
        if self.data.limit.is_none() {
            return Err("err_thread_tap_no_limit");
        }
        if self.data.bottom == ThreadBottom::UpToPlane && self.data.bottom_limit.is_none() {
            return Err("err_thread_tap_no_bottom_limit");
        }
        Ok(())
    }

    /// Brings the result up to date when the data or the body before the
    /// feature changed. A standard's size that no longer fits the support
    /// (a new lateral face) is replaced by the nearest one that does, as
    /// the list only offers those.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let support = match (&input, &self.data.lateral) {
            (Some(body), Some(r)) => crate::thread_tap::support(body, r),
            _ => None,
        };
        if let Some((tap, d, _)) = support {
            self.fit_size(tap, d);
            if self.follow && self.data.standard == ThreadStandard::Custom {
                (self.data.diameter, self.data.pitch) = thread::custom_default(d, tap);
            }
        }
        let mut refused = false;
        self.misfit = match support {
            Some((tap, d, _)) if self.data.standard == ThreadStandard::Custom => {
                let (diameter, pitch) = (self.data.diameter, self.data.pitch);
                if tap {
                    let found = thread::in_hole(diameter, pitch, ThreadStandard::Custom, d);
                    refused = found.as_ref().is_some_and(|m| m.refused);
                    found.map(|m| m.why)
                } else {
                    thread::custom_misfit(diameter, pitch, d, tap)
                }
            }
            _ => None,
        };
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
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            Ok(()) => {
                let made = crate::thread_tap::resolve_all(
                    &cx.doc,
                    &cx.build,
                    &self.data,
                    self.editing,
                    input.as_deref(),
                );
                Outcome::noted(made.map(|(all, left_out)| (together(all), left_out)))
            }
        };
        let outcome = match (outcome, &self.misfit) {
            (Outcome::Made(_), Some(why)) if refused => Outcome::Failed(why.clone()),
            (outcome, _) => outcome,
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            support,
        });
    }

    /// With a standard: keeps the size if it fits a support of diameter
    /// `d` (a hole when `tap`), else takes the fitting size nearest to it.
    fn fit_size(&mut self, tap: bool, d: f64) {
        let standard = self.data.standard;
        if standard == ThreadStandard::Custom {
            return;
        }
        let rows = thread::table(standard);
        let fits = thread::row_matching(standard, self.data.diameter, self.data.pitch, tap)
            .is_some_and(|i| rows[i].fits(d, tap));
        if fits {
            return;
        }
        if let Some(i) = nearest_fitting(standard, d, tap) {
            self.set_size(i, tap);
        }
    }

    /// Takes row `i` of the standard's table: its diameter (minor for a
    /// thread, nominal for a tap) and pitch.
    fn set_size(&mut self, i: usize, tap: bool) {
        if let Some(row) = thread::table(self.data.standard).get(i) {
            self.data.diameter = row.thread_diameter(tap);
            self.data.pitch = row.pitch;
        }
    }

    /// The size rows a standard offers for the support: the designations
    /// that fit, and which of them the values are.
    fn sizes(&self) -> Option<(&'static [&'static str], usize)> {
        let standard = self.data.standard;
        let names = thread::names(standard);
        let (range, tap) = match self.support() {
            Some((tap, d, _)) => (thread::fitting(standard, d, tap), tap),
            None => (0..names.len(), false),
        };
        if range.is_empty() {
            return None;
        }
        let row = thread::row_matching(standard, self.data.diameter, self.data.pitch, tap)
            .filter(|i| range.contains(i))
            .map_or(0, |i| i - range.start);
        Some((&names[range], row))
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        let picked = match item {
            // A limit may be a plane of another body; the threaded face not.
            SelItem::Sub { name, feature }
                if !matches!(self.active, Active::Lateral | Active::More)
                    && !on_own_body(cx, self.editing, *feature) =>
            {
                Reference::Sub(name.clone())
            }
            SelItem::Sub { .. } => match self.input_sub(cx, item)? {
                Some(name) => Reference::Sub(name),
                None => return Ok(()),
            },
            _ => match crate::transformation::reference_of(item) {
                Some(r) => r,
                None => return Ok(()),
            },
        };
        match self.active {
            Active::Lateral => {
                let input = cx.build.input(&cx.doc, self.editing);
                if input
                    .as_deref()
                    .and_then(|b| crate::thread_tap::support(b, &picked))
                    .is_none()
                {
                    return Err(Failure::from("err_thread_tap_not_cylinder"));
                }
                toggle(&mut self.data.lateral, picked);
                // The lateral face picked: the limit comes next.
                if self.data.lateral.is_some() && self.data.limit.is_none() {
                    self.active = Active::Limit;
                }
            }
            Active::More => {
                if let Some(i) = self.data.more.iter().position(|r| *r == picked) {
                    self.data.more.remove(i);
                } else if let Some(first) = &self.data.lateral {
                    let input = cx.build.input(&cx.doc, self.editing);
                    let body = input.as_deref().ok_or("err_thread_tap_no_body")?;
                    crate::thread_tap::goes_with(body, first, &picked)?;
                    if *first != picked {
                        self.data.more.push(picked);
                    }
                }
            }
            Active::Limit => toggle(&mut self.data.limit, picked),
            Active::BottomLimit => toggle(&mut self.data.bottom_limit, picked),
        }
        Ok(())
    }

    /// The face of the body before the feature that a pick stands for (the
    /// thread changes no face, so the face itself); `None` for objects of
    /// later features.
    fn input_sub(&self, cx: &Cx, item: &SelItem) -> Result<Option<SubName>, Failure> {
        let SelItem::Sub { name, feature } = item else {
            return Ok(None);
        };
        if !on_own_body(cx, self.editing, *feature) {
            return Err("err_other_body".into());
        }
        if let Some(failure) = not_in_consumed_body(cx, self.editing, name) {
            return Err(failure);
        }
        let earlier = |f: FeatureId| self.editing.is_none_or(|me| cx.doc.precedes(f, me));
        let ok = match name {
            SubName::Face(face) => earlier(face.feature),
            SubName::Edge(_) | SubName::Vertex(_) => false,
        };
        Ok(ok.then(|| name.clone()))
    }
}

/// The row of a standard that fits a support of diameter `d` with the
/// nominal diameter nearest to it.
fn nearest_fitting(standard: ThreadStandard, d: f64, tap: bool) -> Option<usize> {
    let rows = thread::table(standard);
    thread::fitting(standard, d, tap).min_by(|&a, &b| {
        (rows[a].diameter - d)
            .abs()
            .total_cmp(&(rows[b].diameter - d).abs())
    })
}

/// The threads of all faces as one to draw: the first with the lines of all.
fn together(all: Vec<ThreadGeometry>) -> ThreadGeometry {
    let mut all = all.into_iter();
    let mut first = all.next().expect("the first face has a thread");
    first.lines.extend(all.flat_map(|t| t.lines));
    first
}

/// Fills `slot` with `r`, or empties it when it holds `r` already.
fn toggle(slot: &mut Option<Reference>, r: Reference) {
    *slot = if slot.as_ref() == Some(&r) {
        None
    } else {
        Some(r)
    };
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

fn reading(v: f64) -> FieldValue {
    FieldValue::Reading {
        value: v,
        unit: Unit::Length,
        approx: false,
    }
}

impl Command for ThreadTapCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "thread_tap"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Lateral => "prompt_thread_tap_lateral",
            Active::More => "prompt_thread_tap_more",
            Active::Limit => "prompt_thread_tap_limit",
            Active::BottomLimit => "prompt_thread_tap_bottom_limit",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Lateral | Active::More => SelFilter::Face,
                Active::Limit | Active::BottomLimit => SelFilter::Plane,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let support = self.support();
        let mut rows = vec![
            row(GEOMETRIC, FieldValue::Heading),
            row(
                LATERAL,
                FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Lateral,
                },
            ),
            row(
                MORE,
                FieldValue::Slot {
                    filled: self.more,
                    active: self.active == Active::More,
                },
            ),
            row(
                LIMIT,
                FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Limit,
                },
            ),
            row(REVERSE, FieldValue::Bool(self.data.reversed)),
            row(
                TYPE,
                FieldValue::Info(match support {
                    Some((true, ..)) => "thread_tap_type_tap",
                    Some((false, ..)) => "thread_tap_type_thread",
                    None => "thread_tap_type_none",
                }),
            ),
            row(NUMERICAL, FieldValue::Heading),
        ];
        let standard = ThreadStandard::ALL
            .iter()
            .position(|s| *s == self.data.standard)
            .unwrap_or(0);
        rows.push(row(
            STANDARD,
            choice(super::hole::THREAD_STANDARDS, standard),
        ));
        if self.data.standard != ThreadStandard::Custom {
            rows.push(match self.sizes() {
                Some((names, i)) => row(SIZE, choice(names, i)),
                None => row(SIZE, FieldValue::Info("thread_tap_no_size")),
            });
        }
        rows.push(row(DIAMETER, FieldValue::Length(self.data.diameter)));
        if let Some((_, d, _)) = support {
            rows.push(row(SUPPORT_DIAMETER, reading(d)));
        }
        let bottom = ThreadBottom::ALL
            .iter()
            .position(|b| *b == self.data.bottom)
            .unwrap_or(0);
        rows.push(row(BOTTOM, choice(THREAD_BOTTOMS, bottom)));
        match self.data.bottom {
            ThreadBottom::Dimension => rows.push(row(DEPTH, FieldValue::Length(self.data.depth))),
            ThreadBottom::SupportDepth => {}
            ThreadBottom::UpToPlane => rows.push(row(
                BOTTOM_LIMIT,
                FieldValue::Slot {
                    filled: self.filled[2],
                    active: self.active == Active::BottomLimit,
                },
            )),
        }
        if let Some((_, _, h)) = support {
            rows.push(row(SUPPORT_HEIGHT, reading(h)));
        }
        rows.push(row(PITCH, FieldValue::Length(self.data.pitch)));
        rows.push(row(
            HAND,
            choice(THREAD_HANDS, usize::from(self.data.left_handed)),
        ));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let [a, b, c] = self.references();
        let pick =
            |r: &Option<Reference>| r.as_ref().map(|r| crate::transformation::pick_of(cx, r));
        self.filled = [pick(a), pick(b), pick(c)];
        let last = self.data.more.last();
        self.more = last.map(|r| crate::transformation::pick_of(cx, r));
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        let tap = self.support().is_some_and(|s| s.0);
        match (key, value) {
            // Typed values leave the table, as in the Hole.
            (DIAMETER, FieldValue::Length(v)) => {
                self.data.diameter = v;
                self.data.standard = ThreadStandard::Custom;
                self.follow = false;
            }
            (PITCH, FieldValue::Length(v)) => {
                self.data.pitch = v;
                self.data.standard = ThreadStandard::Custom;
                self.follow = false;
            }
            (DEPTH, FieldValue::Length(v)) => self.data.depth = v,
            (REVERSE, FieldValue::Bool(v)) => self.data.reversed = v,
            (HAND, FieldValue::Choice { selected, .. }) => self.data.left_handed = selected == 1,
            (BOTTOM, FieldValue::Choice { selected, .. }) => {
                if let Some(&b) = ThreadBottom::ALL.get(selected) {
                    self.data.bottom = b;
                    if b == ThreadBottom::UpToPlane && self.data.bottom_limit.is_none() {
                        self.active = Active::BottomLimit;
                    } else if b != ThreadBottom::UpToPlane && self.active == Active::BottomLimit {
                        self.active = Active::Limit;
                    }
                }
            }
            (STANDARD, FieldValue::Choice { selected, .. }) => {
                if let Some(&standard) = ThreadStandard::ALL.get(selected) {
                    // None after a standard keeps that size's values.
                    self.follow &= standard == self.data.standard;
                    self.data.standard = standard;
                    let row = match self.support() {
                        // The fitting size nearest the support; when none
                        // fits the values stay, the dialog and OK say so.
                        Some((_, d, _)) => nearest_fitting(standard, d, tap),
                        // No face yet: the size nearest the diameter.
                        None => Some(thread::nearest_row(standard, self.data.diameter)),
                    };
                    if let Some(row) = row.filter(|_| standard != ThreadStandard::Custom) {
                        self.set_size(row, tap);
                    }
                }
            }
            (SIZE, FieldValue::Choice { selected, .. }) => {
                let standard = self.data.standard;
                let start = match self.support() {
                    Some((tap, d, _)) => thread::fitting(standard, d, tap).start,
                    None => 0,
                };
                self.set_size(start + selected, tap);
            }
            (LATERAL, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.lateral = None;
                }
                if active {
                    self.active = Active::Lateral;
                }
            }
            (MORE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.more.clear();
                }
                if active {
                    self.active = Active::More;
                }
            }
            (LIMIT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.limit = None;
                }
                if active {
                    self.active = Active::Limit;
                }
            }
            (BOTTOM_LIMIT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.bottom_limit = None;
                }
                if active {
                    self.active = Active::BottomLimit;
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

    /// The thread as it will be shown: the helix on the face, the circles
    /// at both ends.
    fn overlay(&self) -> Overlay {
        Overlay {
            curves: self
                .outcome()
                .made()
                .map(|t| t.lines.clone())
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        self.references().iter().any(|r| r.is_some())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let mut data = self.data.clone();
        if data.bottom != ThreadBottom::UpToPlane {
            data.bottom_limit = None;
        }
        feature::commit(cx, self.editing, "Thread", FeatureKind::ThreadTap(data));
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_in_the_order_of_their_values() {
        assert_eq!(THREAD_BOTTOMS.len(), ThreadBottom::ALL.len());
        assert_eq!(
            super::super::hole::THREAD_STANDARDS.len(),
            ThreadStandard::ALL.len()
        );
    }
}
