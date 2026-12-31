// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft and Groove: revolve a sketch's profile about a line of the sketch,
//! adding to or removing from the body (docs/design/features.md §6).
//!
//! The Axis box also takes a reference line, an axis of an axis system, a
//! straight edge of the body or a cylindrical or conical face (its axis).
//! Thick Profile (Thin Shaft / Thin Groove, revolve.md §7)
//! thickens the profile's curves, so an open profile can be revolved.

use super::feature::{self, Outcome};
use super::pad::{press_analyse, state_rows};
use super::profile_box::{ProfileBox, OUTLINES};
use super::shaft_limits::ShaftLimits;
use crate::body::Body;
use crate::build::revolution_tool;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference, Revolution, ThinProfile};
use crate::grip::{places, Grip};
use crate::i18n::Lang;
use crate::revolution::sketch_axis;
use crate::sketch::{ElementId, Support};
use crate::sketch_analysis::{analyse, Analysis};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::f64::consts::TAU;

/// The note row of Shaft and Groove: why the values cannot make the tool.
const NOTE: &str = "f_revolve_state";

/// Whether the revolved profile is added (Shaft) or removed (Groove).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevKind {
    Shaft,
    Groove,
}

/// The selection box that takes the next pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Profile,
    /// Some of the sketch's outlines (under More).
    Outlines,
    Axis,
    /// What the first (0) or second (1) side turns up to.
    Limit(usize),
}

/// The Shaft / Groove Definition dialog; also used to redefine one.
pub struct ShaftCommand {
    kind: RevKind,
    editing: Option<FeatureId>,
    profile: ProfileBox,
    axis: Option<ElementId>,
    /// A reference line as the axis, instead of a line of the sketch
    /// (features.md §16).
    axis_line: Option<FeatureId>,
    /// An axis of an axis system or of the part origin (features.md §18).
    axis_frame: Option<crate::reference::FrameRef>,
    /// A straight edge, or a cylindrical or conical face, of the body.
    axis_ref: Option<Reference>,
    /// What the Axis box shows for `axis_ref`, as of the last update.
    axis_ref_pick: Option<Pick>,
    /// Thick Profile, and its values (kept while it is unchecked).
    thick: bool,
    thin: ThinProfile,
    first: f64,
    second: f64,
    reversed: bool,
    /// Of a groove's open profile: the side away from the axis.
    reverse_side: bool,
    limits: ShaftLimits,
    /// Why the last pick for a limit was refused.
    refused: Option<&'static str>,
    active: Slot,
    /// What is wrong with the profile, when the sketch cannot be revolved.
    analysis: Option<Analysis>,
    /// The tool as of the last update: its mesh for the preview, or why it
    /// cannot be made.
    tool: Outcome<Mesh>,
}

impl ShaftCommand {
    pub fn new(kind: RevKind) -> Self {
        ShaftCommand {
            kind,
            editing: None,
            profile: ProfileBox::default(),
            axis: None,
            axis_line: None,
            axis_frame: None,
            axis_ref: None,
            axis_ref_pick: None,
            thick: false,
            thin: ThinProfile::new(),
            first: TAU,
            second: 0.0,
            reversed: false,
            reverse_side: false,
            limits: ShaftLimits::default(),
            refused: None,
            active: Slot::Profile,
            analysis: None,
            tool: Outcome::Missing("err_no_profile"),
        }
    }

    pub fn edit(kind: RevKind, id: FeatureId, rev: &Revolution) -> Self {
        let profile = ProfileBox::of(rev.sketch, &rev.profile);
        ShaftCommand {
            editing: Some(id),
            profile,
            axis: (!rev.axis_outside_sketch()).then_some(rev.axis),
            axis_line: rev.axis_line,
            axis_frame: rev.axis_frame,
            axis_ref: rev.axis_ref.clone(),
            thick: rev.thin.is_some(),
            thin: rev.thin.unwrap_or_default(),
            first: rev.first,
            second: rev.second,
            reversed: rev.reversed,
            reverse_side: rev.reverse_side,
            limits: ShaftLimits::of(rev),
            ..Self::new(kind)
        }
    }

