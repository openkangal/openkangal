// SPDX-License-Identifier: AGPL-3.0-or-later
//! The boxes and rows of the Surface Edge Fillet dialog
//! (docs/design/fillet-options.md §12).

use super::form::{choice, one, place, row, BoxDef, Form, Want};
use crate::command::{Field, FieldValue};
use crate::doc::{
    ChamferObject, FeatureKind, FilletLimit, FilletSection, FilletSize, Propagation, RadiusAt,
    Reference, VariableRadii, Variation,
};
use crate::naming::SubName;
use crate::skin_fillet::SkinFillet;

const EDGES: &str = "f_skinf_edges";
const POINTS: &str = "f_skinf_points";
const KEEP: &str = "f_skinf_keep";
const STOPS: &str = "f_skinf_stops";

const SIZES: &[&str] = &["opt_skinf_radius", "opt_skinf_width", "opt_skinf_keep"];
const SIZE: [FilletSize; 3] = [FilletSize::Radius, FilletSize::Width, FilletSize::KeptEdges];
const SECTIONS: &[&str] = &[
    "opt_sfillet_circular",
    "opt_sfillet_conic",
    "opt_sfillet_curvature",
];
const VARIATIONS: &[&str] = &["opt_sfillet_soft", "opt_sfillet_even"];

#[derive(Clone, Debug)]
pub(super) struct SkinEdgesForm {
    pub data: SkinFillet,
    /// The radius the next point picked gets.
    at_point: f64,
}

impl Default for SkinEdgesForm {
    fn default() -> Self {
        SkinEdgesForm {
            data: SkinFillet::default(),
            at_point: 10.0,
        }
    }
}

/// The feature whose surface `r` is a part of.
fn owner(r: &Reference) -> Option<Reference> {
    r.features().last().map(|&f| Reference::Plane(f))
}

impl SkinEdgesForm {
    fn points(&self) -> &[RadiusAt] {
        let v = self.data.fillet.variable.as_ref();
        v.map_or(&[][..], |v| v.points.as_slice())
    }
}

impl Form for SkinEdgesForm {
    fn boxes(&self) -> Vec<BoxDef> {
        vec![(EDGES, true), (POINTS, true), (KEEP, true), (STOPS, true)]
    }

    fn want(&self, key: &str) -> Want {
        match key {
            EDGES | KEEP => Want::SkinEdge,
            POINTS => Want::SkinVertex,
            _ => Want::Limit,
        }
    }

    fn optional(&self, key: &str) -> bool {
        key != EDGES
    }

