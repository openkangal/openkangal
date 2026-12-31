// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mesh Deviation (docs/design/mesh-fit.md, *Deviation*): how far a mesh lies
//! from a body, in colours and numbers, while the dialog is open.

use super::{colour, mesh_at, mesh_to_begin, row, slot};
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, Flow, Legend, Overlay, Pick, Request, SelFilter,
    SelItem, Unit,
};
use crate::doc::FeatureId;
use crate::mesh_tools::deviation::{measure, Deviation, Numbers, Reference};
use crate::mesh_tools::MeshInput;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::{Mesh, Ray};
use std::sync::Arc;

const MESH: &str = "f_dev_mesh";
const BODY: &str = "f_dev_body";
const TOLERANCE: &str = "f_dev_tolerance";
const MOST: &str = "f_dev_most";
const SHOW: &str = "f_dev_show_body";
const MEAN: &str = "f_dev_mean";
const LARGEST: &str = "f_dev_largest";
const AT: &str = "f_dev_at";
const WITHIN: &str = "f_dev_within";
const LEFT_OUT: &str = "f_dev_left_out";

/// The colours end at so many tolerances.
const SCALE: f64 = 4.0;
const GREY: [u8; 3] = [150, 150, 150];

pub struct MeshDeviation {
    mesh: Option<(FeatureId, MeshInput)>,
    body: Option<FeatureId>,
    tolerance: f64,
    /// Points farther than this are left out; 0: none is.
    most: f64,
    show_body: bool,
    active: usize,
    /// Of this mesh and the body in this state of the model.
    measured: Option<(MeshInput, crate::build::Shape, Deviation)>,
    numbers: Option<Numbers>,
    overlay: Overlay,
    /// What the overlay was made for.
    drawn: Option<[f64; 2]>,
    refused: Option<&'static str>,
}

impl Default for MeshDeviation {
    fn default() -> MeshDeviation {
        MeshDeviation {
            mesh: None,
            body: None,
            tolerance: 0.2,
            most: 0.0,
            show_body: false,
            active: 0,
            measured: None,
            numbers: None,
            overlay: Overlay::default(),
            drawn: None,
            refused: None,
        }
    }
}

/// The feature whose shape `item` belongs to, when a mesh can be compared with
/// it.
pub(super) fn body_at(cx: &Cx, item: &SelItem) -> Option<FeatureId> {
    let id = match item {
        SelItem::Feature(id) | SelItem::Sub { feature: id, .. } => *id,
        _ => return None,
    };
    let shape = cx.build.shape(id)?;
    let faces = matches!(shape.solid.kind(), Some(BodyKind::Solid | BodyKind::Sheet));
    let own = shape.feature;
    (faces || MeshInput::of(&cx.doc, &cx.build, own).is_some()).then_some(own)
}

impl MeshDeviation {
    fn forget(&mut self) {
        self.measured = None;
        self.numbers = None;
        self.drawn = None;
        self.overlay = Overlay::default();
    }

    fn look(&mut self, cx: &Cx) {
        let shape = self.body.and_then(|b| cx.build.shape(b)).cloned();
        let (Some((id, mesh)), Some(shape)) = (&self.mesh, shape) else {
            return self.forget();
        };
        if *id == shape.feature {
            return self.forget();
        }
        let same = (self.measured.as_ref())
            .is_some_and(|m| m.0.same(mesh) && crate::build::Shape::ptr_eq(&m.1, &shape));
        if !same {
            let other = MeshInput::of(&cx.doc, &cx.build, shape.feature);
            let from = match &other {
                Some(mesh) => Some(Reference::mesh(mesh)),
                None => Reference::body(&shape),
            };
            let made = from.and_then(|r| measure(mesh, &r));
            let mesh = mesh.clone();
            self.forget();
            self.measured = made.map(|d| (mesh, shape, d));
        }
        let Some((_, _, d)) = &self.measured else {
            return;
        };
        let now = [self.tolerance, self.most];
        if self.drawn == Some(now) {
            return;
        }
        self.numbers = Some(d.numbers(self.tolerance, self.most));
        self.overlay = self.picture(d);
        self.drawn = Some(now);
    }

