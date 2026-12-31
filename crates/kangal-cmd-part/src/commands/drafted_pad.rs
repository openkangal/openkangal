// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drafted Filleted Pad and Drafted Filleted Pocket
//! (docs/design/drafted-filleted-pad.md): one dialog that makes, in one undo
//! step, the features that stand in the tree for it: a Pad (or Pocket), a
//! Draft of its side faces, and up to three Edge Fillets (the lateral edges,
//! the edges at the first limit, the edges at the second limit).
//!
//! On a face or a curve in place of a sketch the draft is the extrusion's
//! own, about the plane of the profile.
//!
//! Nothing new is stored: each made feature is an ordinary one, redefined
//! with its own dialog afterwards. The second limit is a plane or planar
//! face the extrusion runs back to (Up to plane); empty, the extrusion
//! starts at the sketch plane. The draft's neutral element is the second
//! limit (its plane, or the sketch plane) or the first limit (the end face
//! the extrusion makes); the pulling direction is the sketch normal (turned
//! over by Reverse Direction), as a mould opens. A radius of 0 makes no fillet there.
//!
//! The dialog checks the whole chain on OK: when the draft or a fillet
//! fails, nothing is added and the note says which step failed and why.

use super::feature::{self, Outcome};
use super::pad::{press_analyse, state_rows};
use super::profile_box::ProfileBox;
use crate::body::Failure;
use crate::build::extrusion_tool;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem};
use crate::doc::{ChamferObject, DraftAngle, EdgeFillet, Extrusion, FeatureId, FeatureKind};
use crate::doc::{Limit, LimitType, Reference};
use crate::extrude::Kind;
use crate::i18n::Lang;
use crate::naming::{FaceName, Meet, Role, SubName};
use crate::sketch::Support;
use crate::sketch_analysis::{analyse, Analysis};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const NOTE: &str = "f_dfp_state";

/// The options of the Neutral element row.
pub const NEUTRAL: &[&str] = &["dfp_neutral_first", "dfp_neutral_second"];

/// The box that takes the next pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Profile,
    Second,
}

/// The Drafted Filleted Pad / Pocket Definition dialog.
pub struct DraftedPadCommand {
    kind: Kind,
    profile: ProfileBox,
    length: f64,
    /// The second limit: a plane or planar face (Up to plane); `None`: the
    /// sketch plane.
    second: Option<Support>,
    reversed: bool,
    /// Radians; 0 makes no draft.
    angle: f64,
    /// The neutral element is the first limit (else the second).
    neutral_first: bool,
    lateral: f64,
    first_radius: f64,
    second_radius: f64,
    active: Slot,
    analysis: Option<Analysis>,
    tool: Outcome<Mesh>,
    /// Why the last OK made nothing (a step of the chain failed).
    failed: Option<Failure>,
    /// A pick the Second limit box cannot take.
    limit_error: Option<&'static str>,
}

impl DraftedPadCommand {
    pub fn new(kind: Kind) -> Self {
        DraftedPadCommand {
            kind,
            profile: ProfileBox::default(),
            length: match kind {
                Kind::Pad => 20.0,
                Kind::Pocket => 10.0,
            },
            second: None,
            reversed: false,
            angle: 5f64.to_radians(),
            neutral_first: false,
            lateral: 1.0,
            first_radius: 1.0,
            second_radius: 1.0,
            active: Slot::Profile,
            analysis: None,
            tool: Outcome::Missing("err_no_profile"),
            failed: None,
            limit_error: None,
        }
    }

    pub fn pocket() -> Self {
        Self::new(Kind::Pocket)
    }

    fn extrusion(&self) -> Option<Extrusion> {
        let mut ext = Extrusion::new(self.profile.owner()?, self.length);
        ext.profile = self.profile.source();
        ext.draft = self.drafts_itself().then_some(self.angle);
        ext.reversed = self.reversed;
        if let Some(target) = self.second {
            ext.second = Limit {
                kind: LimitType::UpToPlane,
                target: Some(target),
                ..Limit::dimension(0.0)
            };
        }
        Some(ext)
    }

