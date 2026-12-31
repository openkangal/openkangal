// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fit to Mesh (docs/design/mesh-fit.md): a click on a mesh finds the plane,
//! cylinder, sphere or cone it belongs to; OK makes the datums of it.

use super::{colour, mesh_at, mesh_to_begin, reading, row, slot};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::commands::feature;
use crate::doc::FeatureId;
use crate::mesh_tools::datums;
use crate::mesh_tools::fit::{fit, usual_distance, Fit, Kind, Shape, Skin, Tolerance};
use crate::mesh_tools::{skin, triangle_at, MeshInput};
use std::f64::consts::{FRAC_PI_4, TAU};
use std::sync::Arc;

const MESH: &str = "f_fit_mesh";
const PLACES: &str = "f_fit_places";
const CLEAR: &str = "f_fit_clear";
const SHAPE: &str = "f_fit_shape";
const ANGLE: &str = "f_fit_angle";
const DISTANCE: &str = "f_fit_distance";
const ROUND: &str = "f_fit_round";
const FOUND: &str = "f_fit_found";
const RADIUS: &str = "f_fit_radius";
const HALF: &str = "f_fit_half_angle";
const LONG: &str = "f_fit_length";
const AREA: &str = "f_fit_area";
const MEAN: &str = "f_fit_mean";
const LARGEST: &str = "f_fit_largest";

/// Automatic, then [`Kind::ALL`].
const SHAPES: &[&str] = &[
    "opt_fit_auto",
    "opt_fit_plane",
    "opt_fit_cylinder",
    "opt_fit_sphere",
    "opt_fit_cone",
];

/// What the fit depends on.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    seeds: Vec<u32>,
    shape: usize,
    tolerance: Tolerance,
}

pub struct FitToMesh {
    mesh: Option<(FeatureId, MeshInput)>,
    skin: Option<Arc<Skin>>,
    /// The triangles clicked.
    seeds: Vec<u32>,
    shape: usize,
    angle: f64,
    /// mm; 0: as the noise of the mesh asks.
    distance: f64,
    round: bool,
    found: Option<Fit>,
    /// What `found` was made for.
    asked: Option<Asked>,
    overlay: Overlay,
    refused: Option<&'static str>,
}

impl Default for FitToMesh {
    fn default() -> FitToMesh {
        FitToMesh {
            mesh: None,
            skin: None,
            seeds: Vec::new(),
            shape: 0,
            angle: 12f64.to_radians(),
            distance: 0.0,
            round: true,
            found: None,
            asked: None,
            overlay: Overlay::default(),
            refused: None,
        }
    }
}

impl FitToMesh {
    fn take(&mut self, mesh: (FeatureId, MeshInput)) {
        let same = (self.mesh.as_ref()).is_some_and(|m| m.0 == mesh.0 && m.1.same(&mesh.1));
        if !same {
            self.skin = skin(&mesh.1).map(Arc::new);
            self.mesh = Some(mesh);
            self.seeds.clear();
        }
    }

    fn tolerance(&self, skin: &Skin) -> Tolerance {
        Tolerance {
            angle: self.angle,
            distance: match self.distance {
                d if d > 0.0 => d,
                _ => usual_distance(skin),
            },
        }
    }

    fn look(&mut self) {
        let Some(skin) = self.skin.clone() else {
            (self.found, self.asked) = (None, None);
            self.overlay = Overlay::default();
            return;
        };
        let asked = Asked {
            seeds: self.seeds.clone(),
            shape: self.shape,
            tolerance: self.tolerance(&skin),
        };
        if self.asked.as_ref() == Some(&asked) {
            return;
        }
        let kind = self.shape.checked_sub(1).map(|k| Kind::ALL[k]);
        self.found = fit(&skin, &self.seeds, kind, asked.tolerance);
        self.overlay = (self.found.as_ref())
            .map(|f| shown(&skin, f, asked.tolerance.distance))
            .unwrap_or_default();
        self.asked = Some(asked);
    }

    fn ready(&self) -> Result<&Fit, &'static str> {
        if self.mesh.is_none() {
            return Err("err_fit_no_mesh");
        }
        if self.seeds.is_empty() {
            return Err("err_fit_no_place");
        }
        self.found.as_ref().ok_or("err_fit_none")
    }
}

/// The region in the colours of its distance, and the outline of the shape.
fn shown(skin: &Skin, fit: &Fit, tolerance: f64) -> Overlay {
    let tint = |p| colour(fit.shape.distance(p) / tolerance);
    let shaded = fit.region.iter().map(|t| {
        let corners = skin.corners(*t);
        (corners, corners.map(tint))
    });
    let mut out = Overlay {
        shaded: Arc::new(shaded.collect()),
        points: vec![fit.middle],
        ..Overlay::default()
    };
    let mut circle = |center, normal, radius: f64| {
        const SIDES: usize = 72;
        let on = datums::plane_across(center, normal);
        let at = |k: usize| {
            let a = k as f64 / SIDES as f64 * TAU;
            on.point(radius * glam::DVec2::from_angle(a), 0.0)
        };
        out.curves.extend((0..SIDES).map(|k| [at(k), at(k + 1)]));
    };
    match fit.shape {
        Shape::Plane { normal, .. } => {
            let long = 0.5 * fit.area.sqrt();
            out.lines.push([fit.middle, fit.middle + long * normal]);
        }
        Shape::Sphere { center, radius } => {
            for n in [glam::DVec3::X, glam::DVec3::Y, glam::DVec3::Z] {
                circle(center, n, radius);
            }
        }
        Shape::Round { axis, .. } => {
            if let Some(ends) = datums::axis_of(fit) {
                for (at, radius) in ends {
                    circle(at, axis, radius);
                }
                out.lines.push(ends.map(|e| e.0));
            }
        }
    }
    out
}

