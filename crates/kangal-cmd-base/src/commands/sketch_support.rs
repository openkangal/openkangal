// SPDX-License-Identifier: AGPL-3.0-or-later
//! Change Sketch Support (the sketch's object menu > Change
//! Sketch Support): moves an existing sketch onto another plane, reference
//! plane, plane of an axis system or planar face. The geometry and the
//! constraints stay as they are in sketch coordinates; the sketch takes
//! the implicit positioning new sketches get (`Support::sketch_frame`), and
//! everything built on it updates. Design: docs/design/sketch-support.md.

use super::feature::{self, Outcome};
use super::sketch_positioning::PositionRows;
use crate::body::{Detail, Failure, Word};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem};
use crate::doc::{Document, FeatureId};
use crate::i18n::Lang;
use crate::sketch::{Sketch, Support};
use crate::sketch_positioning::Positioning;

/// The note row of the dialog.
const NOTE: &str = "f_css_state";
/// Leave the geometry where it is when the support changes.
const KEEP: &str = "f_css_keep";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Sketch,
    Reference,
}

/// The Sketch Positioning dialog: of Change Sketch Support (the sketch to
/// move and its new support) and of Positioned Sketch (`create`: the support
/// of the sketch OK makes).
pub struct ChangeSketchSupport {
    create: bool,
    rows: PositionRows,
    /// The sketch whose positioning the rows show.
    loaded: Option<FeatureId>,
    sketch: Option<FeatureId>,
    reference: Option<Support>,
    active: Slot,
    /// The elements keep their place in the part, not their coordinates.
    keep: bool,
    outcome: Outcome<Wanted>,
}

/// The sketch to change (`None`: a new one), its support and positioning.
type Wanted = (Option<FeatureId>, Support, Option<Positioning>);

impl ChangeSketchSupport {
    /// Positioned Sketch.
    pub fn positioned_sketch() -> Self {
        ChangeSketchSupport {
            create: true,
            rows: PositionRows::positioned(),
            active: Slot::Reference,
            ..Self::new()
        }
    }

    pub fn new() -> Self {
        ChangeSketchSupport {
            create: false,
            rows: PositionRows::default(),
            loaded: None,
            sketch: None,
            reference: None,
            active: Slot::Sketch,
            keep: false,
            outcome: Outcome::Missing("err_css_no_sketch"),
        }
    }

    /// The sketch at its place now, following nothing: on the first plane of
    /// the part, which is always there, with its frame stored.
    fn isolated(&self, cx: &Cx) -> Outcome<Wanted> {
        let doc = &cx.doc;
        let here = match (self.reference, self.sketch) {
            (Some(support), _) => crate::build::support_plane(doc, &cx.build, &support),
            (None, Some(sketch)) => crate::build::sketch_plane(doc, &cx.build, sketch),
            (None, None) => return Outcome::Missing("err_css_no_reference"),
        };
        let mut planes = doc.state.features.iter().map(|f| f.id);
        let Some(first) = planes.find(|id| doc.plane(*id).is_some()) else {
            return Outcome::Missing("err_css_no_reference");
        };
        let support = Support::Plane(first);
        Outcome::of(
            here.map(|p| (self.sketch, support, Some(Positioning::isolated(p))))
                .map_err(Failure::from),
        )
    }

    fn compute(&self, cx: &Cx) -> Outcome<Wanted> {
        if self.sketch.is_none() && !self.create {
            return Outcome::Missing("err_css_no_sketch");
        }
        if self.rows.isolated() {
            return self.isolated(cx);
        }
        let positioning = self.rows.value();
        // Another positioning alone keeps the sketch on its support.
        let stored = self
            .sketch
            .and_then(|id| cx.doc.sketch(id))
            .filter(|s| s.positioning.as_deref() != positioning.as_ref())
            .map(|s| s.support);
        let Some(support) = self.reference.or(stored) else {
            return Outcome::Missing("err_css_no_reference");
        };
        Outcome::of(
            check(cx, self.sketch, support, positioning.as_ref())
                .map(|()| (self.sketch, support, positioning)),
        )
    }
}