    fn base(&self) -> &'static str {
        match self.kind {
            Kind::Pad => "Pad",
            Kind::Pocket => "Pocket",
        }
    }

    fn values_ok(&self) -> Result<(), &'static str> {
        let finite = [
            self.length,
            self.angle,
            self.lateral,
            self.first_radius,
            self.second_radius,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite {
            return Err("err_bad_value");
        }
        if self.angle.abs() >= 90f64.to_radians() {
            return Err("err_dfp_angle");
        }
        if self.drafts_itself() && (self.neutral_first || self.second.is_some()) {
            return Err("err_dfp_face_neutral");
        }
        if [self.lateral, self.first_radius, self.second_radius]
            .iter()
            .any(|r| *r < 0.0)
        {
            return Err("err_dfp_radius");
        }
        Ok(())
    }

    /// The extrusion's tool, as the body before it takes it.
    fn tool(&self, cx: &Cx) -> Outcome<crate::body::Body> {
        let Some(ext) = self.extrusion() else {
            return Outcome::Missing("err_no_profile");
        };
        if let Err(key) = self.values_ok() {
            return Outcome::Failed(key.into());
        }
        let adds = self.kind == Kind::Pad;
        let empty = if adds { "" } else { "err_pocket_empty" };
        Outcome::noted(
            extrusion_tool(&cx.doc, &cx.build, &ext, self.kind, None).and_then(|tool| {
                feature::body_takes(cx, None, self.base(), adds, empty, &tool)
                    .map(|note| (tool, note))
            }),
        )
    }

    /// Are the walls drafted by the extrusion itself? A face or a curve is
    /// covered whole by what stands on it, and walls flush with those below
    /// are one face with them: a Draft after it would find neither.
    fn drafts_itself(&self) -> bool {
        self.angle != 0.0 && self.profile.owner().is_some() && self.profile.sketch().is_none()
    }

    /// Adds the extrusion, the draft and the fillets to the document; the
    /// extrusion's id, or the failure of the first step that did not
    /// update (the caller then puts the document back).
    fn add_chain(&self, cx: &mut Cx) -> Result<FeatureId, Failure> {
        let ext = self.extrusion().ok_or("err_no_profile")?;
        let sketch = self.profile.sketch().and_then(|id| cx.doc.sketch(id));
        let support = sketch.map(|s| s.support.clone());
        let kind = match self.kind {
            Kind::Pad => FeatureKind::Pad(ext),
            Kind::Pocket => FeatureKind::Pocket(ext),
        };
        let made = cx.doc.add(self.base(), kind);
        self.profile.hide(cx);
        let built = crate::build::build(&cx.doc);
        step_ok(&built, made)?;
        let own = body_after(cx, &built, made)
            .map(|b| b.faces.clone())
            .unwrap_or_default();
        let sides: Vec<FaceName> = own
            .iter()
            .filter(|f| f.feature == made && f.role == Role::Side)
            .copied()
            .collect();
        let support = support.filter(|_| self.angle != 0.0 && !sides.is_empty());
        if let Some(support) = support {
            let neutral = if self.neutral_first {
                let end = own
                    .iter()
                    .find(|f| f.feature == made && f.role == Role::EndCap)
                    .copied()
                    .ok_or("err_dfp_no_end_face")?;
                Reference::Sub(SubName::Face(end))
            } else {
                reference_of(self.second.as_ref().unwrap_or(&support))
            };
            // The pulling direction is the mould's: out of the material,
            // the sketch normal for a pad (the way it grows) and for a
            // pocket (the way its core comes out), so a pad's walls narrow
            // toward its end and a pocket's toward its floor. Reverse
            // Direction turns it over.
            let against = self.reversed;
            let draft = DraftAngle {
                angle: self.angle,
                faces: sides.clone(),
                neutral: Some(neutral),
                pulling: Some(reference_of(&support)),
                reverse: against,
                ..DraftAngle::new()
            };
            let id = cx.doc.add("Draft", FeatureKind::DraftAngle(draft));
            step_ok(&crate::build::build(&cx.doc), id)?;
        }
        // The edges of the extrusion's faces, as the draft left them.
        let built = crate::build::build(&cx.doc);
        let groups = body_after(cx, &built, made)
            .map(|b| edge_groups(&b, made))
            .unwrap_or_default();
        // Groups of one radius are rounded by one fillet: its corners are
        // blended where the edges meet (fillet.md), which two fillets one
        // after the other cannot always do.
        let mut by_radius: Vec<(f64, Vec<Meet>)> = Vec::new();
        for (edges, radius) in
            groups
                .into_iter()
                .zip([self.lateral, self.first_radius, self.second_radius])
        {
            if radius <= 0.0 || edges.is_empty() {
                continue;
            }
            match by_radius.iter_mut().find(|(r, _)| *r == radius) {
                Some((_, all)) => all.extend(edges),
                None => by_radius.push((radius, edges)),
            }
        }
        let mut fillets = Vec::new();
        for (radius, edges) in by_radius {
            let fillet = EdgeFillet {
                radius,
                ..EdgeFillet::new(edges.into_iter().map(ChamferObject::Edge).collect())
            };
            fillets.push(cx.doc.add("EdgeFillet", FeatureKind::EdgeFillet(fillet)));
        }
        if !fillets.is_empty() {
            let built = crate::build::build(&cx.doc);
            for id in fillets {
                step_ok(&built, id)?;
            }
        }
        Ok(made)
    }
}

