// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pull to Mesh (docs/design/mesh-fit.md, *Pull*): a surface of the part that
//! nearly lies on a mesh is bent until it does.

use super::{mesh_at, mesh_to_begin, reading, row, slot};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::commands::feature;
use crate::doc::{FeatureId, FeatureKind};
use crate::freeform::{face_surface, polynomial_surface};
use crate::mesh_tools::free::{self, BsplineSurface, PullOptions, Pulled};
use crate::mesh_tools::MeshInput;
use crate::naming::{SubName, SubRef};
use kangal_kernel::geom::Mesh;

const MESH: &str = "f_pull_mesh";
const FACE: &str = "f_pull_face";
const SPANS: &str = "f_pull_spans";
const HELD: &str = "f_pull_held";
const MOST: &str = "f_pull_most";
const SMOOTH: &str = "f_pull_smooth";
/// The button that computes it.
const PULL: &str = "f_pull_pull";
const BEFORE: &str = "f_pull_before";
const AFTER: &str = "f_pull_after";
const LARGEST: &str = "f_pull_largest";
const MOVED: &str = "f_pull_moved";

/// So many rows of control points stay.
const HOLDS: &[&str] = &[
    "opt_pull_free",
    "opt_pull_place",
    "opt_pull_tangent",
    "opt_pull_curvature",
];
const SMOOTHER: &[&str] = &["opt_patch_near", "opt_patch_usual", "opt_patch_smooth"];
const WEIGHTS: [f64; 3] = [1e-5, 1e-4, 1e-2];
const MOST_SPANS: i64 = 30;

pub struct PullToMesh {
    mesh: Option<(FeatureId, MeshInput)>,
    face: Option<(FeatureId, SubName)>,
    active: usize,
    spans: i64,
    held: usize,
    most: f64,
    smooth: usize,
    /// The result, and the surface, mesh and options it was made for.
    made: Option<(Pulled, Mesh)>,
    of: Option<(BsplineSurface, MeshInput, PullOptions)>,
    refused: Option<&'static str>,
}

impl Default for PullToMesh {
    fn default() -> PullToMesh {
        PullToMesh {
            mesh: None,
            face: None,
            active: 0,
            spans: 8,
            held: 0,
            most: 5.0,
            smooth: 1,
            made: None,
            of: None,
            refused: None,
        }
    }
}

impl PullToMesh {
    fn options(&self) -> PullOptions {
        PullOptions {
            spans: self.spans as usize,
            held: [self.held; 4],
            most: self.most,
            smooth: WEIGHTS[self.smooth],
        }
    }

    fn surface(&self, cx: &Cx) -> Result<BsplineSurface, &'static str> {
        let (feature, name) = self.face.as_ref().ok_or("err_pull_no_face")?;
        let shape = cx.build.shape(*feature).ok_or("err_pull_no_face")?;
        let Ok(SubRef::Face(f)) = shape.resolve(name) else {
            return Err("err_pull_no_face");
        };
        let own = face_surface(&shape.solid, f).and_then(|s| polynomial_surface(&s));
        own.map_err(|e| e.key)
    }

    fn pull(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let mesh = &self.mesh.as_ref().ok_or("err_fit_no_mesh")?.1;
        let surface = self.surface(cx)?;
        let options = self.options();
        if self.made.is_some() && self.is_of(&surface) {
            return Ok(());
        }
        let (found, _) = free::pull(&surface, mesh, &options)?;
        let shown = free::sheet_mesh(&found.surface)?;
        self.of = Some((surface, mesh.clone(), options));
        self.made = Some((found, shown));
        Ok(())
    }

    /// Is the result that of `surface` and what is set now?
    fn is_of(&self, surface: &BsplineSurface) -> bool {
        let (Some((s, m, o)), Some((_, mesh))) = (&self.of, &self.mesh) else {
            return false;
        };
        s.digest() == surface.digest() && m.same(mesh) && *o == self.options()
    }
}

