// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Extrude and Revolve dialogs of Surface Design
//! (docs/design/surface-extrude-revolve.md): a sketch's open or closed
//! profile, or any curves of the model (docs/design/surface-options.md §3),
//! swept into a surface in a geometrical set.
//!
//! Both open at once with their selection boxes; an empty box waits (the
//! prompt says what to pick, OK says what is missing). The note row says
//! why the values cannot make the surface; the preview shows the sheet.

use super::feature::{self, Outcome};
use super::limit_box::LimitBox;
use super::profile_box::{ProfileBox, SINGLE};
use crate::body::Body;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference, Revolution};
use crate::i18n::Lang;
use crate::revolution::sketch_axis;
use crate::sketch::ElementId;
use crate::surface_sweep::{SurfaceExtrude, SurfaceRevolve};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::f64::consts::TAU;
use std::sync::Arc;

/// The note row of both dialogs.
const NOTE: &str = "f_gsd_state";

/// The rows of Limit 1 and Limit 2 of Extrude: how it is given, its length,
/// the element it goes up to.
const LIMIT_KEYS: [[&str; 3]; 2] = [
    ["f_gsd_limit1_type", "f_gsd_limit1", "f_gsd_limit1_up_to"],
    ["f_gsd_limit2_type", "f_gsd_limit2", "f_gsd_limit2_up_to"],
];

/// The body a face, edge or vertex named in `feature` is in now.
fn body_now(cx: &Cx, feature: FeatureId) -> Option<Arc<Body>> {
    cx.build.body(cx.build.home(feature))
}

/// When redefining `editing`, may `feature` be used (not created after it)?
fn downstream(cx: &Cx, editing: Option<FeatureId>, feature: FeatureId) -> bool {
    editing.is_some_and(|me| feature != me && cx.doc.is_downstream(feature, me))
}

/// The selection box of Extrude that takes the next pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExtrudeSlot {
    Profile,
    Direction,
    /// The element Limit 1 or Limit 2 goes up to.
    Limit(usize),
}

/// Extrude Surface Definition: the profile, the direction (the sketch
/// normal while the box is empty), Limit 1 and Limit 2, Mirrored Extent,
/// Reverse Direction.
pub struct ExtrudeCommand {
    editing: Option<FeatureId>,
    /// Where Limit 1 and Limit 2 end.
    limits: [LimitBox; 2],
    profile: ProfileBox,
    /// The profile when it is one whole sketch, as of the last update.
    sketch: Option<FeatureId>,
    direction: Option<Reference>,
    /// What the Direction box shows, as of the last update.
    direction_pick: Option<Pick>,
    first: f64,
    second: f64,
    reversed: bool,
    mirrored: bool,
    active: ExtrudeSlot,
    refused: Option<&'static str>,
    surface: Outcome<Mesh>,
}

impl Default for ExtrudeCommand {
    fn default() -> Self {
        ExtrudeCommand {
            editing: None,
            limits: Default::default(),
            profile: ProfileBox::default(),
            sketch: None,
            direction: None,
            direction_pick: None,
            first: 20.0,
            second: 0.0,
            reversed: false,
            mirrored: false,
            active: ExtrudeSlot::Profile,
            refused: None,
            surface: Outcome::Missing("err_no_profile"),
        }
    }
}

impl ExtrudeCommand {
    pub fn edit(id: FeatureId, def: &SurfaceExtrude) -> Self {
        ExtrudeCommand {
            editing: Some(id),
            limits: [&def.up_to, &def.up_to_second].map(LimitBox::of),
            profile: ProfileBox::of(def.sketch, &def.curves),
            sketch: def.sketch,
            direction: def.direction.clone(),
            first: def.first,
            second: def.second,
            reversed: def.reversed,
            mirrored: def.mirrored,
            ..Self::default()
        }
    }

    fn data(&self) -> Option<SurfaceExtrude> {
        if self.profile.items.is_empty() {
            return None;
        }
        Some(SurfaceExtrude {
            sketch: self.sketch,
            curves: match self.sketch {
                Some(_) => Vec::new(),
                None => self.profile.items.clone(),
            },
            first: self.first,
            second: self.second,
            reversed: self.reversed,
            mirrored: self.mirrored && !self.up_to(),
            direction: self.direction.clone(),
            up_to: self.limits[0].element(),
            up_to_second: self.limits[1].element(),
        })
    }

    /// Does a limit go up to an element? Mirrored Extent is then of no use.
    fn up_to(&self) -> bool {
        self.limits.iter().any(|l| l.up_to)
    }

