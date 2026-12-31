// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pad and Pocket: a sketch's profile extruded between two limits, added to
//! or removed from the body (docs/design/features.md §1, §2).

use super::feature::{self, Outcome};
use super::pad_ends::{self, FACES, POINTS, SUM};
use super::pad_options::PadOptions;
use super::profile_box::{ProfileBox, OUTLINES};
use crate::body::{Body, Failure};
use crate::build::extrusion_tool;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{Extrusion, FeatureId, FeatureKind, Limit, LimitType, ProfileSource, Reference};
use crate::extrude::{self, Kind};
use crate::grip::Grip;
use crate::i18n::Lang;
use crate::sketch::Support;
use crate::sketch_analysis::{analyse, projected_loops, Analysis};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

/// The note row of Pad and Pocket: why the values cannot make the tool.
const NOTE: &str = "f_extrude_state";
/// A hint row, while projected elements make nested loops of the profile.
const HINT: &str = "f_profile_hint";

/// The Type list of a limit, in `LimitType::ALL` order (i18n keys).
pub const LIMIT_TYPES: &[&str] = &[
    "lt_dimension",
    "lt_up_to_next",
    "lt_up_to_last",
    "lt_up_to_plane",
    "lt_up_to_surface",
    "lt_up_to_point",
];

/// The selection box that takes the next pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Profile,
    /// Some of the sketch's outlines (under More).
    Outlines,
    First,
    Second,
    /// The reference direction.
    Direction,
    /// More faces extruded like the profile (under More).
    Faces,
}

/// Pad and Pocket: extrude a sketch profile between two limits, adding to or
/// removing from the body. Also used to edit an existing one (Definition).
pub struct PadCommand {
    kind: Kind,
    editing: Option<FeatureId>,
    profile: ProfileBox,
    first: Limit,
    second: Limit,
    reversed: bool,
    mirrored: bool,
    /// Reverse Side, shown for an open profile.
    reverse_side: bool,
    active: Slot,
    /// What is wrong with the profile, when the sketch cannot be extruded.
    analysis: Option<Analysis>,
    /// Projected elements of the profile close a loop around another one.
    projected_loops: bool,
    /// The tool as of the last update: its mesh for the preview, or why it
    /// cannot be made.
    tool: Outcome<Mesh>,
    /// The last pick into a Limit box was of the wrong kind (an edge, a curved
    /// face for Up to plane): the note says why until the next change.
    limit_error: Option<&'static str>,
    /// The Direction Reference, with Normal to profile cleared: the line,
    /// edge or plane the profile is extruded along.
    direction: Option<Reference>,
    /// What the Direction box shows for `direction`.
    direction_pick: Option<Pick>,
    /// Thick Profile, the draft of the sides, where it begins and the points
    /// its limits end at.
    options: PadOptions,
    /// What the boxes of those points and of the further faces show.
    point_picks: [Option<Pick>; 2],
    faces_pick: Option<Pick>,
}

impl Default for PadCommand {
    fn default() -> Self {
        Self::new(Kind::Pad)
    }
}

/// The value of a Type row.
fn type_field(kind: LimitType) -> FieldValue {
    FieldValue::Choice {
        options: LIMIT_TYPES,
        selected: LimitType::ALL.iter().position(|k| *k == kind).unwrap_or(0),
    }
}

/// The rows that explain why a sketch cannot be used as a profile (Sketch
/// Analysis counts and its button); none when it can. Shared by every
/// sketch-based feature dialog.
pub(super) fn analysis_rows(analysis: Option<&Analysis>) -> Vec<Field> {
    let Some(a) = analysis.filter(|a| !a.usable()) else {
        return Vec::new();
    };
    let empty = a.profiles.is_empty() && a.problems.is_empty();
    let mut rows = vec![Field {
        key: "f_sketch_state",
        value: FieldValue::Info(if empty {
            "analysis_empty"
        } else if a.crossing().is_some() {
            "sketch_crosses"
        } else {
            "sketch_unusable"
        }),
    }];
    for (kind, n) in a.counts() {
        rows.push(Field {
            key: kind.key(),
            value: FieldValue::Count(n),
        });
    }
    rows.push(Field {
        key: "f_analyse_sketch",
        value: FieldValue::Button { enabled: true },
    });
    rows
}