impl ChangeSketchSupport {
    /// The sketch with coordinates that leave its elements where they are
    /// on the new support.
    fn in_place(
        &self,
        cx: &Cx,
        sketch: FeatureId,
        support: Support,
        positioning: Option<&Positioning>,
    ) -> Result<Sketch, &'static str> {
        let from = crate::build::sketch_plane(&cx.doc, &cx.build, sketch)?;
        let plane = crate::build::support_plane(&cx.doc, &cx.build, &support)?;
        let body = crate::reference::final_body(&cx.build);
        let to = crate::sketch_positioning::placed(&cx.doc, &cx.build, &body, positioning, plane)?;
        let old = cx.doc.sketch(sketch).ok_or("err_css_no_sketch")?;
        Ok(super::keep_place::kept(old, &from, &to).0)
    }
}

impl Default for ChangeSketchSupport {
    fn default() -> Self {
        Self::new()
    }
}

/// A feature by name, for the detail of a refusal.
fn named(doc: &Document, id: FeatureId) -> Detail {
    let name = doc.feature(id).map(|f| f.name.clone()).unwrap_or_default();
    Detail(vec![Word::Feature { id, name }])
}

/// Is `id` built from `sketch`, directly or through other features?
fn built_from(doc: &Document, id: FeatureId, sketch: FeatureId) -> bool {
    let mut seen = vec![sketch];
    let mut next = vec![sketch];
    while let Some(f) = next.pop() {
        for user in doc.users_of(f) {
            if user == id {
                return true;
            }
            if !seen.contains(&user) {
                seen.push(user);
                next.push(user);
            }
        }
    }
    false
}

/// Can a sketch (`None`: the one being made) lie on `support`, positioned
/// so? Refused: a support or reference built from the sketch (a cycle), one
/// that comes after the sketch in its body (the update would have to run it
/// first), one that gives no plane or no frame now.
fn check(
    cx: &Cx,
    sketch: Option<FeatureId>,
    support: Support,
    positioning: Option<&Positioning>,
) -> Result<(), Failure> {
    let doc = &cx.doc;
    if let Some(sketch) = sketch {
        if doc.sketch(sketch).is_none() {
            return Err("err_css_no_sketch".into());
        }
        let owners = std::iter::once(support.feature())
            .chain(positioning.into_iter().flat_map(|p| p.features()));
        for owner in owners {
            if owner == sketch || built_from(doc, owner, sketch) {
                return Err(Failure {
                    key: "err_css_cycle",
                    detail: Some(named(doc, owner)),
                });
            }
        }
        let mut trial = doc.without_history();
        if let Some(s) = trial.sketch_mut(sketch) {
            s.support = support;
            s.positioning = positioning.cloned().map(Box::new);
        }
        if trial.update_order().1.contains(&sketch) {
            return Err(Failure {
                key: "err_css_after",
                detail: Some(named(doc, support.feature())),
            });
        }
    }
    let plane = crate::build::support_plane(doc, &cx.build, &support).map_err(Failure::from)?;
    let body = crate::reference::final_body(&cx.build);
    crate::sketch_positioning::placed(doc, &cx.build, &body, positioning, plane)
        .map_err(Failure::from)?;
    Ok(())
}