    fn revolution(&self) -> Option<Revolution> {
        let outside =
            self.axis_line.is_some() || self.axis_frame.is_some() || self.axis_ref.is_some();
        let axis = if outside {
            self.axis.unwrap_or(ElementId(0))
        } else {
            self.axis?
        };
        let mut rev = Revolution {
            profile: self.profile.source(),
            first: self.first,
            second: self.second,
            reversed: self.reversed,
            reverse_side: self.reverse_side,
            axis_line: self.axis_line,
            axis_frame: self.axis_frame,
            axis_ref: self.axis_ref.clone(),
            thin: self.thick.then_some(self.thin),
            ..Revolution::new(self.profile.owner()?, axis)
        };
        self.limits.write(&mut rev);
        Some(rev)
    }

    /// Empties the Axis box.
    fn clear_axis(&mut self) {
        self.axis = None;
        self.axis_line = None;
        self.axis_frame = None;
        self.axis_ref = None;
    }

    /// A new profile: its sketch's own axis is the default axis; without
    /// one, the Axis box waits for a line of the sketch.
    /// A face or a curve has no axis: one picked before it stays, else the
    /// Axis box waits.
    fn set_profile(&mut self, cx: &Cx, item: &SelItem) {
        let before = self.profile.clone();
        if !self.profile.take(&cx.doc, item) || self.profile.owner() == before.owner() {
            return;
        }
        let sketch = self.profile.sketch();
        if let Some(sketch) = sketch {
            self.clear_axis();
            self.axis = cx.doc.sketch(sketch).and_then(sketch_axis);
        } else {
            self.axis = None;
        }
        let outside =
            self.axis_line.is_some() || self.axis_frame.is_some() || self.axis_ref.is_some();
        if self.axis.is_none() && !outside {
            self.active = Slot::Axis;
        }
    }

    /// What the dialog's values make now: the tool, which the body before
    /// the feature takes as the update will (`feature::body_takes`).
    fn tool(&self, cx: &Cx) -> Outcome<Body> {
        if self.profile.owner().is_none() {
            return Outcome::Missing("err_no_profile");
        }
        let Some(rev) = self.revolution() else {
            return Outcome::Missing("err_no_axis");
        };
        if let Some(key) = self.refused {
            return Outcome::Failed(key.into());
        }
        if self.limits.is_missing() {
            return Outcome::Missing("err_turn_limit_missing");
        }
        let line_downstream = match self.editing {
            Some(me) => rev
                .axis_features()
                .chain(rev.stop_features())
                .any(|f| f != me && cx.doc.is_downstream(f, me)),
            None => false,
        };
        if self.input_is_downstream(cx) || line_downstream {
            return Outcome::Failed("err_ref_later".into());
        }
        let (base, adds, empty) = match self.kind {
            RevKind::Shaft => ("Shaft", true, ""),
            RevKind::Groove => ("Groove", false, "err_groove_empty"),
        };
        Outcome::noted(
            revolution_tool(&cx.doc, &cx.build, &rev, self.editing, adds).and_then(|tool| {
                feature::body_takes(cx, self.editing, base, adds, empty, &tool)
                    .map(|note| (tool, note))
            }),
        )
    }

    /// Can the groove take either side of its profile: an open one that is
    /// not thickened (the analysis is of such a one only)?
    fn has_two_sides(&self) -> bool {
        self.kind == RevKind::Groove && self.analysis.as_ref().is_some_and(|a| a.open_ends > 0)
    }

    /// When redefining, a sketch created after the feature cannot be used.
    fn input_is_downstream(&self, cx: &Cx) -> bool {
        match (self.editing, self.profile.owner()) {
            (Some(me), Some(sketch)) => cx.doc.is_downstream(sketch, me),
            _ => false,
        }
    }
}