impl Command for PullToMesh {
    fn id(&self) -> &'static str {
        "gt_mesh_pull"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            0 => "prompt_gt_mesh_pull",
            _ => "prompt_gt_mesh_pull_face",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.mesh = mesh_to_begin(cx);
        self.active = usize::from(self.mesh.is_some());
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(id) = self.mesh.as_ref().map(|m| m.0) {
            self.mesh = mesh_at(cx, &SelItem::Feature(id));
        }
        if self.made.is_some() && !self.surface(cx).is_ok_and(|s| self.is_of(&s)) {
            self.made = None;
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mesh = self.mesh.as_ref().map(|m| Pick::Feature(m.0));
        let face = self.face.as_ref().map(|f| Pick::Feature(f.0));
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let spans = FieldValue::Integer {
            value: self.spans,
            min: 1,
            max: MOST_SPANS,
        };
        let enabled = self.mesh.is_some() && self.face.is_some();
        let mut out = vec![
            slot(MESH, mesh, self.active == 0),
            slot(FACE, face, self.active == 1),
            row(SPANS, spans),
            row(HELD, choice(HOLDS, self.held)),
            row(MOST, FieldValue::Length(self.most)),
            row(SMOOTH, choice(SMOOTHER, self.smooth)),
            row(PULL, FieldValue::Button { enabled }),
        ];
        if let Some((p, _)) = &self.made {
            out.push(row(BEFORE, reading(p.before[0], Unit::Length)));
            out.push(row(AFTER, reading(p.after[0], Unit::Length)));
            out.push(row(LARGEST, reading(p.after[1], Unit::Length)));
            out.push(row(MOVED, reading(p.moved, Unit::Length)));
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (MESH | FACE, FieldValue::Slot { filled, active }) => {
                let k = usize::from(key == FACE);
                if filled.is_none() {
                    match k {
                        0 => self.mesh = None,
                        _ => self.face = None,
                    }
                }
                if active {
                    self.active = k;
                }
            }
            (SPANS, FieldValue::Integer { value, .. }) => self.spans = value.clamp(1, MOST_SPANS),
            (HELD, FieldValue::Choice { selected, .. }) => {
                self.held = selected.min(HOLDS.len() - 1)
            }
            (SMOOTH, FieldValue::Choice { selected, .. }) => {
                self.smooth = selected.min(SMOOTHER.len() - 1)
            }
            (MOST, FieldValue::Length(d)) if d.is_finite() && d >= 0.0 => self.most = d,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == PULL {
            self.pull(cx)?;
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.active == 0 {
            match mesh_at(cx, item) {
                Some(mesh) => (self.mesh, self.active) = (Some(mesh), 1),
                None => self.refused = Some("err_fit_no_mesh"),
            }
            return Flow::Continue;
        }
        let face = match item {
            SelItem::Sub { feature, name } if matches!(name, SubName::Face(_)) => {
                Some((*feature, name.clone()))
            }
            // A surface of one face, taken in the tree.
            SelItem::Feature(id) => (cx.build.shape(*id))
                .filter(|s| s.solid.faces.len() == 1 && s.faces.len() == 1)
                .map(|s| (*id, SubName::Face(s.faces[0]))),
            _ => None,
        };
        match face {
            Some(face) => self.face = Some(face),
            None => self.refused = Some("err_pull_no_face"),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |(feature, name): &(FeatureId, SubName)| SelItem::Sub {
            feature: *feature,
            name: name.clone(),
        };
        self.face.iter().map(item).collect()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.made.as_ref().map(|m| m.1.clone())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.pull(cx)?;
        let (Some((id, _)), Some((made, _))) = (&self.mesh, &self.made) else {
            return Err("err_fit_no_mesh");
        };
        let name = (cx.doc.feature(*id)).map_or(String::new(), |f| f.name.clone());
        let shape = free::dead_sheet(&made.surface, &name)?;
        feature::commit(cx, None, shape.base_name(), FeatureKind::DatumShape(shape));
        Ok(Flow::Finish)
    }
}
