// SPDX-License-Identifier: AGPL-3.0-or-later
//! Variable Radius Fillet (Part Design dress-up, the Fillets group):
//! edges rounded with a radius that varies along them, given at vertices
//! of the edges or points on them (docs/design/fillet-variable.md). The feature is an Edge
//! Fillet with radii (`EdgeFillet.variable`), named `EdgeFillet.N` like
//! any Edge Fillet.

use super::chamfer::PROPAGATIONS;
use super::dress_up_command::{BoxPick, DressUp, DressUpCommand, PickBox};
use super::{fillet_corners, fillet_options};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::command::{Field, FieldValue, SelFilter};
use crate::doc::{
    ChamferObject, Document, EdgeFillet, FeatureId, FeatureKind, Propagation, RadiusAt,
    VariableRadii, Variation,
};
use crate::dress_up;
use crate::naming::{Role, SubName};

/// The Variable Radius Fillet Definition dialog; also used to redefine one.
pub type VariableFilletCommand = DressUpCommand<VariableFillet>;

/// An Edge Fillet with a variable radius, as the dialog edits it.
#[derive(Clone, Debug, PartialEq)]
pub struct VariableFillet(pub EdgeFillet);

/// The keys of the points' radius rows, in order: the dialog shows one row
/// per picked vertex, so a box holds at most this many.
pub const POINT_ROWS: &[&str] = &[
    "f_fillet_point_1",
    "f_fillet_point_2",
    "f_fillet_point_3",
    "f_fillet_point_4",
    "f_fillet_point_5",
    "f_fillet_point_6",
    "f_fillet_point_7",
    "f_fillet_point_8",
];

/// The Variation list.
pub const VARIATIONS: &[&str] = &["w_variation_cubic", "w_variation_linear"];

/// The points, then the boxes a fillet of one radius has too.
const BOXES: &[PickBox] = &[
    PickBox {
        more: false,
        key: "f_fillet_points",
        filter: SelFilter::Geometry,
    },
    fillet_options::KEEP,
    fillet_options::LIMITS,
    fillet_corners::OWN,
    fillet_corners::SETBACKS,
];

impl VariableFillet {
    fn radii(&self) -> &VariableRadii {
        const NONE: &VariableRadii = &VariableRadii {
            points: Vec::new(),
            variation: Variation::Cubic,
        };
        self.0.variable.as_ref().unwrap_or(NONE)
    }

    fn radii_mut(&mut self) -> &mut VariableRadii {
        self.0.variable.get_or_insert_with(VariableRadii::default)
    }
}

impl DressUp for VariableFillet {
    const ID: &'static str = "variable_fillet";
    const BASE: &'static str = "EdgeFillet";
    const OWN: Role = Role::Fillet;
    const OBJECTS: &'static str = "f_fillet_objects";
    const NOTE: &'static str = "f_fillet_state";
    const PROMPT_OBJECTS: &'static str = "prompt_fillet_objects";
    const PROMPT_DEFINE: &'static str = "prompt_variable_fillet_define";
    const NO_OBJECTS: &'static str = "err_fillet_no_objects";
    const BOXES: &'static [PickBox] = BOXES;

    fn defaults() -> Self {
        VariableFillet(EdgeFillet::variable(Vec::new()))
    }

    fn objects(&self) -> &[ChamferObject] {
        &self.0.objects
    }

    fn objects_mut(&mut self) -> &mut Vec<ChamferObject> {
        &mut self.0.objects
    }

