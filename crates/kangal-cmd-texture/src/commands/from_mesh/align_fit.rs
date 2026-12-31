// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of Align Mesh that lays a mesh on the body it is a scan of
//! (docs/design/mesh-fit.md, *Best fit*): without picks, from where it lies, or
//! from pairs of places.

use super::deviation::body_at;
use super::{mesh_at, row, slot};
use crate::command::{number_text, Cx, Field, FieldValue, Overlay, Pick, SelItem, Unit};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::mesh_tools::best_fit::{self, Fitted, Options, Start};
use crate::mesh_tools::deviation::Reference;
use crate::mesh_tools::MeshInput;
use crate::naming::{SubName, SubRef};
use glam::DVec3;
use kangal_kernel::transform::Transform;

const BODY: &str = "f_align_body";
const START: &str = "f_align_start";
const PAIRS: &str = "f_align_pairs";
const CLEAR: &str = "f_align_clear";
const FACES: &str = "f_align_faces";
const CHOOSE: &str = "f_align_choose";
const MOST: &str = "f_align_most";
/// The button that computes it.
const FIND: &str = "f_align_find";
const NEXT: &str = "f_align_next";
const WAYS: &str = "f_align_ways";
const RMS: &str = "f_align_rms";
const LARGEST: &str = "f_align_largest";
const KEPT: &str = "f_align_kept";
const FREE: &str = "f_align_free";

const STARTS: &[&str] = &["opt_align_any", "opt_align_lies", "opt_align_pairs"];
const BY_PAIRS: usize = 2;

/// The box the next click fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Body,
    Faces,
    /// A place of the mesh, then where it belongs.
    Pairs,
}

pub(super) struct OnBody {
    body: Option<FeatureId>,
    start: usize,
    pairs: Vec<[DVec3; 2]>,
    /// A place of the mesh that waits for its partner.
    half: Option<DVec3>,
    /// Named with the feature they belong to.
    faces: Vec<(FeatureId, SubName)>,
    choose: bool,
    most: f64,
    active: Active,
    /// The motions found, and the one shown.
    found: Vec<Fitted>,
    shown: usize,
    /// The mesh and the body in this state they were found for.
    of: Option<(MeshInput, crate::build::Shape)>,
}

impl Default for OnBody {
    fn default() -> OnBody {
        OnBody {
            body: None,
            start: 0,
            pairs: Vec::new(),
            half: None,
            faces: Vec::new(),
            choose: true,
            most: 0.0,
            active: Active::Body,
            found: Vec::new(),
            shown: 0,
            of: None,
        }
    }
}

impl OnBody {
    fn forget(&mut self) {
        self.found.clear();
        self.shown = 0;
        self.of = None;
    }

    fn mesh_of(cx: &Cx, mesh: Option<FeatureId>) -> Option<MeshInput> {
        Some(mesh_at(cx, &SelItem::Feature(mesh?))?.1)
    }

    /// Drops what the model no longer has, and a motion found for another
    /// state of it.
    pub(super) fn sync(&mut self, cx: &Cx, mesh: Option<FeatureId>) {
        self.body = self.body.filter(|b| cx.build.shape(*b).is_some());
        let shape = self.body.and_then(|b| cx.build.shape(b));
        self.faces
            .retain(|(_, f)| shape.is_some_and(|s| s.resolve(f).is_ok()));
        let now = Self::mesh_of(cx, mesh);
        let is_same = match (&self.of, &now, shape) {
            (Some((m, s)), Some(mesh), Some(shape)) => {
                m.same(mesh) && crate::build::Shape::ptr_eq(s, shape)
            }
            _ => false,
        };
        if !is_same {
            self.forget();
        }
    }