/// The rows that say why a sketch-based feature cannot be made: the Sketch
/// Analysis rows when the sketch cannot be used as a profile, otherwise the
/// note row `note` with the failure (none when the feature can be made).
pub(super) fn state_rows(
    analysis: Option<&Analysis>,
    note: &'static str,
    failure: Option<&Failure>,
) -> Vec<Field> {
    let rows = analysis_rows(analysis);
    if !rows.is_empty() {
        return rows;
    }
    feature::note_row(note, failure).into_iter().collect()
}

/// The "Analyse sketch" button: opens the profile sketch in Sketch Analysis.
pub(super) fn press_analyse(
    cx: &mut Cx,
    sketch: Option<FeatureId>,
    key: &str,
) -> Result<Flow, &'static str> {
    if key == "f_analyse_sketch" {
        let sketch = sketch.ok_or("err_no_profile")?;
        cx.enter_sketch(sketch);
        if cx.active_sketch != Some(sketch) {
            return Err("err_no_sketch");
        }
        cx.follow_up = Some("sketch_analysis");
        return Ok(Flow::Finish);
    }
    Ok(Flow::Continue)
}

fn target_pick(target: Option<Support>) -> Option<Pick> {
    target.map(Support::pick)
}

impl PadCommand {
    pub fn new(kind: Kind) -> Self {
        let length = match kind {
            Kind::Pad => 20.0,
            Kind::Pocket => 10.0,
        };
        PadCommand {
            kind,
            editing: None,
            profile: ProfileBox::default(),
            first: Limit::dimension(length),
            second: Limit::dimension(0.0),
            reversed: false,
            mirrored: false,
            reverse_side: false,
            active: Slot::Profile,
            analysis: None,
            projected_loops: false,
            tool: Outcome::Missing("err_no_profile"),
            limit_error: None,
            direction: None,
            direction_pick: None,
            options: PadOptions::default(),
            point_picks: [None; 2],
            faces_pick: None,
        }
    }

    /// Starts with the length the user set (Options > Part).
    pub fn with_options(mut self, o: &kangal_core::options::Options) -> Self {
        let row = match self.kind {
            Kind::Pad => &crate::settings::PAD_LENGTH,
            Kind::Pocket => &crate::settings::POCKET_DEPTH,
        };
        self.first = Limit::dimension(o.length(row));
        self
    }

    pub fn pocket() -> Self {
        Self::new(Kind::Pocket)
    }

    pub fn edit(id: FeatureId, pad: &Extrusion) -> Self {
        Self::edit_kind(Kind::Pad, id, pad)
    }

    pub fn edit_kind(kind: Kind, id: FeatureId, ext: &Extrusion) -> Self {
        let profile = ProfileBox::of(ext.sketch, &ext.profile);
        let options = PadOptions::of(ext);
        PadCommand {
            kind,
            editing: Some(id),
            profile,
            options,
            first: ext.first,
            second: ext.second,
            reversed: ext.reversed,
            mirrored: ext.mirrored,
            reverse_side: ext.reverse_side,
            active: Slot::Profile,
            analysis: None,
            projected_loops: false,
            tool: Outcome::Missing("err_no_profile"),
            limit_error: None,
            direction: ext.direction.clone(),
            direction_pick: None,
            point_picks: [None; 2],
            faces_pick: None,
        }
    }

    fn pad(&self) -> Option<Extrusion> {
        let mut ext = Extrusion {
            first: self.first,
            second: self.second,
            reversed: self.reversed,
            mirrored: self.mirrored && self.first.kind == LimitType::Dimension,
            reverse_side: self.reverse_side,
            direction: self.direction.clone(),
            profile: self.profile.source(),
            ..Extrusion::new(self.profile.owner()?, 0.0)
        };
        self.options.write(&mut ext);
        Some(ext)
    }

