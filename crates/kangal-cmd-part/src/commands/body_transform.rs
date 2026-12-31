// SPDX-License-Identifier: AGPL-3.0-or-later
//! Translation, Rotation, Symmetry and Scaling of the body (the
//! Transformation Features): one dialog type for the four, also used to
//! redefine one (docs/design/features.md §9, transform.md §8).
//!
//! The dialog opens at once. Its first row says how the transformation is
//! defined (Translation: Direction, distance / Point to point / Coordinates;
//! Rotation: Axis-Angle / Axis-Two Elements / Three Points; Symmetry: the
//! type the reference gives); only the rows of that definition follow. The
//! active box takes what is selected when the command starts and what is
//! clicked afterwards, then the next empty box of the definition becomes
//! active; an empty box is not an error, OK then says what is missing. The
//! preview is the body moved.

use super::choices::{PART_TRANSLATION_MODES, ROTATION_MODES};
use super::feature::{self, Outcome};
use super::scaling_size::ScalingSize;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{
    FeatureId, FeatureKind, Reference, Rotation, RotationMode, Symmetry, Translation,
    TranslationMode,
};
use crate::i18n::Lang;
use crate::transformation::{self, Geometry};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

/// The note row: why the values cannot make the transformation.
const NOTE: &str = "f_transform_state";

/// Which transformation the dialog defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Translation,
    Rotation,
    Symmetry,
    Scaling,
    /// Axis To Axis: from a reference axis system to a target.
    AxisToAxis,
    /// Affinity: a ratio along each axis of an axis system.
    Affinity,
}

/// The options of the Translate dialog of a surface or curve (Generative
/// Shape Design), in `TranslationMode` order of its two modes.
pub const TRANSLATION_MODES: &[&str] = &["tr_mode_direction", "tr_mode_coordinates"];

/// Affinity's ratio rows along X, Y and Z.
const AFFINITY_RATIOS: [&str; 3] = ["f_aff_x", "f_aff_y", "f_aff_z"];

/// A selection box of the dialog: the main reference (direction, axis,
/// symmetry or scaling reference) or extra box `k` (points, elements).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Main,
    Extra(usize),
}

/// The Translate / Rotate / Symmetry Definition dialog.
pub struct BodyTransform {
    kind: Kind,
    editing: Option<FeatureId>,
    mode: TranslationMode,
    rot_mode: RotationMode,
    /// The direction, axis or symmetry reference.
    reference: Option<Reference>,
    /// Point to Point's start and end; Two Elements' first and second
    /// element; Three Points' three points.
    extra: [Option<Reference>; 3],
    distance: f64,
    vector: DVec3,
    angle: f64,
    /// Scaling's ratio.
    ratio: f64,
    /// The size it gives.
    size: ScalingSize,
    /// Affinity's ratios along X, Y and Z.
    ratios: [f64; 3],
    /// The box the next pick fills.
    active: Slot,
    /// The moved body as of the last update, for the preview, or why it
    /// cannot be made.
    result: Outcome<Mesh>,
    /// The type the reference gives a symmetry (an i18n key).
    sym_type: &'static str,
    /// What the boxes show, as of the last update.
    shown: Option<Pick>,
    shown_extra: [Option<Pick>; 3],
    /// The name of the body it moves, for the read-only Element row (the
    /// dialog names the body there).
    element: String,
}

impl BodyTransform {
    pub fn new(kind: Kind) -> Self {
        BodyTransform {
            kind,
            editing: None,
            mode: TranslationMode::Direction,
            rot_mode: RotationMode::AxisAngle,
            reference: None,
            extra: [None, None, None],
            distance: 10.0,
            vector: DVec3::ZERO,
            angle: 90f64.to_radians(),
            ratio: 1.0,
            size: ScalingSize::default(),
            ratios: [1.0; 3],
            active: Slot::Main,
            result: Outcome::Missing(""),
            sym_type: "sym_type_none",
            shown: None,
            shown_extra: [None, None, None],
            element: String::new(),
        }
    }