impl Command for FitToMesh {
    fn id(&self) -> &'static str {
        "gt_mesh_fit"
    }

    fn prompt(&self) -> &'static str {
        "prompt_gt_mesh_fit"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(mesh) = mesh_to_begin(cx) {
            self.take(mesh);
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(id) = self.mesh.as_ref().map(|m| m.0) {
            match mesh_at(cx, &SelItem::Feature(id)) {
                Some(mesh) => self.take(mesh),
                None => (self.mesh, self.skin) = (None, None),
            }
        }
        self.look();
    }

    fn fields(&self) -> Vec<Field> {
        let mesh = self.mesh.as_ref().map(|m| Pick::Feature(m.0));
        let mut out = vec![
            slot(MESH, mesh, true),
            row(PLACES, FieldValue::Count(self.seeds.len())),
            row(
                CLEAR,
                FieldValue::Button {
                    enabled: !self.seeds.is_empty(),
                },
            ),
            row(
                SHAPE,
                FieldValue::Choice {
                    options: SHAPES,
                    selected: self.shape,
                },
            ),
            row(ANGLE, FieldValue::Angle(self.angle)),
            row(DISTANCE, FieldValue::Length(self.distance)),
            row(ROUND, FieldValue::Bool(self.round)),
        ];
        let Some(f) = &self.found else {
            return out;
        };
        out.push(row(
            FOUND,
            FieldValue::Info(match f.shape {
                Shape::Plane { .. } => "opt_fit_plane",
                Shape::Sphere { .. } if f.hollow => "fit_hollow_sphere",
                Shape::Sphere { .. } => "opt_fit_sphere",
                Shape::Round { half, .. } => match (half == 0.0, f.hollow) {
                    (true, false) => "opt_fit_cylinder",
                    (true, true) => "fit_hole",
                    (false, false) => "opt_fit_cone",
                    (false, true) => "fit_hollow_cone",
                },
            }),
        ));
        let ends = datums::axis_of(f);
        match f.shape {
            Shape::Sphere { radius, .. } => out.push(row(RADIUS, reading(radius, Unit::Length))),
            Shape::Round { radius, half, .. } => {
                let most = ends.map_or(radius, |e| e[0].1.max(e[1].1));
                out.push(row(RADIUS, reading(most, Unit::Length)));
                if half != 0.0 {
                    out.push(row(HALF, reading(half, Unit::Angle)));
                }
                let long = (f.along[1] - f.along[0]).abs();
                out.push(row(LONG, reading(long, Unit::Length)));
            }
            Shape::Plane { .. } => {}
        }
        out.push(row(AREA, reading(f.area, Unit::Area)));
        out.push(row(MEAN, reading(f.deviation.mean, Unit::Length)));
        out.push(row(LARGEST, reading(f.deviation.largest, Unit::Length)));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (MESH, FieldValue::Slot { filled: None, .. }) => {
                (self.mesh, self.skin) = (None, None);
                self.seeds.clear();
            }
            (SHAPE, FieldValue::Choice { selected, .. }) => {
                self.shape = selected.min(SHAPES.len() - 1)
            }
            (ANGLE, FieldValue::Angle(a)) if a > 0.0 && a <= FRAC_PI_4 => self.angle = a,
            (DISTANCE, FieldValue::Length(d)) if d.is_finite() && d >= 0.0 => self.distance = d,
            (ROUND, FieldValue::Bool(b)) => self.round = b,
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == CLEAR {
            self.seeds.clear();
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(mesh) = mesh_at(cx, item) else {
            self.refused = Some("err_fit_no_mesh");
            return Flow::Continue;
        };
        self.take(mesh);
        // A click in the tree names the mesh alone.
        let Some(at) = cx.pick_at else {
            return Flow::Continue;
        };
        if let Some(t) = self.skin.as_ref().and_then(|s| triangle_at(s, at)) {
            let has = (self.found.as_ref()).is_some_and(|f| f.region.binary_search(&t).is_ok());
            if !has && !self.seeds.contains(&t) {
                self.seeds.push(t);
            }
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        self.overlay.clone()
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.ready().map(|_| ()))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.look();
        let fit = self.ready()?;
        let (base, kind) = datums::first(fit);
        let first = feature::commit(cx, None, base, kind);
        if self.round {
            datums::add_round(&mut cx.doc, fit, first);
        }
        Ok(Flow::Finish)
    }
}