    fn picture(&self, d: &Deviation) -> Overlay {
        let tint = |i: u32| match d.distances[i as usize] {
            v if self.most > 0.0 && v.abs() > self.most => GREY,
            v => self.colour(v),
        };
        let shaded = (d.triangles.iter())
            .map(|t| (t.map(|i| d.points[i as usize]), t.map(tint)))
            .collect();
        const HALF: i32 = 4;
        let level = |k: i32| f64::from(k) / f64::from(HALF) * SCALE * self.tolerance;
        Overlay {
            shaded: Arc::new(shaded),
            legend: Some(Legend {
                title: "Deviation (mm)".into(),
                bands: (-HALF..HALF)
                    .map(|k| self.colour(0.5 * (level(k) + level(k + 1))))
                    .collect(),
                labels: (-HALF..=HALF).map(|k| number_text(level(k), 3)).collect(),
            }),
            ..Overlay::default()
        }
    }

    /// All within the tolerance has the one colour in the middle.
    fn colour(&self, v: f64) -> [u8; 3] {
        let past = (v.abs() - self.tolerance).max(0.0) / ((SCALE - 1.0) * self.tolerance);
        colour(past.copysign(v))
    }
}

impl Command for MeshDeviation {
    fn id(&self) -> &'static str {
        "gt_mesh_deviation"
    }

    fn prompt(&self) -> &'static str {
        if self.active == 0 {
            "prompt_gt_mesh_deviation"
        } else {
            "prompt_gt_mesh_deviation_body"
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
        self.body = self.body.filter(|b| cx.build.shape(*b).is_some());
        self.look(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mesh = self.mesh.as_ref().map(|m| Pick::Feature(m.0));
        let mut out = vec![
            slot(MESH, mesh, self.active == 0),
            slot(BODY, self.body.map(Pick::Feature), self.active == 1),
            row(TOLERANCE, FieldValue::Length(self.tolerance)),
            row(MOST, FieldValue::Length(self.most)),
            row(SHOW, FieldValue::Bool(self.show_body)),
        ];
        if let Some(n) = &self.numbers {
            let length = |value| FieldValue::Reading {
                value,
                unit: Unit::Length,
                approx: true,
            };
            out.push(row(MEAN, length(n.mean)));
            out.push(row(LARGEST, length(n.largest)));
            out.push(row(
                AT,
                FieldValue::ReadingPoint {
                    v: n.at.to_array(),
                    approx: true,
                },
            ));
            out.push(row(WITHIN, FieldValue::Text));
            if self.most > 0.0 {
                out.push(row(LEFT_OUT, FieldValue::Text));
            }
        }
        out
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        let part = self.numbers.map_or(0.0, |n| match key {
            WITHIN => n.within,
            _ => n.left_out,
        });
        format!("{} %", number_text(100.0 * part, 2))
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (MESH | BODY, FieldValue::Slot { filled, active }) => {
                let k = usize::from(key == BODY);
                match (k, filled) {
                    (0, None) => self.mesh = None,
                    (1, None) => self.body = None,
                    _ => {}
                }
                if active {
                    self.active = k;
                }
            }
            (TOLERANCE, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => self.tolerance = v,
            (MOST, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.most = v,
            (SHOW, FieldValue::Bool(b)) => self.show_body = b,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.active == 0 {
            match mesh_at(cx, item) {
                Some(mesh) => {
                    self.mesh = Some(mesh);
                    self.active = 1;
                }
                None => self.refused = Some("err_dev_no_mesh"),
            }
            return Flow::Continue;
        }
        match body_at(cx, item) {
            Some(id) if self.mesh.as_ref().is_some_and(|m| m.0 == id) => {
                self.refused = Some("err_dev_itself")
            }
            Some(id) => self.body = Some(id),
            None => self.refused = Some("err_dev_no_body"),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    /// The mesh is drawn by its colours.
    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.numbers.map(|_| Mesh::default())
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.mesh.as_ref().map(|m| m.0)
    }

    fn preview_replaces_all(&self) -> bool {
        !self.show_body
    }

    fn overlay(&self) -> Overlay {
        self.overlay.clone()
    }

    fn read_at(&self, _cx: &Cx, ray: &Ray) -> Option<String> {
        let (_, _, d) = self.measured.as_ref()?;
        let hit = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| d.points[i as usize]);
            let (u, v) = (b - a, c - a);
            let p = ray.dir.cross(v);
            let det = u.dot(p);
            if det.abs() < 1e-300 {
                return None;
            }
            let s = ray.origin - a;
            let y = s.dot(p) / det;
            let q = s.cross(u);
            let z = ray.dir.dot(q) / det;
            let far = v.dot(q) / det;
            if y < 0.0 || z < 0.0 || y + z > 1.0 || far <= 0.0 {
                return None;
            }
            let [i, j, k] = t.map(|i| d.distances[i as usize]);
            Some((far, i + y * (j - i) + z * (k - i)))
        };
        let near = (d.triangles.iter().filter_map(hit)).min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(format!("{} mm", number_text(near.1, 3)))
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