    fn surface(&self, cx: &Cx) -> Outcome<Body> {
        let Some(def) = self.data() else {
            return Outcome::Missing("err_no_profile");
        };
        if self.limits.iter().any(LimitBox::waits) {
            return Outcome::Missing("err_gsd_missing");
        }
        if def.references().any(|f| downstream(cx, self.editing, f)) {
            return Outcome::Failed("err_ref_later".into());
        }
        let feature = self.editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| body_now(cx, f);
        Outcome::of(crate::surface_sweep::extrude(
            &cx.doc,
            &cx.build,
            &def,
            feature,
            self.editing,
            &body,
        ))
    }
}

impl Command for ExtrudeCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.surface.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "gsd_extrude"
    }

    fn prompt(&self) -> &'static str {
        match (self.profile.items.is_empty(), self.active) {
            (true, ExtrudeSlot::Profile) => "prompt_gsd_profile",
            (_, ExtrudeSlot::Direction) => "prompt_gsd_direction",
            (_, ExtrudeSlot::Limit(_)) => "prompt_extrapolate_up_to",
            _ => "prompt_gsd_extrude_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn shown_sketch(&self) -> Option<FeatureId> {
        self.sketch
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                ExtrudeSlot::Profile => self.profile.filter(),
                ExtrudeSlot::Direction => SelFilter::Direction,
                ExtrudeSlot::Limit(_) => SelFilter::Wireframe,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: "f_profile",
                value: self.profile.slot(self.active == ExtrudeSlot::Profile),
            },
            self.profile.row(),
            Field {
                key: "f_gsd_direction",
                value: FieldValue::Slot {
                    filled: self.direction.as_ref().and(self.direction_pick),
                    active: self.active == ExtrudeSlot::Direction,
                },
            },
        ];
        for (k, by) in [self.first, self.second].into_iter().enumerate() {
            if k == 0 || !self.mirrored || self.up_to() {
                let active = self.active == ExtrudeSlot::Limit(k);
                rows.extend(self.limits[k].rows(LIMIT_KEYS[k], by, active));
            }
        }
        if !self.up_to() {
            rows.push(Field {
                key: "f_mirrored",
                value: FieldValue::Bool(self.mirrored),
            });
        }
        rows.push(Field {
            key: "f_reversed",
            value: FieldValue::Bool(self.reversed),
        });
        rows.extend(feature::note_row(NOTE, self.surface.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.surface.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.profile.sync(cx);
        self.sketch = self.profile.sketch(cx);
        self.direction_pick = self
            .direction
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        self.limits.iter_mut().for_each(|l| l.sync(cx));
        self.surface = self.surface(cx).map(|b| preview_mesh(&b.solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        for (k, [kind, _, slot]) in LIMIT_KEYS.into_iter().enumerate() {
            match &value {
                FieldValue::Choice { selected, .. } if key == kind => {
                    self.limits[k].up_to = *selected == 1;
                    if self.limits[k].waits() {
                        self.active = ExtrudeSlot::Limit(k);
                    } else if self.active == ExtrudeSlot::Limit(k) {
                        self.active = ExtrudeSlot::Profile;
                    }
                }
                FieldValue::Slot { filled, active } if key == slot => {
                    if filled.is_none() {
                        self.limits[k].clear();
                    }
                    if *active {
                        self.active = ExtrudeSlot::Limit(k);
                    }
                }
                _ => {}
            }
        }
        match (key, value) {
            ("f_gsd_limit1", FieldValue::Length(v)) => self.first = v,
            ("f_gsd_limit2", FieldValue::Length(v)) => self.second = v,
            ("f_mirrored", FieldValue::Bool(v)) => self.mirrored = v,
            ("f_reversed", FieldValue::Bool(v)) => self.reversed = v,
            (SINGLE, FieldValue::Bool(v)) => self.profile.single = v,
            ("f_profile", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.profile.clear();
                    self.sketch = None;
                }
                if active {
                    self.active = ExtrudeSlot::Profile;
                }
            }
            ("f_gsd_direction", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.direction = None;
                }
                if active {
                    self.active = ExtrudeSlot::Direction;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match self.active {
            ExtrudeSlot::Profile => {
                self.refused = self.profile.take(cx, self.editing, item).err();
                self.sketch = self.profile.sketch(cx);
            }
            ExtrudeSlot::Direction => {
                if let Some(r) = crate::transformation::reference_of(item) {
                    self.direction = Some(r);
                    self.active = ExtrudeSlot::Profile;
                }
            }
            ExtrudeSlot::Limit(k) => self.refused = self.limits[k].take(cx, item).err(),
        }
        Flow::Continue
    }

    fn refusal(&self, _cx: &Cx, _item: &SelItem) -> Option<&'static str> {
        Some(match self.active {
            ExtrudeSlot::Profile => "err_gsd_profile_curve",
            ExtrudeSlot::Direction => "err_ref_not_direction",
            ExtrudeSlot::Limit(_) => "err_extrapolate_up_to",
        })
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        self.active != ExtrudeSlot::Profile || self.profile.wants(cx, item)
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.surface.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.surface(cx).ready()?;
        let def = self.data().ok_or("err_no_profile")?;
        feature::commit(
            cx,
            self.editing,
            "Extrude",
            FeatureKind::SurfaceExtrude(def),
        );
        Ok(Flow::Finish)
    }
}

/// The selection box of Revolve that takes the next pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RevolveSlot {
    Profile,
    Axis,
    /// The element of Angle 1 (0) or Angle 2 (1).
    Limit(usize),
}

const ANGLE_KEYS: [[&str; 3]; 2] = [
    ["f_gsd_angle1_type", "f_first_angle", "f_gsd_angle1_up_to"],
    ["f_gsd_angle2_type", "f_second_angle", "f_gsd_angle2_up_to"],
];

/// Revolution Surface Definition: the profile, the revolution axis (the
/// sketch's own axis by default; a line of the sketch, a reference line, an
/// axis of an axis system, a straight edge or a cylindrical face), Angle 1
/// and Angle 2, each a value or up to an element, Reverse Direction.
pub struct RevolveCommand {
    editing: Option<FeatureId>,
    /// Where Angle 1 and Angle 2 end.
    limits: [LimitBox; 2],
    profile: ProfileBox,
    /// The profile when it is one whole sketch, as of the last update.
    sketch: Option<FeatureId>,
    axis: Option<ElementId>,
    axis_line: Option<FeatureId>,
    axis_frame: Option<crate::reference::FrameRef>,
    axis_ref: Option<Reference>,
    axis_ref_pick: Option<Pick>,
    first: f64,
    second: f64,
    reversed: bool,
    active: RevolveSlot,
    refused: Option<&'static str>,
    surface: Outcome<Mesh>,
}

impl Default for RevolveCommand {
    fn default() -> Self {
        RevolveCommand {
            editing: None,
            limits: Default::default(),
            profile: ProfileBox::default(),
            sketch: None,
            axis: None,
            axis_line: None,
            axis_frame: None,
            axis_ref: None,
            axis_ref_pick: None,
            first: TAU,
            second: 0.0,
            reversed: false,
            active: RevolveSlot::Profile,
            refused: None,
            surface: Outcome::Missing("err_no_profile"),
        }
    }
}

impl RevolveCommand {
    pub fn edit(id: FeatureId, def: &SurfaceRevolve) -> Self {
        let rev = &def.revolution;
        RevolveCommand {
            editing: Some(id),
            limits: [&def.up_to, &def.up_to_second].map(LimitBox::of),
            profile: ProfileBox::of(def.sketch(), &def.curves),
            sketch: def.sketch(),
            axis: (!rev.axis_outside_sketch()).then_some(rev.axis),
            axis_line: rev.axis_line,
            axis_frame: rev.axis_frame,
            axis_ref: rev.axis_ref.clone(),
            first: rev.first,
            second: rev.second,
            reversed: rev.reversed,
            ..Self::default()
        }
    }

    /// Is the axis something other than a line of the profile's sketch?
    fn axis_outside(&self) -> bool {
        self.axis_line.is_some() || self.axis_frame.is_some() || self.axis_ref.is_some()
    }

    fn data(&self) -> Option<SurfaceRevolve> {
        let axis = match (self.sketch, self.axis_outside()) {
            (_, true) => self.axis.unwrap_or(ElementId(0)),
            (Some(_), false) => self.axis?,
            (None, false) => return None,
        };
        Some(SurfaceRevolve {
            revolution: Revolution {
                sketch: self.sketch.unwrap_or(FeatureId(0)),
                profile: None,
                axis,
                first: self.first,
                second: self.second,
                reversed: self.reversed,
                axis_line: self.axis_line,
                axis_frame: self.axis_frame,
                axis_ref: self.axis_ref.clone(),
                thin: None,
                first_stop: None,
                second_stop: None,
                reverse_side: false,
            },
            curves: match self.sketch {
                Some(_) => Vec::new(),
                None => self.profile.items.clone(),
            },
            up_to: self.limits[0].element(),
            up_to_second: self.limits[1].element(),
        })
    }

    fn clear_axis(&mut self) {
        self.axis = None;
        self.axis_line = None;
        self.axis_frame = None;
        self.axis_ref = None;
    }

    /// The profile changed: the own axis of its sketch is the default axis,
    /// also when only some of the sketch's curves are taken; without one,
    /// the Axis box waits.
    fn default_axis(&mut self, cx: &Cx, before: Option<FeatureId>) {
        self.sketch = self.profile.sketch(cx);
        if self.sketch != before {
            if let (Some(old), Some(axis), None) = (before, self.axis.take(), self.sketch) {
                // The axis line stays, now as a line outside the profile.
                if !self.axis_outside() {
                    self.axis_ref = Some(Reference::Element {
                        sketch: old,
                        element: axis,
                    });
                }
            }
        }
        if self.axis_outside() || self.axis.is_some() {
            return;
        }
        let own = |id: FeatureId| cx.doc.sketch(id).and_then(sketch_axis);
        if let Some(sketch) = self.sketch {
            self.axis = own(sketch);
        } else if let Some(Reference::Element { sketch, .. }) = self.profile.items.first() {
            self.axis_ref = own(*sketch).map(|element| Reference::Element {
                sketch: *sketch,
                element,
            });
        }
        if self.axis.is_none() && self.axis_ref.is_none() && self.sketch.is_some() {
            self.active = RevolveSlot::Axis;
        }
    }

    /// Curves are held and no axis yet: a reference line clicked now is the
    /// axis they wait for, not one more curve.
    fn takes_axis(&self, cx: &Cx, item: &SelItem) -> bool {
        let line = |id: FeatureId| {
            (cx.doc.feature(id)).is_some_and(|f| matches!(f.kind, FeatureKind::RefLine(_)))
        };
        self.active == RevolveSlot::Profile
            && self.sketch.is_none()
            && !self.profile.items.is_empty()
            && !self.axis_outside()
            && matches!(item, SelItem::Feature(id) if line(*id))
    }

    fn surface(&self, cx: &Cx) -> Outcome<Body> {
        if self.profile.items.is_empty() {
            return Outcome::Missing("err_no_profile");
        }
        let Some(rev) = self.data() else {
            return Outcome::Missing("err_no_axis");
        };
        if self.limits.iter().any(LimitBox::waits) {
            return Outcome::Missing("err_gsd_missing");
        }
        if rev.references().any(|f| downstream(cx, self.editing, f)) {
            return Outcome::Failed("err_ref_later".into());
        }
        let feature = self.editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| body_now(cx, f);
        Outcome::of(crate::surface_sweep::revolve(
            &cx.doc, &cx.build, &rev, feature, &body,
        ))
    }
}

impl Command for RevolveCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.surface.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "gsd_revolve"
    }

    fn prompt(&self) -> &'static str {
        match (self.profile.items.is_empty(), self.active) {
            (true, RevolveSlot::Profile) => "prompt_gsd_profile",
            (_, RevolveSlot::Axis) => "prompt_revolve_axis",
            (_, RevolveSlot::Limit(_)) => "prompt_extrapolate_up_to",
            _ => "prompt_gsd_revolve_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn shown_sketch(&self) -> Option<FeatureId> {
        self.sketch
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                RevolveSlot::Profile => self.profile.filter(),
                RevolveSlot::Axis => SelFilter::SketchLine,
                RevolveSlot::Limit(_) => SelFilter::Wireframe,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: "f_profile",
                value: self.profile.slot(self.active == RevolveSlot::Profile),
            },
            self.profile.row(),
            Field {
                key: "f_revolve_axis",
                value: FieldValue::Slot {
                    filled: self
                        .axis_line
                        .map(Pick::Feature)
                        .or_else(|| self.axis_frame.map(Pick::Frame))
                        .or(self.axis_ref_pick)
                        .or_else(|| self.sketch.zip(self.axis).map(|(s, a)| Pick::Element(s, a))),
                    active: self.active == RevolveSlot::Axis,
                },
            },
        ];
        for (k, by) in [self.first, self.second].into_iter().enumerate() {
            let active = self.active == RevolveSlot::Limit(k);
            rows.extend(self.limits[k].angle_rows(ANGLE_KEYS[k], by, active));
        }
        rows.push(Field {
            key: "f_reversed",
            value: FieldValue::Bool(self.reversed),
        });
        rows.extend(feature::note_row(NOTE, self.surface.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.surface.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.profile.sync(cx);
        self.sketch = self.profile.sketch(cx);
        self.axis_ref_pick = self
            .axis_ref
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        self.limits.iter_mut().for_each(|l| l.sync(cx));
        // An axis line deleted from the sketch is dropped.
        if let (Some(sketch), Some(axis)) = (self.sketch, self.axis) {
            if cx
                .doc
                .sketch(sketch)
                .and_then(|s| s.element(axis))
                .is_none()
            {
                self.axis = None;
            }
        }
        self.surface = self.surface(cx).map(|b| preview_mesh(&b.solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        for (k, [kind, _, slot]) in ANGLE_KEYS.into_iter().enumerate() {
            match &value {
                FieldValue::Choice { selected, .. } if key == kind => {
                    self.limits[k].up_to = *selected == 1;
                    if self.limits[k].waits() {
                        self.active = RevolveSlot::Limit(k);
                    } else if self.active == RevolveSlot::Limit(k) {
                        self.active = RevolveSlot::Profile;
                    }
                }
                FieldValue::Slot { filled, active } if key == slot => {
                    if filled.is_none() {
                        self.limits[k].clear();
                    }
                    if *active {
                        self.active = RevolveSlot::Limit(k);
                    }
                }
                _ => {}
            }
        }
        match (key, value) {
            ("f_first_angle", FieldValue::Angle(v)) => self.first = v,
            ("f_second_angle", FieldValue::Angle(v)) => self.second = v,
            ("f_reversed", FieldValue::Bool(v)) => self.reversed = v,
            (SINGLE, FieldValue::Bool(v)) => self.profile.single = v,
            ("f_profile", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.profile.clear();
                    self.sketch = None;
                    if !self.axis_outside() {
                        self.axis = None;
                    }
                }
                if active {
                    self.active = RevolveSlot::Profile;
                }
            }
            ("f_revolve_axis", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.clear_axis();
                }
                if active {
                    self.active = RevolveSlot::Axis;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.takes_axis(cx, item) {
            self.active = RevolveSlot::Axis;
        }
        match (self.active, item) {
            (RevolveSlot::Profile, _) => {
                let before = self.sketch;
                self.refused = self.profile.take(cx, self.editing, item).err();
                if self.refused.is_none() {
                    self.default_axis(cx, before);
                }
            }
            (RevolveSlot::Limit(k), _) => self.refused = self.limits[k].take(cx, item).err(),
            (RevolveSlot::Axis, SelItem::Element { sketch, id })
                if Some(*sketch) == self.sketch =>
            {
                self.clear_axis();
                self.axis = Some(*id);
                self.active = RevolveSlot::Profile;
            }
            (RevolveSlot::Axis, SelItem::Feature(id))
                if cx
                    .doc
                    .feature(*id)
                    .is_some_and(|f| matches!(f.kind, FeatureKind::RefLine(_))) =>
            {
                self.clear_axis();
                self.axis_line = Some(*id);
                self.active = RevolveSlot::Profile;
            }
            (RevolveSlot::Axis, SelItem::Frame(frame)) if frame.part.is_axis() => {
                self.clear_axis();
                self.axis_frame = Some(*frame);
                self.active = RevolveSlot::Profile;
            }
            (RevolveSlot::Axis, SelItem::Sub { .. } | SelItem::Element { .. })
                if cx.accepts(SelFilter::SketchLine, item) =>
            {
                if let Some(r) = crate::transformation::reference_of(item) {
                    self.clear_axis();
                    self.axis_ref = Some(r);
                    self.active = RevolveSlot::Profile;
                }
            }
            _ => self.refused = Some("err_revolve_axis_ref"),
        }
        Flow::Continue
    }

    fn refusal(&self, _cx: &Cx, _item: &SelItem) -> Option<&'static str> {
        Some(match self.active {
            RevolveSlot::Profile => "err_gsd_profile_curve",
            RevolveSlot::Axis => "err_revolve_axis_ref",
            RevolveSlot::Limit(_) => "err_extrapolate_up_to",
        })
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        self.active != RevolveSlot::Profile || self.profile.wants(cx, item)
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.surface.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.surface(cx).ready()?;
        let rev = self.data().ok_or("err_no_profile")?;
        feature::commit(
            cx,
            self.editing,
            "Revolute",
            FeatureKind::SurfaceRevolve(rev),
        );
        Ok(Flow::Finish)
    }
}