    /// Redefines the transformation feature `id`.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<Self> {
        let extra = |refs: &[Reference]| {
            let mut out = [None, None, None];
            for (slot, r) in out.iter_mut().zip(refs) {
                *slot = Some(r.clone());
            }
            out
        };
        let mut cmd = match kind {
            FeatureKind::Translation(t) => BodyTransform {
                mode: t.mode,
                reference: t.direction.clone(),
                extra: extra(&t.points),
                distance: t.distance,
                vector: t.vector,
                ..Self::new(Kind::Translation)
            },
            FeatureKind::Rotation(r) => BodyTransform {
                rot_mode: r.mode,
                reference: r.axis.clone(),
                extra: extra(&r.elements),
                angle: r.angle,
                ..Self::new(Kind::Rotation)
            },
            FeatureKind::Symmetry(s) => BodyTransform {
                reference: Some(s.reference.clone()),
                ..Self::new(Kind::Symmetry)
            },
            FeatureKind::Scaling(s) => BodyTransform {
                reference: Some(s.reference.clone()),
                ratio: s.ratio,
                ..Self::new(Kind::Scaling)
            },
            FeatureKind::AxisToAxis(a) => BodyTransform {
                reference: Some(a.reference.clone()),
                extra: [Some(a.target.clone()), None, None],
                ..Self::new(Kind::AxisToAxis)
            },
            FeatureKind::Affinity(a) => BodyTransform {
                reference: a.origin.clone(),
                extra: [a.plane.clone(), a.axis.clone(), None],
                ratios: a.ratios,
                ..Self::new(Kind::Affinity)
            },
            _ => return None,
        };
        cmd.editing = Some(id);
        cmd.active = cmd.slots().first().copied().unwrap_or(Slot::Main);
        Some(cmd)
    }

    /// The boxes of the current definition, in dialog order.
    fn slots(&self) -> Vec<Slot> {
        match (self.kind, self.mode, self.rot_mode) {
            (Kind::Translation, TranslationMode::Coordinates, _) => Vec::new(),
            (Kind::Translation, TranslationMode::PointToPoint, _) => {
                vec![Slot::Extra(0), Slot::Extra(1)]
            }
            (Kind::Rotation, _, RotationMode::AxisTwoElements) => {
                vec![Slot::Main, Slot::Extra(0), Slot::Extra(1)]
            }
            (Kind::Rotation, _, RotationMode::ThreePoints) => {
                vec![Slot::Extra(0), Slot::Extra(1), Slot::Extra(2)]
            }
            (Kind::AxisToAxis, _, _) => vec![Slot::Main, Slot::Extra(0)],
            (Kind::Affinity, _, _) => vec![Slot::Main, Slot::Extra(0), Slot::Extra(1)],
            _ => vec![Slot::Main],
        }
    }

    /// The box key of a slot.
    fn key_of(&self, slot: Slot) -> &'static str {
        match (self.kind, slot) {
            (Kind::Translation, Slot::Main) => "f_tr_direction",
            (Kind::Rotation, Slot::Main) => "f_rot_axis",
            (Kind::Symmetry, _) => "f_sym_reference",
            (Kind::Scaling, _) => "f_scale_reference",
            (Kind::AxisToAxis, Slot::Main) => "f_a2a_reference",
            (Kind::AxisToAxis, Slot::Extra(_)) => "f_a2a_target",
            (Kind::Affinity, Slot::Main) => "f_aff_origin",
            (Kind::Affinity, Slot::Extra(0)) => "f_aff_plane",
            (Kind::Affinity, Slot::Extra(_)) => "f_aff_axis",
            (Kind::Translation, Slot::Extra(0)) => "f_tr_start",
            (Kind::Translation, Slot::Extra(_)) => "f_tr_end",
            (Kind::Rotation, Slot::Extra(k)) => match (self.rot_mode, k) {
                (RotationMode::ThreePoints, 0) => "f_rot_point1",
                (RotationMode::ThreePoints, 1) => "f_rot_point2",
                (RotationMode::ThreePoints, _) => "f_rot_point3",
                (_, 0) => "f_rot_first",
                _ => "f_rot_second",
            },
        }
    }

    fn slot_of(&self, key: &str) -> Option<Slot> {
        self.slots().into_iter().find(|s| self.key_of(*s) == key)
    }

    fn get(&self, slot: Slot) -> Option<&Reference> {
        match slot {
            Slot::Main => self.reference.as_ref(),
            Slot::Extra(k) => self.extra[k].as_ref(),
        }
    }

    fn set(&mut self, slot: Slot, r: Option<Reference>) {
        match slot {
            Slot::Main => self.reference = r,
            Slot::Extra(k) => self.extra[k] = r,
        }
    }

    /// What a box takes.
    fn filter_of(&self, slot: Slot) -> SelFilter {
        match (self.kind, slot) {
            (Kind::Translation, Slot::Main) => SelFilter::Direction,
            (Kind::Rotation, Slot::Main) => SelFilter::Axis,
            (Kind::Symmetry, _) => SelFilter::SymmetryElement,
            (Kind::Scaling, _) => SelFilter::ScalingReference,
            (Kind::AxisToAxis, _) => SelFilter::AxisSystem,
            (Kind::Affinity, Slot::Main) => SelFilter::RefPoint,
            (Kind::Affinity, Slot::Extra(0)) => SelFilter::Plane,
            (Kind::Affinity, Slot::Extra(_)) => SelFilter::Axis,
            (Kind::Rotation, Slot::Extra(_)) if self.rot_mode == RotationMode::AxisTwoElements => {
                SelFilter::RotationElement
            }
            (_, Slot::Extra(_)) => SelFilter::RefPoint,
        }
    }

    /// The extra references the definition holds, in order, or the i18n
    /// key of what is missing.
    fn extras(&self, n: usize, missing: &'static str) -> Result<Vec<Reference>, &'static str> {
        self.extra[..n]
            .iter()
            .map(|r| r.clone().ok_or(missing))
            .collect()
    }

    /// The feature data, or the i18n key of what is missing.
    fn feature(&self) -> Result<FeatureKind, &'static str> {
        Ok(match self.kind {
            Kind::Translation => FeatureKind::Translation(Translation {
                mode: self.mode,
                direction: self.reference.clone(),
                distance: self.distance,
                vector: self.vector,
                points: match self.mode {
                    TranslationMode::PointToPoint => self.extras(2, "err_no_tr_points")?,
                    _ => Vec::new(),
                },
            }),
            Kind::Rotation => FeatureKind::Rotation(Rotation {
                mode: self.rot_mode,
                axis: match self.rot_mode {
                    RotationMode::ThreePoints => None,
                    _ => Some(self.reference.clone().ok_or("err_no_rotation_axis")?),
                },
                angle: self.angle,
                elements: match self.rot_mode {
                    RotationMode::AxisAngle => Vec::new(),
                    RotationMode::AxisTwoElements => self.extras(2, "err_no_rot_elements")?,
                    RotationMode::ThreePoints => self.extras(3, "err_no_rot_points")?,
                },
            }),
            Kind::Symmetry => FeatureKind::Symmetry(Symmetry {
                reference: self.reference.clone().ok_or("err_no_symmetry_reference")?,
            }),
            Kind::Scaling => FeatureKind::Scaling(crate::doc::Scaling {
                reference: self.reference.clone().ok_or("err_no_scaling_reference")?,
                ratio: self.ratio,
            }),
            Kind::AxisToAxis => FeatureKind::AxisToAxis(crate::doc::AxisToAxis {
                reference: self.reference.clone().ok_or("err_no_a2a_reference")?,
                target: self.extra[0].clone().ok_or("err_no_a2a_target")?,
            }),
            Kind::Affinity => FeatureKind::Affinity(crate::doc::Affinity {
                origin: self.reference.clone(),
                plane: self.extra[0].clone(),
                axis: self.extra[1].clone(),
                ratios: self.ratios,
            }),
        })
    }

    /// What the dialog's values make now: the body moved, as the feature
    /// would leave it.
    fn moved(&self, cx: &Cx) -> Outcome<Solid> {
        let kind = match self.feature() {
            Ok(kind) => kind,
            Err(missing) => return Outcome::Missing(missing),
        };
        if self.kind != Kind::Affinity
            && self.slots().contains(&Slot::Main)
            && self.reference.is_none()
        {
            return Outcome::Missing("err_no_direction");
        }
        let Some(input) = cx.build.input(&cx.doc, self.editing) else {
            return Outcome::Failed("err_transform_no_body".into());
        };
        if let FeatureKind::Scaling(s) = &kind {
            let scaled =
                transformation::scaling_of(&cx.doc, &cx.build, Some(&input), self.editing, s)
                    .map_err(crate::body::Failure::from)
                    .and_then(|scaling| transformation::scale_body(&cx.doc, &input, &scaling));
            return Outcome::of(scaled.map(|b| b.solid));
        }
        if let FeatureKind::Affinity(a) = &kind {
            let made = transformation::affine_body(&cx.doc, &cx.build, &input, self.editing, a);
            return Outcome::of(made.map(|b| b.solid));
        }
        match transformation::transform_of(&cx.doc, &cx.build, Some(&input), self.editing, &kind) {
            Ok(t) => Outcome::Made(input.solid.transformed(&t)),
            Err(key) => Outcome::Failed(key.into()),
        }
    }

    /// The mode row's choice.
    fn mode_row(&self) -> Option<Field> {
        let choice = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        match self.kind {
            Kind::Translation => Some(choice(
                "f_tr_mode",
                PART_TRANSLATION_MODES,
                TranslationMode::ALL
                    .iter()
                    .position(|m| *m == self.mode)
                    .unwrap_or(0),
            )),
            Kind::Rotation => Some(choice(
                "f_rot_mode",
                ROTATION_MODES,
                RotationMode::ALL
                    .iter()
                    .position(|m| *m == self.rot_mode)
                    .unwrap_or(0),
            )),
            Kind::Symmetry => Some(Field {
                key: "f_sym_type",
                value: FieldValue::Info(self.sym_type),
            }),
            Kind::Scaling | Kind::AxisToAxis | Kind::Affinity => None,
        }
    }

    /// After a change of mode: the first empty box is active.
    fn first_empty(&mut self) {
        let slots = self.slots();
        self.active = slots
            .iter()
            .copied()
            .find(|s| self.get(*s).is_none())
            .or_else(|| slots.first().copied())
            .unwrap_or(Slot::Main);
    }
}