    fn prompt(&self, key: &str) -> &'static str {
        match key {
            EDGES => "prompt_skinf_edges",
            POINTS => "prompt_skinf_points",
            KEEP => "prompt_skinf_keep",
            _ => "prompt_skinf_stops",
        }
    }

    fn holds(&self, key: &str) -> Vec<Reference> {
        let f = &self.data.fillet;
        match key {
            EDGES => (f.objects.iter())
                .filter_map(ChamferObject::sub_name)
                .map(Reference::Sub)
                .collect(),
            POINTS => (self.points().iter())
                .map(|p| Reference::Sub(SubName::Vertex(p.vertex.clone())))
                .collect(),
            KEEP => (f.options.keep.iter())
                .map(|e| Reference::Sub(SubName::Edge(e.clone())))
                .collect(),
            STOPS => (f.options.limits.iter())
                .map(|l| l.element.clone())
                .collect(),
            _ => one(&None),
        }
    }

    fn clear(&mut self, key: &str) {
        let f = &mut self.data.fillet;
        match key {
            EDGES => {
                self.data = SkinFillet {
                    surface: None,
                    fillet: crate::doc::EdgeFillet {
                        objects: Vec::new(),
                        ..f.clone()
                    },
                };
            }
            POINTS => f.variable = None,
            KEEP => f.options.keep.clear(),
            _ => f.options.limits.clear(),
        }
    }

    fn refuses(&self, key: &str, r: &Reference) -> Option<&'static str> {
        let own = key == STOPS || self.data.surface.is_none() || owner(r) == self.data.surface;
        (!own).then_some("err_skinf_other")
    }

    fn put(&mut self, key: &str, r: Reference) {
        let f = &mut self.data.fillet;
        match (key, &r) {
            (EDGES, Reference::Sub(name)) => {
                let Some(object) = ChamferObject::from_sub(name) else {
                    return;
                };
                match f.objects.iter().position(|o| *o == object) {
                    Some(i) => {
                        f.objects.remove(i);
                    }
                    None => f.objects.push(object),
                }
                self.data.surface = if f.objects.is_empty() {
                    None
                } else {
                    owner(&r)
                };
            }
            (POINTS, Reference::Sub(SubName::Vertex(v))) => {
                let radii = f.variable.get_or_insert_with(VariableRadii::default);
                match radii.points.iter().position(|p| p.vertex == *v) {
                    Some(i) => {
                        radii.points.remove(i);
                    }
                    None => radii.points.push(RadiusAt {
                        vertex: v.clone(),
                        radius: self.at_point,
                        at: None,
                    }),
                }
                if radii.points.is_empty() {
                    f.variable = None;
                }
            }
            (KEEP, Reference::Sub(SubName::Edge(e))) => {
                let keep = &mut f.options.keep;
                match keep.iter().position(|x| x == e) {
                    Some(i) => {
                        keep.remove(i);
                    }
                    None => keep.push(e.clone()),
                }
            }
            (STOPS, _) => {
                let stops = &mut f.options.limits;
                match stops.iter().position(|l| l.element == r) {
                    Some(i) => {
                        stops.remove(i);
                    }
                    None => stops.push(FilletLimit {
                        element: r,
                        at: None,
                        other_side: false,
                    }),
                }
            }
            _ => {}
        }
    }

    fn rows(&self) -> Vec<Field> {
        let f = &self.data.fillet;
        let o = &f.options;
        let mut rows = vec![choice("f_skinf_size", SIZES, place(&SIZE, &o.size))];
        match o.size {
            FilletSize::Radius => rows.push(row("f_sfillet_radius", FieldValue::Length(f.radius))),
            FilletSize::Width => rows.push(row("f_sfillet_width", FieldValue::Length(o.width))),
            FilletSize::KeptEdges => {}
        }
        rows.push(row("f_skinf_at_point", FieldValue::Length(self.at_point)));
        if let Some(v) = &f.variable {
            let even = usize::from(!v.variation.is_cubic());
            rows.push(choice("f_sfillet_variation", VARIATIONS, even));
        }
        rows.push(choice(
            "f_sfillet_section",
            SECTIONS,
            place(&FilletSection::ALL, &o.section),
        ));
        match o.section {
            FilletSection::Circular => {}
            FilletSection::Conic => rows.push(row("f_sfillet_conic", FieldValue::Number(o.conic))),
            FilletSection::Curvature => {
                rows.push(row("f_sfillet_tension", FieldValue::Number(o.tension)));
            }
        }
        let tangent = f.propagation.is_tangency();
        rows.push(row("f_skinf_tangent", FieldValue::Bool(tangent)));
        if !o.limits.is_empty() {
            let other = o.limits.iter().all(|l| l.other_side);
            rows.push(row("f_sfillet_other_part", FieldValue::Bool(other)));
        }
        rows
    }

    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        let f = &mut self.data.fillet;
        let o = &mut f.options;
        match (key, value) {
            ("f_skinf_size", FieldValue::Choice { selected, .. }) => {
                if let Some(s) = SIZE.get(selected) {
                    o.size = *s;
                }
            }
            ("f_sfillet_radius", FieldValue::Length(r)) => f.radius = r,
            ("f_sfillet_width", FieldValue::Length(w)) => o.width = w,
            ("f_skinf_at_point", FieldValue::Length(r)) => {
                // The last point picked takes it too: it is often typed after.
                self.at_point = r;
                if let Some(p) = f.variable.as_mut().and_then(|v| v.points.last_mut()) {
                    p.radius = r;
                }
            }
            ("f_sfillet_variation", FieldValue::Choice { selected, .. }) => {
                if let Some(v) = &mut f.variable {
                    v.variation = if selected == 0 {
                        Variation::Cubic
                    } else {
                        Variation::Linear
                    };
                }
            }
            ("f_sfillet_section", FieldValue::Choice { selected, .. }) => {
                if let Some(s) = FilletSection::ALL.get(selected) {
                    o.section = *s;
                }
            }
            ("f_sfillet_conic", FieldValue::Number(v)) => o.conic = v,
            ("f_sfillet_tension", FieldValue::Number(v)) => o.tension = v,
            ("f_skinf_tangent", FieldValue::Bool(b)) => {
                f.propagation = if b {
                    Propagation::Tangency
                } else {
                    Propagation::Minimal
                };
            }
            ("f_sfillet_other_part", FieldValue::Bool(b)) => {
                o.limits.iter_mut().for_each(|l| l.other_side = b);
            }
            _ => {}
        }
        false
    }

    fn data(&self) -> FeatureKind {
        FeatureKind::SkinFillet(self.data.clone())
    }
}