    pub(super) fn motion(&self) -> Result<Transform, &'static str> {
        if self.body.is_none() {
            return Err("err_dev_no_body");
        }
        let one = self.found.get(self.shown).ok_or("err_align_not_found")?;
        best_fit::motion(one).ok_or("err_align_no_fit")
    }

    fn find(&mut self, cx: &Cx, mesh: Option<FeatureId>) -> Result<(), &'static str> {
        self.forget();
        let id = mesh.ok_or("err_align_no_mesh")?;
        let own = Self::mesh_of(cx, mesh).ok_or("err_align_no_mesh")?;
        let shape = self.body.and_then(|b| cx.build.shape(b));
        let shape = shape.ok_or("err_dev_no_body")?;
        if shape.feature == id {
            return Err("err_dev_itself");
        }
        let target = match MeshInput::of(&cx.doc, &cx.build, shape.feature) {
            Some(mesh) => Reference::mesh(&mesh),
            None => Reference::body(shape).ok_or("err_dev_no_body")?,
        };
        let only = self
            .faces
            .iter()
            .filter_map(|(_, f)| match shape.resolve(f) {
                Ok(SubRef::Face(k)) => Some(k),
                _ => None,
            });
        let start = match self.start {
            0 => Start::Any,
            1 => Start::AsItLies,
            _ if self.pairs.len() < 3 => return Err("err_align_pairs"),
            _ => Start::Pairs(self.pairs.clone()),
        };
        let options = Options {
            most: self.most,
            choose: self.choose,
        };
        let only: Vec<usize> = only.collect();
        self.found = best_fit::fit(&own, &target, &only, &start, &options)?;
        self.of = Some((own, shape.clone()));
        Ok(())
    }

    pub(super) fn prompt(&self) -> &'static str {
        match (self.active, self.half.is_some()) {
            (Active::Body, _) => "prompt_gt_mesh_deviation_body",
            (Active::Faces, _) => "prompt_gt_mesh_align_faces",
            (Active::Pairs, false) => "prompt_gt_mesh_align_from",
            (Active::Pairs, true) => "prompt_gt_mesh_align_to",
        }
    }

    pub(super) fn push_fields(&self, is_active: bool, out: &mut Vec<Field>) {
        let on = |a: Active| is_active && self.active == a;
        out.push(slot(BODY, self.body.map(Pick::Feature), on(Active::Body)));
        let (options, selected) = (STARTS, self.start);
        out.push(row(START, FieldValue::Choice { options, selected }));
        if self.start == BY_PAIRS {
            out.push(row(PAIRS, FieldValue::Count(self.pairs.len())));
        }
        let faces = self.body.filter(|_| !self.faces.is_empty());
        out.push(slot(FACES, faces.map(Pick::Feature), on(Active::Faces)));
        let enabled = !(self.pairs.is_empty() && self.faces.is_empty() && self.half.is_none());
        out.push(row(CLEAR, FieldValue::Button { enabled }));
        out.push(row(CHOOSE, FieldValue::Bool(self.choose)));
        out.push(row(MOST, FieldValue::Length(self.most)));
        let enabled = self.body.is_some();
        out.push(row(FIND, FieldValue::Button { enabled }));
        let Some(f) = self.found.get(self.shown) else {
            return;
        };
        if self.found.len() > 1 {
            out.push(row(WAYS, FieldValue::Text));
            out.push(row(NEXT, FieldValue::Button { enabled: true }));
        }
        for (key, value) in [(RMS, f.rms), (LARGEST, f.largest)] {
            let (unit, approx) = (Unit::Length, true);
            let reading = FieldValue::Reading {
                value,
                unit,
                approx,
            };
            out.push(row(key, reading));
        }
        out.push(row(KEPT, FieldValue::Text));
        if !f.free.is_empty() {
            out.push(row(FREE, FieldValue::Text));
        }
    }

    pub(super) fn text(&self, key: &str, lang: Lang) -> String {
        let Some(f) = self.found.get(self.shown) else {
            return String::new();
        };
        match key {
            KEPT => format!("{} %", number_text(100.0 * f.share, 1)),
            WAYS => {
                let text = tr(lang, "align_ways");
                let text = text.replacen("{}", &(self.shown + 1).to_string(), 1);
                text.replacen("{}", &self.found.len().to_string(), 1)
            }
            FREE => {
                let turns = f.free.iter().filter(|m| m.is_turn).count();
                let key = match (turns, f.free.len() - turns) {
                    (0, _) => "align_free_slide",
                    (_, 0) => "align_free_turn",
                    _ => "align_free_both",
                };
                tr(lang, key).to_owned()
            }
            _ => String::new(),
        }
    }

    /// Takes a row of its own; true when a box of its own became active.
    pub(super) fn set_field(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            (BODY, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.body = None;
                    self.faces.clear();
                    self.forget();
                }
                if active {
                    self.active = Active::Body;
                }
                return active;
            }
            (FACES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() && !self.faces.is_empty() {
                    self.faces.clear();
                    self.forget();
                }
                if active {
                    self.active = Active::Faces;
                }
                return active;
            }
            (START, FieldValue::Choice { selected, .. }) => {
                self.start = selected.min(STARTS.len() - 1);
                self.forget();
                if self.start == BY_PAIRS && self.body.is_some() {
                    self.active = Active::Pairs;
                    return true;
                }
                if self.active == Active::Pairs {
                    self.active = Active::Body;
                }
            }
            (CHOOSE, FieldValue::Bool(b)) => {
                self.choose = b;
                self.forget();
            }
            (MOST, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => {
                self.most = v;
                self.forget();
            }
            _ => {}
        }
        false
    }

    pub(super) fn press(
        &mut self,
        cx: &Cx,
        mesh: Option<FeatureId>,
        key: &str,
    ) -> Result<(), &'static str> {
        match key {
            FIND => return self.find(cx, mesh),
            NEXT if !self.found.is_empty() => self.shown = (self.shown + 1) % self.found.len(),
            CLEAR => {
                self.pairs.clear();
                self.faces.clear();
                self.half = None;
                self.forget();
            }
            _ => {}
        }
        Ok(())
    }

    /// A click for the active box; the refusal if it does not fit.
    pub(super) fn pick(
        &mut self,
        cx: &Cx,
        mesh: Option<FeatureId>,
        item: &SelItem,
    ) -> Result<(), &'static str> {
        if self.active == Active::Pairs && self.half.is_none() {
            let id = mesh_at(cx, item).map(|m| m.0);
            if id.is_none() || id != mesh {
                return Err("err_align_pair_mesh");
            }
            self.half = Some(cx.pick_at.ok_or("err_align_pair_view")?);
            return Ok(());
        }
        let body = body_at(cx, item).filter(|b| Some(*b) != mesh);
        let body = body.ok_or("err_dev_no_body")?;
        match self.active {
            Active::Body => {
                if self.body != Some(body) {
                    self.faces.clear();
                    self.forget();
                }
                self.body = Some(body);
                if self.start == BY_PAIRS {
                    self.active = Active::Pairs;
                }
            }
            Active::Faces => {
                let SelItem::Sub { feature, name } = item else {
                    return Err("err_align_face");
                };
                if self.body != Some(body) || !matches!(name, SubName::Face(_)) {
                    return Err("err_align_face");
                }
                match self.faces.iter().position(|f| f.1 == *name) {
                    Some(k) => {
                        self.faces.remove(k);
                    }
                    None => self.faces.push((*feature, name.clone())),
                }
                self.forget();
            }
            Active::Pairs => {
                if self.body != Some(body) {
                    return Err("err_align_pair_body");
                }
                let to = cx.pick_at.ok_or("err_align_pair_view")?;
                if let Some(from) = self.half.take() {
                    self.pairs.push([from, to]);
                }
                self.forget();
            }
        }
        Ok(())
    }

    pub(super) fn held(&self) -> Vec<SelItem> {
        let item = |(feature, name): &(FeatureId, SubName)| SelItem::Sub {
            feature: *feature,
            name: name.clone(),
        };
        self.faces.iter().map(item).collect()
    }

    /// The pairs of places, joined by lines.
    pub(super) fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        if self.start == BY_PAIRS {
            out.lines.extend(self.pairs.iter().copied());
            out.points.extend(self.half);
        }
        out
    }
}