/// The body holding `feature` as the update left it.
fn body_after(
    cx: &Cx,
    built: &crate::build::Build,
    feature: FeatureId,
) -> Option<std::sync::Arc<crate::body::Body>> {
    built.body(cx.doc.body_of(feature)?)
}

/// The failure of feature `id` in `built`, named as its step, if it failed.
fn step_ok(built: &crate::build::Build, id: FeatureId) -> Result<(), Failure> {
    match built.error(id) {
        Some(key) if built.failed(id) => Err(Failure::from(key)),
        _ => Ok(()),
    }
}

/// A sketch support as a reference (a plane, a face, an axis system's plane).
fn reference_of(support: &Support) -> Reference {
    match support {
        Support::Plane(id) => Reference::Plane(*id),
        Support::Face(face) | Support::TangentAt { face, .. } => {
            Reference::Sub(SubName::Face(*face))
        }
        Support::Frame { system, part } => Reference::Frame(crate::reference::FrameRef {
            system: Some(*system),
            part: *part,
        }),
    }
}

/// The sharp edges of the faces `feature` made, in three groups: between
/// two of its side faces (lateral), between a side and its end face (the
/// first limit), between a side and any other face (the second limit:
/// its start face, or the body's face it stands on or cuts into).
fn edge_groups(shape: &crate::body::Body, feature: FeatureId) -> [Vec<Meet>; 3] {
    let mut out: [Vec<Meet>; 3] = Default::default();
    let solid = &shape.solid;
    let name = |f: usize| shape.faces.get(f).copied();
    for (e, edge) in solid.edges.iter().enumerate() {
        if edge.seam {
            continue;
        }
        let faces = solid.edge_faces(e);
        let [a, b] = faces.as_slice() else {
            continue;
        };
        let (Some(na), Some(nb)) = (name(*a), name(*b)) else {
            continue;
        };
        let side = |n: &FaceName| n.feature == feature && n.role == Role::Side;
        let end = |n: &FaceName| n.feature == feature && n.role == Role::EndCap;
        let group = match (side(&na), side(&nb)) {
            (true, true) => 0,
            (true, false) if end(&nb) => 1,
            (false, true) if end(&na) => 1,
            (true, false) | (false, true) => 2,
            (false, false) => continue,
        };
        // A smooth junction (a line into a tangent arc) is no edge to round.
        let mid = edge.eval(0.5 * (edge.t0 + edge.t1));
        let normal = |f: usize| {
            let face = &solid.faces[f];
            face.normal(face.surface.project(mid))
        };
        if normal(*a).dot(normal(*b)) > 1.0 - 1e-6 {
            continue;
        }
        if let SubName::Edge(meet) = shape.edge_name(e) {
            out[group].push(meet);
        }
    }
    out
}