    /// Mirrored extent applies to a Dimension first limit; it replaces the
    /// second limit.
    fn shows_second(&self) -> bool {
        !(self.mirrored && self.first.kind == LimitType::Dimension)
    }

    /// When redefining, a profile or limit created after the feature (for
    /// example a sketch on one of its own faces) cannot be used: it would
    /// depend on the feature itself.
    fn input_is_downstream(&self, cx: &Cx) -> bool {
        let Some(me) = self.editing else {
            return false;
        };
        let Some(ext) = self.pad() else {
            return false;
        };
        let inputs: Vec<FeatureId> = std::iter::once(ext.sketch)
            .chain(ext.targets())
            .chain(ext.direction.iter().flat_map(|r| r.features()))
            .chain(ext.ends.references().flat_map(|r| r.features()))
            .collect();
        inputs.into_iter().any(|f| cx.doc.is_downstream(f, me))
    }

    /// What the dialog's values make now: the tool, which the body before
    /// the feature takes as the update will (`feature::body_takes`).
    fn tool(&self, cx: &Cx) -> Outcome<Body> {
        let Some(pad) = self.pad() else {
            return Outcome::Missing("err_no_profile");
        };
        if self.input_is_downstream(cx) {
            return Outcome::Failed("err_ref_later".into());
        }
        let (base, adds, empty) = match self.kind {
            Kind::Pad => ("Pad", true, ""),
            Kind::Pocket => ("Pocket", false, "err_pocket_empty"),
        };
        Outcome::noted(
            extrusion_tool(&cx.doc, &cx.build, &pad, self.kind, self.editing).and_then(|tool| {
                feature::body_takes(cx, self.editing, base, adds, empty, &tool)
                    .map(|note| (tool, note))
            }),
        )
    }

    fn limit(&self, slot: Slot) -> &Limit {
        match slot {
            Slot::Second => &self.second,
            _ => &self.first,
        }
    }

    fn limit_mut(&mut self, slot: Slot) -> &mut Limit {
        match slot {
            Slot::Second => &mut self.second,
            _ => &mut self.first,
        }
    }

    /// The rows of one limit: Type, then what that type needs.
    fn limit_fields(&self, limit: &Limit, second: bool) -> Vec<Field> {
        let key = |first: &'static str, second_key: &'static str| {
            if second {
                second_key
            } else {
                first
            }
        };
        let slot = if second { Slot::Second } else { Slot::First };
        let mut rows = vec![Field {
            key: key("f_type", "f_type2"),
            value: type_field(limit.kind),
        }];
        match limit.kind {
            LimitType::Dimension => rows.push(Field {
                key: key("f_length", "f_length2"),
                value: FieldValue::Length(limit.length),
            }),
            kind => {
                if kind.has_target() {
                    rows.push(Field {
                        key: key("f_limit", "f_limit2"),
                        value: FieldValue::Slot {
                            filled: target_pick(limit.target),
                            active: self.active == slot,
                        },
                    });
                }
                if kind == LimitType::UpToPoint {
                    let point = self.options.ends.points()[usize::from(second)];
                    rows.push(Field {
                        key: key(POINTS[0], POINTS[1]),
                        value: FieldValue::Slot {
                            filled: point.and(self.point_picks[usize::from(second)]),
                            active: self.active == slot,
                        },
                    });
                }
                rows.push(Field {
                    key: key("f_offset", "f_offset2"),
                    value: FieldValue::Length(limit.offset),
                });
            }
        }
        rows
    }

    fn set_type(&mut self, slot: Slot, selected: usize) {
        let Some(&kind) = LimitType::ALL.get(selected) else {
            return;
        };
        self.limit_mut(slot).kind = kind;
        if kind.has_target() || kind == LimitType::UpToPoint {
            // The Limit box waits for the plane or face.
            self.active = slot;
        } else if self.active == slot {
            self.active = Slot::Profile;
        }
    }
}