impl Command for ShaftCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.tool.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        match self.kind {
            RevKind::Shaft => "shaft",
            RevKind::Groove => "groove",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.profile.owner(), self.active) {
            (None, Slot::Profile) => "prompt_revolve_profile",
            (_, Slot::Outlines) => "prompt_profile_outlines",
            (_, Slot::Axis) => "prompt_revolve_axis",
            (_, Slot::Limit(_)) => "prompt_limit_surface",
            _ => match self.kind {
                RevKind::Shaft => "prompt_shaft_define",
                RevKind::Groove => "prompt_groove_define",
            },
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, cx: &Cx) -> Vec<Grip> {
        let Some(rev) = self.revolution() else {
            return Vec::new();
        };
        let shape = self.tool.made().and_then(Mesh::bounds);
        let shape = shape.map(|(lo, hi)| (lo + hi) / 2.0);
        let turn = places::revolution(&cx.doc, &cx.build, &rev, self.editing, shape);
        let Some(t) = turn else {
            return Vec::new();
        };
        vec![
            Grip::circle("f_first_angle", t.centre, t.axis, t.x, t.radius),
            Grip::circle("f_second_angle", t.centre, -t.axis, t.x, t.radius),
            Grip::flip("f_reversed", t.centre + t.x * t.radius, t.x.cross(t.axis)),
        ]
    }

    /// The profile's sketch stays visible while the dialog is open, as it is
    /// during creation, so that a line of it can be picked as the axis.
    fn shown_sketch(&self) -> Option<FeatureId> {
        self.profile.sketch()
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Slot::Profile => SelFilter::Profile,
                Slot::Outlines => SelFilter::ProfileOutline,
                Slot::Axis => SelFilter::SketchLine,
                // What it cannot take is refused in words, as for a pad.
                Slot::Limit(_) => SelFilter::Geometry,
            }),
            point: false,
            dialog: true,
        }
    }

    fn refined(&self) -> bool {
        self.profile.is_partial() || self.limits.refined()
    }

    fn fields(&self) -> Vec<Field> {
        let angles = [
            ("f_first_angle", self.first),
            ("f_second_angle", self.second),
        ];
        let angles = angles.into_iter().enumerate();
        let mut rows: Vec<Field> = angles
            .filter(|(i, _)| self.limits.by_angle(*i))
            .map(|(_, (key, angle))| Field {
                key,
                value: FieldValue::Angle(angle),
            })
            .collect();
        rows.extend([
            Field {
                key: "f_profile",
                value: FieldValue::Slot {
                    filled: self.profile.filled(),
                    active: self.active == Slot::Profile,
                },
            },
            Field {
                key: "f_revolve_axis",
                value: FieldValue::Slot {
                    filled: self
                        .axis_line
                        .map(Pick::Feature)
                        .or_else(|| self.axis_frame.map(Pick::Frame))
                        .or(self.axis_ref_pick)
                        .or_else(|| {
                            self.profile
                                .sketch()
                                .zip(self.axis)
                                .map(|(s, a)| Pick::Element(s, a))
                        }),
                    active: self.active == Slot::Axis,
                },
            },
            Field {
                key: "f_reversed",
                value: FieldValue::Bool(self.reversed),
            },
        ]);
        if self.has_two_sides() {
            rows.push(Field {
                key: "f_reverse_side",
                value: FieldValue::Bool(self.reverse_side),
            });
        }
        rows.push(Field {
            key: "f_revolve_thick",
            value: FieldValue::Bool(self.thick),
        });
        if self.thick {
            rows.push(Field {
                key: "f_revolve_thickness1",
                value: FieldValue::Length(self.thin.thickness1),
            });
            // Neutral Fiber: symmetric about the profile, the second
            // thickness has no say (it is greyed).
            if !self.thin.neutral {
                rows.push(Field {
                    key: "f_revolve_thickness2",
                    value: FieldValue::Length(self.thin.thickness2),
                });
            }
            rows.push(Field {
                key: "f_revolve_neutral",
                value: FieldValue::Bool(self.thin.neutral),
            });
            rows.push(Field {
                key: "f_revolve_merge_ends",
                value: FieldValue::Bool(self.thin.merge_ends),
            });
        }
        // A missing axis is said by the prompt and on OK only; the note
        // says why chosen inputs cannot be revolved.
        rows.extend(state_rows(
            self.analysis.as_ref(),
            NOTE,
            self.tool.failure(),
        ));
        rows.push(more_heading());
        rows.extend(self.limits.rows(match self.active {
            Slot::Limit(i) => Some(i),
            _ => None,
        }));
        rows.extend(self.profile.outlines_row(self.active == Slot::Outlines));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.tool.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        // A thick profile need not be closed: the analysis of a closed
        // profile does not apply.
        self.profile.sync(cx);
        self.analysis = self
            .profile
            .used(&cx.doc)
            .filter(|_| !self.thick)
            .map(|s| analyse(&s));
        self.axis_ref_pick = self
            .axis_ref
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        // An axis that no longer exists (deleted in the sketch) is dropped.
        if let (Some(sketch), Some(axis)) = (self.profile.sketch(), self.axis) {
            if cx
                .doc
                .sketch(sketch)
                .and_then(|s| s.element(axis))
                .is_none()
            {
                self.axis = None;
            }
        }
        self.tool = self.tool(cx).map(|tool| preview_mesh(&tool.solid));
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        press_analyse(cx, self.profile.sketch(), key)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        if let Some(i) = self.limits.set(key, &value) {
            self.active = Slot::Limit(i);
        } else if matches!(self.active, Slot::Limit(i) if !self.limits.takes_face(i)) {
            self.active = Slot::Profile;
        }
        match (key, value) {
            (OUTLINES, FieldValue::Slot { filled, active }) => {
                // Emptied: the whole sketch again.
                if filled.is_none() {
                    self.profile.clear_outlines();
                }
                if active {
                    self.active = Slot::Outlines;
                }
            }
            ("f_first_angle", FieldValue::Angle(v)) => self.first = v,
            ("f_second_angle", FieldValue::Angle(v)) => self.second = v,
            ("f_reversed", FieldValue::Bool(v)) => self.reversed = v,
            ("f_reverse_side", FieldValue::Bool(v)) => self.reverse_side = v,
            ("f_revolve_thick", FieldValue::Bool(v)) => self.thick = v,
            ("f_revolve_neutral", FieldValue::Bool(v)) => self.thin.neutral = v,
            ("f_revolve_merge_ends", FieldValue::Bool(v)) => self.thin.merge_ends = v,
            ("f_revolve_thickness1", FieldValue::Length(v)) => self.thin.thickness1 = v,
            ("f_revolve_thickness2", FieldValue::Length(v)) => self.thin.thickness2 = v,
            ("f_profile", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.profile.clear();
                    self.clear_axis();
                }
                if active {
                    self.active = Slot::Profile;
                }
            }
            ("f_revolve_axis", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.clear_axis();
                }
                if active {
                    self.active = Slot::Axis;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match (self.active, item) {
            (Slot::Limit(i), item) => {
                match Support::of_item(item).filter(|_| cx.accepts(SelFilter::RefSurface, item)) {
                    Some(target) => self.limits.take(i, target),
                    None => self.refused = Some("err_limit_surface_kind"),
                }
            }
            (Slot::Profile, item) => self.set_profile(cx, item),
            (Slot::Outlines, item) => {
                self.profile.take_outline(item);
            }
            // A line of the profile's sketch (an axis in another sketch's
            // plane is not taken yet).
            (Slot::Axis, SelItem::Element { sketch, id })
                if Some(*sketch) == self.profile.sketch() =>
            {
                self.clear_axis();
                self.axis = Some(*id);
                self.active = Slot::Profile;
            }
            // A reference line (features.md §16).
            (Slot::Axis, SelItem::Feature(id))
                if cx
                    .doc
                    .feature(*id)
                    .is_some_and(|f| matches!(f.kind, FeatureKind::RefLine(_))) =>
            {
                self.clear_axis();
                self.axis_line = Some(*id);
                self.active = Slot::Profile;
            }
            // An axis of an axis system or an arrow of the part origin.
            (Slot::Axis, SelItem::Frame(frame)) if frame.part.is_axis() => {
                self.clear_axis();
                self.axis_frame = Some(*frame);
                self.active = Slot::Profile;
            }
            // A straight edge of the body, or a cylindrical or conical face
            // standing for its axis.
            (Slot::Axis, SelItem::Sub { .. }) if cx.accepts(SelFilter::SketchLine, item) => {
                if let Some(r) = crate::transformation::reference_of(item) {
                    self.clear_axis();
                    self.axis_ref = Some(r);
                    self.active = Slot::Profile;
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.tool.made().cloned()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// Also on a Generative Texture result, in the set that holds it.
    fn acts_on_texture(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The profile, axis and angles must make a tool now; the dialog's
        // note says why not (features.md §11).
        self.tool(cx).ready()?;
        let rev = self.revolution().ok_or("err_no_profile")?;
        let (kind, base) = match self.kind {
            RevKind::Shaft => (FeatureKind::Shaft(rev), "Shaft"),
            RevKind::Groove => (FeatureKind::Groove(rev), "Groove"),
        };
        feature::commit(cx, self.editing, base, kind);
        // The consumed sketch goes to the hidden space (the same
        // undo step).
        self.profile.hide(cx);
        Ok(Flow::Finish)
    }
}