impl Command for BodyTransform {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Translation => "part_translation",
            Kind::Rotation => "part_rotation",
            Kind::Symmetry => "part_symmetry",
            Kind::Scaling => "part_scaling",
            Kind::AxisToAxis => "part_axis_to_axis",
            Kind::Affinity => "part_affinity",
        }
    }

    fn prompt(&self) -> &'static str {
        let empty = self.slots().into_iter().find(|s| self.get(*s).is_none());
        match (self.kind, empty) {
            (_, None) => "prompt_transform_define",
            (Kind::Translation, Some(Slot::Main)) => "prompt_tr_direction",
            (Kind::Translation, Some(Slot::Extra(0))) => "prompt_tr_start",
            (Kind::Translation, Some(_)) => "prompt_tr_end",
            (Kind::Rotation, Some(Slot::Main)) => "prompt_rot_axis",
            (Kind::Rotation, Some(Slot::Extra(_)))
                if self.rot_mode == RotationMode::AxisTwoElements =>
            {
                "prompt_rot_elements"
            }
            (Kind::Rotation, Some(_)) => "prompt_rot_points",
            (Kind::Symmetry, Some(_)) => "prompt_sym_reference",
            (Kind::Scaling, Some(_)) => "prompt_scale_reference",
            (Kind::AxisToAxis, Some(Slot::Main)) => "prompt_a2a_reference",
            (Kind::AxisToAxis, Some(_)) => "prompt_a2a_target",
            (Kind::Affinity, Some(_)) => "prompt_affinity",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        let slots = self.slots();
        Request {
            pick: slots
                .contains(&self.active)
                .then(|| self.filter_of(self.active)),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows: Vec<Field> = self.mode_row().into_iter().collect();
        // The body it moves, read-only (the Element row).
        rows.push(Field {
            key: "f_transform_element",
            value: FieldValue::Text,
        });
        for slot in self.slots() {
            let shown = match slot {
                Slot::Main => self.shown,
                Slot::Extra(k) => self.shown_extra[k],
            };
            rows.push(Field {
                key: self.key_of(slot),
                value: FieldValue::Slot {
                    filled: self.get(slot).and(shown),
                    active: self.active == slot,
                },
            });
        }
        match (self.kind, self.mode, self.rot_mode) {
            (Kind::Translation, TranslationMode::Coordinates, _) => {
                for (key, v) in [
                    ("f_tr_x", self.vector.x),
                    ("f_tr_y", self.vector.y),
                    ("f_tr_z", self.vector.z),
                ] {
                    rows.push(Field {
                        key,
                        value: FieldValue::Length(v),
                    });
                }
            }
            (Kind::Translation, TranslationMode::Direction, _) => rows.push(Field {
                key: "f_tr_distance",
                value: FieldValue::Length(self.distance),
            }),
            (Kind::Rotation, _, RotationMode::AxisAngle) => rows.push(Field {
                key: "f_rot_angle",
                value: FieldValue::Angle(self.angle),
            }),
            (Kind::Scaling, _, _) => {
                rows.push(Field {
                    key: "f_scale_ratio",
                    value: FieldValue::Number(self.ratio),
                });
                rows.extend(self.size.row(self.ratio));
            }
            (Kind::Affinity, _, _) => {
                for (key, v) in AFFINITY_RATIOS.iter().zip(self.ratios) {
                    rows.push(Field {
                        key,
                        value: FieldValue::Number(v),
                    });
                }
            }
            _ => {}
        }
        // Why the inputs cannot make the transformation, in words.
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == "f_transform_element" {
            return self.element.clone();
        }
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.shown = self
            .reference
            .as_ref()
            .map(|r| transformation::pick_of(cx, r));
        self.shown_extra = [0, 1, 2].map(|k| {
            self.extra[k]
                .as_ref()
                .map(|r| transformation::pick_of(cx, r))
        });
        let body = match self.editing {
            Some(id) => cx.doc.body_of(id),
            None => cx.doc.in_work_body(),
        };
        self.element = body
            .and_then(|b| cx.doc.feature(b))
            .map(|f| f.name.clone())
            .unwrap_or_default();
        self.sym_type = "sym_type_none";
        if self.kind == Kind::Symmetry {
            if let Some(r) = &self.reference {
                let input = cx.build.input(&cx.doc, self.editing);
                if let Ok(g) =
                    transformation::resolve(&cx.doc, &cx.build, input.as_deref(), self.editing, r)
                {
                    self.sym_type = g.symmetry().map_or("sym_type_none", |(_, k)| k);
                }
            }
        }
        if self.kind == Kind::Scaling {
            self.size.sync(cx, self.editing, self.reference.as_ref());
        }
        self.result = self.moved(cx).map(|solid| preview_mesh(&solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let Some(slot) = self.slot_of(key) {
            if let FieldValue::Slot { filled, active } = value {
                if filled.is_none() {
                    self.set(slot, None);
                }
                if active {
                    self.active = slot;
                }
            }
            return;
        }
        if let Some(ratio) = self.size.ratio(key, &value) {
            self.ratio = ratio;
            return;
        }
        match (key, value) {
            ("f_tr_mode", FieldValue::Choice { selected, .. }) => {
                self.mode = TranslationMode::ALL
                    .get(selected)
                    .copied()
                    .unwrap_or_default();
                self.first_empty();
            }
            ("f_rot_mode", FieldValue::Choice { selected, .. }) => {
                let mode = RotationMode::ALL.get(selected).copied().unwrap_or_default();
                if mode != self.rot_mode {
                    // Points and elements are different boxes.
                    self.extra = [None, None, None];
                    self.rot_mode = mode;
                }
                self.first_empty();
            }
            ("f_tr_distance", FieldValue::Length(v)) => self.distance = v,
            ("f_tr_x", FieldValue::Length(v)) => self.vector.x = v,
            ("f_tr_y", FieldValue::Length(v)) => self.vector.y = v,
            ("f_tr_z", FieldValue::Length(v)) => self.vector.z = v,
            ("f_rot_angle", FieldValue::Angle(v)) => self.angle = v,
            ("f_scale_ratio", FieldValue::Number(v)) => self.ratio = v,
            (key, FieldValue::Number(v)) if AFFINITY_RATIOS.contains(&key) => {
                if let Some(i) = AFFINITY_RATIOS.iter().position(|k| *k == key) {
                    self.ratios[i] = v;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let slots = self.slots();
        if !slots.contains(&self.active) {
            return Flow::Continue;
        }
        let filter = self.filter_of(self.active);
        let suits = match filter {
            SelFilter::RefPoint => transformation::item_geometry(cx, item)
                .is_some_and(|g: Geometry| g.point().is_some()),
            SelFilter::AxisSystem => cx.accepts(filter, item),
            SelFilter::Plane => transformation::item_geometry(cx, item)
                .is_some_and(|g| matches!(g, Geometry::Plane(_))),
            _ => transformation::item_geometry(cx, item).is_some_and(|g| g.suits(filter)),
        };
        if suits {
            self.set(self.active, transformation::reference_of(item));
            // The next empty box of the definition.
            let at = slots.iter().position(|s| *s == self.active).unwrap_or(0);
            if let Some(next) = slots[at + 1..]
                .iter()
                .chain(&slots[..at])
                .copied()
                .find(|s| self.get(*s).is_none())
            {
                self.active = next;
            }
        }
        Flow::Continue
    }

    fn reframes_preview(&self) -> bool {
        true
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    /// The preview is the whole body moved: it is drawn instead of the body
    /// (features.md §11), not over it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        super::dress_up_command::body(cx, self.editing)
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The references must give a transform and there must be a body to
        // move now; the dialog's note says why not (features.md §11).
        self.moved(cx).ready()?;
        let kind = self.feature()?;
        let base = match self.kind {
            Kind::Translation => "Translate",
            Kind::Rotation => "Rotate",
            Kind::Symmetry => "Symmetry",
            Kind::Scaling => "Scaling",
            Kind::AxisToAxis => "Axis To Axis",
            Kind::Affinity => "Affinity",
        };
        feature::commit(cx, self.editing, base, kind);
        Ok(Flow::Finish)
    }
}