impl Command for PadCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.tool.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Pad => "pad",
            Kind::Pocket => "pocket",
        }
    }

    fn prompt(&self) -> &'static str {
        let point = |second: bool, limit: &Limit| {
            limit.kind == LimitType::UpToPoint
                && self.options.ends.points()[usize::from(second)].is_none()
        };
        match self.active {
            Slot::First if point(false, &self.first) => return "prompt_limit_point",
            Slot::Second if point(true, &self.second) => return "prompt_limit_point",
            _ => {}
        }
        let waits = |limit: &Limit| limit.kind.has_target() && limit.target.is_none();
        let limit_waits = match self.active {
            Slot::Profile => false,
            Slot::Outlines => return "prompt_profile_outlines",
            Slot::Direction => return "prompt_extrude_direction",
            Slot::Faces => return "prompt_extrude_faces",
            Slot::First => waits(&self.first),
            Slot::Second => waits(&self.second),
        };
        let surface = match self.active {
            Slot::Second => self.second.kind == LimitType::UpToSurface,
            _ => self.first.kind == LimitType::UpToSurface,
        };
        match (self.kind, self.profile.owner().is_none(), limit_waits) {
            (_, _, true) if surface => "prompt_limit_surface",
            (_, false, true) | (_, true, true) => "prompt_limit",
            (Kind::Pad, true, _) => "prompt_pad_profile",
            (Kind::Pocket, true, _) => "prompt_pocket_profile",
            (Kind::Pad, false, _) => "prompt_pad_define",
            (Kind::Pocket, false, _) => "prompt_pocket_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, cx: &Cx) -> Vec<Grip> {
        let Some(ext) = self.pad() else {
            return Vec::new();
        };
        let shape = self.tool.made().and_then(Mesh::bounds);
        let shape = shape.map(|(lo, hi)| (lo + hi) / 2.0);
        let axis = extrude::grip_axis(&cx.doc, &cx.build, &ext, self.kind, self.editing, shape);
        let Some((at, dir)) = axis else {
            return Vec::new();
        };
        // One length for both sides together grows on both.
        let length = Grip::line("f_length", at, dir);
        let length = match ext.first_limit().length == ext.first.length {
            true => length,
            false => length.per(2.0),
        };
        vec![
            length,
            Grip::line("f_length2", at, -dir),
            Grip::flip("f_reversed", at, -dir),
        ]
    }

    fn request(&self) -> Request {
        let pick = match self.active {
            Slot::Profile => SelFilter::Profile,
            Slot::Outlines => SelFilter::ProfileOutline,
            // Up to plane takes a plane or a planar face, Up to surface also a
            // cylindrical, conical, spherical or toroidal face
            // (docs/design/up-to-surface.md). The box sees all geometry, so
            // what it cannot take is refused in words (`pick`), as in the
            // Hole's Limit box.
            Slot::First | Slot::Second => SelFilter::Geometry,
            // A line, a straight edge, a plane or a planar face.
            Slot::Direction => SelFilter::Direction,
            Slot::Faces => SelFilter::Geometry,
        };
        Request {
            pick: Some(pick),
            point: false,
            dialog: true,
        }
    }

    fn refined(&self) -> bool {
        self.profile.is_partial() || self.options.refined()
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = self.limit_fields(&self.first, false);
        rows.push(Field {
            key: "f_profile",
            value: FieldValue::Slot {
                filled: self.profile.filled(),
                active: self.active == Slot::Profile,
            },
        });
        if self.first.kind == LimitType::Dimension {
            rows.push(Field {
                key: "f_mirrored",
                value: FieldValue::Bool(self.mirrored),
            });
            if self.mirrored {
                rows.extend(self.options.ends.whole_rows());
            }
        }
        rows.push(Field {
            key: "f_reversed",
            value: FieldValue::Bool(self.reversed),
        });
        // Direction: empty is Normal to profile.
        rows.push(Field {
            key: "f_direction",
            value: FieldValue::Slot {
                filled: self.direction.as_ref().and(self.direction_pick),
                active: self.active == Slot::Direction,
            },
        });
        // An open profile: the side of it the material closes.
        if self.analysis.as_ref().is_some_and(|a| a.open_ends > 0) {
            rows.push(Field {
                key: "f_reverse_side",
                value: FieldValue::Bool(self.reverse_side),
            });
        }
        if self.shows_second() {
            rows.extend(self.limit_fields(&self.second, true));
        }
        rows.extend(self.options.rows());
        rows.extend(state_rows(
            self.analysis.as_ref(),
            NOTE,
            self.tool.failure(),
        ));
        if self.projected_loops {
            rows.push(Field {
                key: HINT,
                value: FieldValue::Text,
            });
        }
        rows.push(more_heading());
        rows.extend(self.options.more_rows());
        rows.extend(self.options.ends.more_rows(
            self.kind,
            matches!(self.profile.source(), Some(ProfileSource::Geometry(_))),
            self.faces_pick,
            self.active == Slot::Faces,
        ));
        rows.extend(self.profile.outlines_row(self.active == Slot::Outlines));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == HINT {
            return crate::i18n::tr(lang, "hint_projected_loops").to_string();
        }
        if key == SUM {
            return self.options.ends.sum(self.first.length);
        }
        feature::note_text(key, NOTE, self.tool.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.direction_pick = self
            .direction
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        let pick = |r: &Reference| crate::transformation::pick_of(cx, r);
        let ends = &self.options.ends.data;
        self.point_picks = [&ends.point, &ends.point2].map(|p| p.as_ref().map(pick));
        self.faces_pick = ends.faces.last().map(pick);
        self.profile.sync(cx);
        // A thick profile need not be closed: the analysis of a closed
        // profile does not apply.
        let sketch = self.profile.used(&cx.doc).filter(|_| !self.options.thick);
        self.analysis = sketch.as_deref().map(analyse);
        self.projected_loops = match (sketch.as_deref(), &self.analysis) {
            (Some(s), Some(a)) => a.usable() && projected_loops(s, a),
            _ => false,
        };
        self.tool = match self.limit_error {
            Some(key) => Outcome::Failed(key.into()),
            None => self.tool(cx).map(|tool| preview_mesh(&tool.solid)),
        };
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        press_analyse(cx, self.profile.sketch(), key)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.limit_error = None;
        if self.options.set(key, &value) {
            return;
        }
        match (key, value) {
            ("f_length", FieldValue::Length(v)) => self.first.length = v,
            ("f_length2", FieldValue::Length(v)) => self.second.length = v,
            ("f_offset", FieldValue::Length(v)) => self.first.offset = v,
            ("f_offset2", FieldValue::Length(v)) => self.second.offset = v,
            ("f_mirrored", FieldValue::Bool(v)) => self.mirrored = v,
            ("f_reversed", FieldValue::Bool(v)) => self.reversed = v,
            ("f_reverse_side", FieldValue::Bool(v)) => self.reverse_side = v,
            ("f_type", FieldValue::Choice { selected, .. }) => self.set_type(Slot::First, selected),
            ("f_type2", FieldValue::Choice { selected, .. }) => {
                self.set_type(Slot::Second, selected)
            }
            ("f_profile", FieldValue::Slot { filled, active }) => {
                match filled {
                    // A sketch put in without a click (the agent interface).
                    Some(Pick::Feature(id)) if self.profile.owner() != Some(id) => {
                        self.profile.set_sketch(id)
                    }
                    Some(_) => {}
                    None => self.profile.clear(),
                }
                if active {
                    self.active = Slot::Profile;
                }
            }
            (OUTLINES, FieldValue::Slot { filled, active }) => {
                // Emptied: the whole sketch again.
                if filled.is_none() {
                    self.profile.clear_outlines();
                }
                if active {
                    self.active = Slot::Outlines;
                }
            }
            ("f_direction", FieldValue::Slot { filled, active }) => {
                // Emptied: Normal to profile again.
                if filled.is_none() {
                    self.direction = None;
                    self.direction_pick = None;
                }
                if active {
                    self.active = Slot::Direction;
                }
            }
            (key, FieldValue::Slot { filled, active }) if POINTS.contains(&key) => {
                let second = key == POINTS[1];
                if filled.is_none() {
                    *self.options.ends.point_mut(second) = None;
                }
                if active {
                    self.active = if second { Slot::Second } else { Slot::First };
                }
            }
            (FACES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.options.ends.data.faces.clear();
                }
                if active {
                    self.active = Slot::Faces;
                }
            }
            (key @ ("f_limit" | "f_limit2"), FieldValue::Slot { filled, active }) => {
                let slot = if key == "f_limit" {
                    Slot::First
                } else {
                    Slot::Second
                };
                let target = filled.and_then(Support::from_pick);
                self.limit_mut(slot).target = target;
                if active {
                    self.active = slot;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.limit_error = None;
        match (self.active, item) {
            (Slot::Profile, item) => {
                self.profile.take(&cx.doc, item);
            }
            (Slot::Outlines, item) => {
                self.profile.take_outline(item);
            }
            (Slot::Direction, item) => {
                let suits = crate::transformation::item_geometry(cx, item)
                    .is_some_and(|g| g.suits(SelFilter::Direction));
                match crate::transformation::reference_of(item).filter(|_| suits) {
                    Some(r) => {
                        self.direction_pick = Some(crate::transformation::pick_of(cx, &r));
                        self.direction = Some(r);
                        self.active = Slot::Profile;
                    }
                    None => self.limit_error = Some("err_ref_not_direction"),
                }
            }
            (Slot::Faces, item) => {
                if let Err(key) = self.options.ends.take_face(cx, item) {
                    self.limit_error = Some(key);
                }
            }
            (slot @ (Slot::First | Slot::Second), item)
                if self.limit(slot).kind == LimitType::UpToPoint =>
            {
                match pad_ends::point_of(cx, item) {
                    Some(point) => *self.options.ends.point_mut(slot == Slot::Second) = Some(point),
                    None => self.limit_error = Some("err_limit_point_kind"),
                }
            }
            (slot @ (Slot::First | Slot::Second), item) => {
                // A pick the box cannot take is refused in words, as the
                // Hole's Limit box does: an edge, a vertex, a curved face for
                // Up to plane.
                let surface = self.limit_mut(slot).kind == LimitType::UpToSurface;
                let (filter, refused) = if surface {
                    (SelFilter::RefSurface, "err_limit_surface_kind")
                } else {
                    (SelFilter::Plane, "err_limit_plane_kind")
                };
                match Support::of_item(item).filter(|_| cx.accepts(filter, item)) {
                    Some(support) => self.limit_mut(slot).target = Some(support),
                    None => self.limit_error = Some(refused),
                }
            }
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
        // The profile and the limits must make a tool now; the dialog's note
        // says why not (features.md §11). A pick the Limit or Direction
        // box refused is named first, as the Hole does.
        if let Some(key) = self.limit_error {
            return Err(key);
        }
        self.tool(cx).ready()?;
        let pad = self.pad().ok_or("err_no_profile")?;
        let (kind, base) = match self.kind {
            Kind::Pad => (FeatureKind::Pad(pad), "Pad"),
            Kind::Pocket => (FeatureKind::Pocket(pad), "Pocket"),
        };
        feature::commit(cx, self.editing, base, kind);
        // The consumed sketch goes to the hidden space (the same
        // undo step).
        self.profile.hide(cx);
        Ok(Flow::Finish)
    }
}