impl Command for DraftedPadCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.tool.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Pad => "pad_drafted_filleted",
            Kind::Pocket => "pocket_drafted_filleted",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.active, self.profile.owner()) {
            (Slot::Second, _) => "prompt_dfp_second",
            (_, None) if self.kind == Kind::Pad => "prompt_pad_profile",
            (_, None) => "prompt_pocket_profile",
            _ => "prompt_dfp_define",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Slot::Profile => SelFilter::Profile,
                Slot::Second => SelFilter::Plane,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: "f_length",
                value: FieldValue::Length(self.length),
            },
            Field {
                key: "f_profile",
                value: FieldValue::Slot {
                    filled: self.profile.filled(),
                    active: self.active == Slot::Profile,
                },
            },
            Field {
                key: "f_reversed",
                value: FieldValue::Bool(self.reversed),
            },
            Field {
                key: "f_dfp_second",
                value: FieldValue::Slot {
                    filled: self.second.map(Support::pick),
                    active: self.active == Slot::Second,
                },
            },
            Field {
                key: "f_dfp_angle",
                value: FieldValue::Angle(self.angle),
            },
            Field {
                key: "f_dfp_neutral",
                value: FieldValue::Choice {
                    options: NEUTRAL,
                    selected: usize::from(!self.neutral_first),
                },
            },
            Field {
                key: "f_dfp_lateral",
                value: FieldValue::Length(self.lateral),
            },
            Field {
                key: "f_dfp_first_radius",
                value: FieldValue::Length(self.first_radius),
            },
            Field {
                key: "f_dfp_second_radius",
                value: FieldValue::Length(self.second_radius),
            },
        ];
        let failure = self.failed.as_ref().or(self.tool.failure());
        rows.extend(state_rows(self.analysis.as_ref(), NOTE, failure));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let failure = self.failed.as_ref().or(self.tool.failure());
        feature::note_text(key, NOTE, failure, lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.profile.sync(cx);
        self.analysis = self.profile.used(&cx.doc).as_deref().map(analyse);
        self.tool = match self.limit_error {
            Some(key) => Outcome::Failed(key.into()),
            None => self.tool(cx).map(|t| preview_mesh(&t.solid)),
        };
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        press_analyse(cx, self.profile.sketch(), key)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.failed = None;
        self.limit_error = None;
        match (key, value) {
            ("f_length", FieldValue::Length(v)) => self.length = v,
            ("f_reversed", FieldValue::Bool(v)) => self.reversed = v,
            ("f_dfp_angle", FieldValue::Angle(v)) => self.angle = v,
            ("f_dfp_neutral", FieldValue::Choice { selected, .. }) => {
                self.neutral_first = selected == 0
            }
            ("f_dfp_lateral", FieldValue::Length(v)) => self.lateral = v,
            ("f_dfp_first_radius", FieldValue::Length(v)) => self.first_radius = v,
            ("f_dfp_second_radius", FieldValue::Length(v)) => self.second_radius = v,
            ("f_profile", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.profile.clear();
                }
                if active {
                    self.active = Slot::Profile;
                }
            }
            ("f_dfp_second", FieldValue::Slot { filled, active }) => {
                self.second = filled.and_then(Support::from_pick);
                if active {
                    self.active = Slot::Second;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.failed = None;
        self.limit_error = None;
        match self.active {
            Slot::Profile => {
                if self.profile.take(&cx.doc, item) {
                    self.active = Slot::Second;
                }
            }
            Slot::Second => {
                match Support::of_item(item).filter(|_| cx.accepts(SelFilter::Plane, item)) {
                    Some(support) => {
                        self.second = Some(support);
                        self.active = Slot::Profile;
                    }
                    None => self.limit_error = Some("err_limit_plane_kind"),
                }
            }
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.tool.made().cloned()
    }

    fn needs_body(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(key) = self.limit_error {
            return Err(key);
        }
        self.tool(cx).ready()?;
        let before = cx.doc.state.clone();
        match self.add_chain(cx) {
            Ok(made) => {
                cx.doc.checkpoint_from(before);
                cx.select_only(made);
                cx.committed = Some(made);
                Ok(Flow::Finish)
            }
            Err(failure) => {
                cx.doc.state = before;
                let key = failure.key;
                self.failed = Some(failure);
                Err(key)
            }
        }
    }
}