    fn rows_before(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_fillet_radius",
                value: FieldValue::Length(self.0.radius),
            },
            Field {
                key: "f_fillet_variation",
                value: FieldValue::Choice {
                    options: VARIATIONS,
                    selected: match self.radii().variation {
                        Variation::Cubic => 0,
                        Variation::Linear => 1,
                    },
                },
            },
        ]
    }

    fn rows_after(&self) -> Vec<Field> {
        let mut rows: Vec<Field> = self
            .radii()
            .points
            .iter()
            .zip(POINT_ROWS)
            .map(|(p, key)| Field {
                key,
                value: FieldValue::Length(p.radius),
            })
            .collect();
        rows.push(Field {
            key: "f_propagation",
            value: FieldValue::Choice {
                options: PROPAGATIONS,
                selected: match self.0.propagation {
                    Propagation::Tangency => 0,
                    Propagation::Minimal => 1,
                },
            },
        });
        rows
    }

    fn rows_more(&self) -> Vec<Field> {
        let o = &self.0.options;
        let mut rows = fillet_options::limit_rows(&o.limits);
        rows.extend(fillet_options::section_rows(o.section, o.conic, o.tension));
        rows.extend(fillet_corners::rows(o));
        rows
    }

    fn refined(&self) -> bool {
        fillet_options::refined(&self.0.options)
    }

    fn set(&mut self, key: &str, value: FieldValue) {
        let o = &mut self.0.options;
        if fillet_corners::set(o, key, &value) || fillet_options::set(o, key, &value) {
            return;
        }
        match (key, value) {
            ("f_fillet_radius", FieldValue::Length(v)) => self.0.radius = v,
            ("f_fillet_variation", FieldValue::Choice { selected, .. }) => {
                self.radii_mut().variation = if selected == 1 {
                    Variation::Linear
                } else {
                    Variation::Cubic
                }
            }
            ("f_propagation", FieldValue::Choice { selected, .. }) => {
                self.0.propagation = if selected == 1 {
                    Propagation::Minimal
                } else {
                    Propagation::Tangency
                }
            }
            (k, FieldValue::Length(v)) => {
                if let Some(i) = POINT_ROWS.iter().position(|r| *r == k) {
                    if let Some(p) = self.radii_mut().points.get_mut(i) {
                        p.radius = v;
                    }
                }
            }
            _ => {}
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        let good = |r: f64| r.is_finite() && r > 0.0;
        if !self.radii().points.iter().all(|p| good(p.radius)) {
            return Err("err_fillet_radius");
        }
        dress_up::check_fillet(&self.0)
    }

    fn apply(
        &self,
        doc: &Document,
        built: &Build,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Result<Body, Failure> {
        dress_up::fillet(doc, built, &self.0, feature, input)
    }

    fn into_kind(self) -> FeatureKind {
        FeatureKind::EdgeFillet(self.0)
    }

    fn box_len(&self, i: usize) -> usize {
        match i.checked_sub(1) {
            None => self.radii().points.len(),
            Some(i) => fillet_options::box_len(&self.0.options, i),
        }
    }

    fn clear_box(&mut self, i: usize) {
        match i.checked_sub(1) {
            None => self.radii_mut().points.clear(),
            Some(i) => fillet_options::clear_box(&mut self.0.options, i),
        }
    }

    /// A new point takes the fillet's radius; its row changes it. A vertex
    /// is taken as it is; a click on an edge puts the point where it lands
    /// on the edge (a point on the edge). A closed edge (a boss rim)
    /// takes no point between its ends (one there
    /// is refused). A click near a point already there takes it out.
    fn toggle(&mut self, i: usize, pick: &BoxPick) -> Result<(), &'static str> {
        if let Some(i) = i.checked_sub(1) {
            return fillet_options::toggle(&mut self.0, i, pick);
        }
        let radius = self.0.radius;
        let (vertex, at) = match (pick.name, pick.on_edge) {
            (Some(SubName::Vertex(v)), _) => (v.clone(), None),
            (Some(SubName::Edge(_)), Some((_, true))) => return Err("err_fillet_point_closed"),
            (Some(SubName::Edge(e)), Some((p, false))) => (e.clone(), Some(p)),
            _ => return Err("err_points_vertex"),
        };
        let points = &mut self.radii_mut().points;
        let same = |q: &RadiusAt| {
            q.vertex == vertex
                && match (q.at, at) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.distance(b) <= POINT_PICK,
                    _ => false,
                }
        };
        if let Some(i) = points.iter().position(same) {
            points.remove(i);
            return Ok(());
        }
        if points.len() >= POINT_ROWS.len() {
            return Err("err_fillet_points_full");
        }
        points.push(RadiusAt { vertex, radius, at });
        Ok(())
    }
}

/// How near a point on an edge a click takes that point out (mm).
const POINT_PICK: f64 = 0.5;