impl Command for ChangeSketchSupport {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.outcome.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        if self.create {
            "positioned_sketch"
        } else {
            "change_sketch_support"
        }
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Slot::Sketch if self.sketch.is_none() => "prompt_css_sketch",
            Slot::Reference if self.reference.is_none() => "prompt_css_reference",
            _ => "prompt_css_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                // Points and lines of other sketches too.
                _ if self.rows.picking() => SelFilter::MeasureGeometry,
                Slot::Sketch => SelFilter::Sketch,
                Slot::Reference => SelFilter::Plane,
            }),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let mut held: Vec<SelItem> = self.sketch.map(SelItem::Feature).into_iter().collect();
        if let Some(Support::Plane(id)) = self.reference {
            held.push(SelItem::Feature(id));
        }
        held
    }

    fn fields(&self) -> Vec<Field> {
        let free = !self.rows.picking();
        let mut rows = Vec::new();
        if !self.create {
            rows.push(Field {
                key: "f_css_sketch",
                value: FieldValue::Slot {
                    filled: self.sketch.map(crate::command::Pick::Feature),
                    active: free && self.active == Slot::Sketch,
                },
            });
        }
        rows.push(Field {
            key: "f_css_reference",
            value: FieldValue::Slot {
                filled: self.reference.map(Support::pick),
                active: free && self.active == Slot::Reference,
            },
        });
        rows.extend(self.rows.fields());
        if !self.create && !self.rows.isolated() {
            rows.push(Field {
                key: KEEP,
                value: FieldValue::Bool(self.keep),
            });
        }
        rows.extend(feature::note_row(NOTE, self.outcome.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.outcome.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if self.sketch.is_some_and(|id| cx.doc.sketch(id).is_none()) {
            self.sketch = None;
        }
        if self
            .reference
            .is_some_and(|r| cx.doc.feature(r.feature()).is_none())
        {
            self.reference = None;
        }
        // A newly chosen sketch shows its own positioning.
        if self.sketch != self.loaded {
            self.loaded = self.sketch;
            let stored = self.sketch.and_then(|id| cx.doc.sketch(id));
            self.rows = PositionRows::of(stored.and_then(|s| s.positioning.as_deref()));
        }
        self.outcome = self.compute(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.rows.set_field(key, &value) {
            return;
        }
        if let (KEEP, FieldValue::Bool(on)) = (key, &value) {
            self.keep = *on;
            return;
        }
        let FieldValue::Slot { filled, active } = value else {
            return;
        };
        let slot = match key {
            "f_css_sketch" => Slot::Sketch,
            "f_css_reference" => Slot::Reference,
            _ => return,
        };
        match slot {
            Slot::Sketch => {
                self.sketch = match filled {
                    Some(crate::command::Pick::Feature(id)) => Some(id),
                    _ => None,
                }
            }
            Slot::Reference => self.reference = filled.and_then(Support::from_pick),
        }
        if active {
            self.active = slot;
            self.rows.leave();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.rows.picking() {
            self.rows.pick(cx, item);
            self.outcome = self.compute(cx);
            return Flow::Continue;
        }
        match self.active {
            Slot::Sketch => {
                if let SelItem::Feature(id) = item {
                    if cx.doc.sketch(*id).is_some() {
                        self.sketch = Some(*id);
                        self.active = Slot::Reference;
                    }
                }
            }
            Slot::Reference => {
                if let Some(support) = Support::of_item(item) {
                    self.reference = Some(support);
                }
            }
        }
        self.outcome = self.compute(cx);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome = self.compute(cx);
        let (sketch, support, positioning) = self.outcome.ready()?.clone();
        let positioning = positioning.map(Box::new);
        let Some(sketch) = sketch else {
            cx.doc.checkpoint();
            let mut made = Sketch::new(support);
            made.positioning = positioning;
            let id = cx.doc.add("Sketch", crate::doc::FeatureKind::Sketch(made));
            cx.enter_sketch(id);
            return Ok(Flow::Finish);
        };
        let unchanged = cx
            .doc
            .sketch(sketch)
            .is_some_and(|s| s.support == support && s.positioning == positioning);
        if !unchanged {
            let moved = (self.keep && !self.rows.isolated())
                .then(|| self.in_place(cx, sketch, support, positioning.as_deref()))
                .transpose()?;
            cx.doc.checkpoint();
            if let Some(s) = cx.doc.sketch_mut(sketch) {
                if let Some(moved) = moved {
                    *s = moved;
                }
                s.support = support;
                s.positioning = positioning;
            }
        }
        cx.select_only(sketch);
        Ok(Flow::Finish)
    }
}
