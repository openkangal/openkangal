// SPDX-License-Identifier: AGPL-3.0-or-later
//! The change a finding asks for, as a feature of the part: a fillet, a
//! thickness, a draft, another number in a hole or fillet that is there.

use super::own_body;
use crate::build::{self, Shape};
use crate::command::{Cx, FieldValue};
use crate::doc::{
    ChamferObject, Document, DraftAngle, EdgeFillet, FeatureId, FeatureKind, Reference, Thickness,
};
use crate::naming::{FaceName, Meet, SubName, SubRef};
use crate::params::ParamRef;
use glam::DVec3;
use kangal_kernel::surface::Surface;
use kangal_make::Change;

/// A change by names, which stay right while the part changes.
#[derive(Clone, Debug, PartialEq)]
pub enum Proposal {
    Fillet {
        edges: Vec<Meet>,
        radius: f64,
    },
    /// Edge fillets that are there.
    Rounds {
        fillets: Vec<FeatureId>,
        radius: f64,
    },
    Thicken {
        faces: Vec<FaceName>,
        by: f64,
    },
    Draft {
        faces: Vec<FaceName>,
        angle: f64,
        neutral: FaceName,
        reverse: bool,
    },
    /// Hole features that are there.
    Holes {
        holes: Vec<FeatureId>,
        diameter: f64,
    },
    Bend {
        radius: f64,
    },
    /// Not a change of the part: another way up in the printer.
    Turn {
        up: DVec3,
    },
}

/// The proposal for `change` of the solid of `shape`; `None` where no
/// command can make it: a round or hole that is part of a sketch.
pub fn proposal(doc: &Document, shape: &Shape, change: &Change) -> Option<Proposal> {
    let name = |face: usize| match shape.name_of(SubRef::Face(face)) {
        SubName::Face(name) => name,
        _ => shape.faces[face],
    };
    let names = |faces: &[usize]| -> Vec<FaceName> { faces.iter().map(|f| name(*f)).collect() };
    let makers = |faces: &[usize], own: fn(&FeatureKind) -> bool| {
        let mut out: Vec<FeatureId> = Vec::new();
        for name in names(faces) {
            let maker = name.instance.map_or(name.feature, |i| i.of);
            if !own(&doc.feature(maker)?.kind) {
                return None;
            }
            if !out.contains(&maker) {
                out.push(maker);
            }
        }
        (!out.is_empty()).then_some(out)
    };
    Some(match change {
        Change::Fillet { edges, radius } => {
            let meet = |e: &usize| match shape.edge_name(*e) {
                SubName::Edge(meet) => Some(meet),
                _ => None,
            };
            Proposal::Fillet {
                edges: edges.iter().map(meet).collect::<Option<_>>()?,
                radius: *radius,
            }
        }
        Change::Radius { faces, radius } => Proposal::Rounds {
            // Only a fillet with one radius has a number to change.
            fillets: makers(
                faces,
                |k| matches!(k, FeatureKind::EdgeFillet(f) if f.variable.is_none()),
            )?,
            radius: *radius,
        },
        Change::Thicken { faces, by } => Proposal::Thicken {
            faces: names(faces),
            by: *by,
        },
        Change::Draft {
            faces,
            angle,
            neutral,
            pull,
        } => Proposal::Draft {
            faces: names(faces),
            angle: *angle,
            neutral: name(*neutral),
            reverse: usual_pull(shape, faces, *neutral)?.dot(*pull) < 0.0,
        },
        Change::Diameter { faces, diameter } => Proposal::Holes {
            holes: makers(faces, |k| matches!(k, FeatureKind::Hole(_)))?,
            diameter: *diameter,
        },
        Change::Bend { radius } => Proposal::Bend { radius: *radius },
        Change::Turn { up } => Proposal::Turn { up: *up },
    })
}

/// Which way Draft Angle pulls by itself: from the neutral face towards the
/// faces that lean (`draft_angle::default_pull`).
fn usual_pull(shape: &Shape, faces: &[usize], neutral: usize) -> Option<DVec3> {
    let solid = &shape.solid;
    let Surface::Plane(plane) = &solid.faces[neutral].surface else {
        return None;
    };
    let n = plane.normal();
    let edges = faces
        .iter()
        .flat_map(|f| solid.faces[*f].loops.iter().flatten());
    let side: f64 = edges
        .map(|c| {
            let e = &solid.edges[c.edge];
            (e.eval(0.5 * (e.t0 + e.t1)) - plane.origin).dot(n)
        })
        .sum();
    Some(if side < 0.0 { -n } else { n })
}

impl Proposal {
    /// Its number, for the dialog.
    pub fn value(&self) -> Option<FieldValue> {
        Some(match self {
            Proposal::Fillet { radius: v, .. }
            | Proposal::Rounds { radius: v, .. }
            | Proposal::Thicken { by: v, .. }
            | Proposal::Holes { diameter: v, .. }
            | Proposal::Bend { radius: v } => FieldValue::Length(*v),
            Proposal::Draft { angle, .. } => FieldValue::Angle(*angle),
            Proposal::Turn { .. } => return None,
        })
    }

    /// The user wants another number. One that cannot be is left out.
    pub fn set(&mut self, value: &FieldValue) {
        match (self, value) {
            (Proposal::Thicken { by, .. }, FieldValue::Length(v)) if *v != 0.0 => *by = *v,
            (
                Proposal::Fillet { radius: old, .. }
                | Proposal::Rounds { radius: old, .. }
                | Proposal::Holes { diameter: old, .. }
                | Proposal::Bend { radius: old },
                FieldValue::Length(v),
            ) if *v > 0.0 => *old = *v,
            (Proposal::Draft { angle, .. }, FieldValue::Angle(v)) if *v > 0.0 => *angle = *v,
            _ => {}
        }
    }

    /// Makes the change in the part, as one undo step. It is tried first: a
    /// change after which a feature fails is refused, with nothing changed.
    pub fn make(&self, cx: &mut Cx, body: FeatureId) -> Result<(), &'static str> {
        let adds = matches!(
            self,
            Proposal::Fillet { .. } | Proposal::Thicken { .. } | Proposal::Draft { .. }
        );
        let in_work = own_body::body(cx, None).map(|b| cx.build.home(b));
        if adds && in_work != Some(body) {
            return Err("err_make_in_work");
        }
        let mut trial = cx.doc.without_history();
        self.write(&mut trial)?;
        let built = build::build(&trial);
        let new = |id: FeatureId| built.failed(id) && !cx.build.failed(id);
        if built.errors.iter().any(|(id, _)| new(*id)) {
            return Err("err_make_fails");
        }
        cx.doc.checkpoint();
        self.write(&mut cx.doc)
    }

    /// Writes the features. The names of new ones are those of their tools.
    fn write(&self, doc: &mut Document) -> Result<(), &'static str> {
        match self {
            Proposal::Fillet { edges, radius } => {
                let edges = edges.iter().cloned().map(ChamferObject::Edge).collect();
                let fillet = EdgeFillet {
                    radius: *radius,
                    ..EdgeFillet::new(edges)
                };
                doc.add("EdgeFillet", FeatureKind::EdgeFillet(fillet));
            }
            Proposal::Thicken { faces, by } => {
                let thicker = Thickness {
                    thickness: *by,
                    faces: faces.clone(),
                    ..Thickness::new()
                };
                doc.add("Thickness", FeatureKind::Thickness(thicker));
            }
            Proposal::Draft {
                faces,
                angle,
                neutral,
                reverse,
            } => {
                let draft = DraftAngle {
                    angle: *angle,
                    faces: faces.clone(),
                    neutral: Some(Reference::Sub(SubName::Face(*neutral))),
                    reverse: *reverse,
                    ..DraftAngle::new()
                };
                doc.add("Draft", FeatureKind::DraftAngle(draft));
            }
            Proposal::Rounds { fillets, radius } => {
                for id in fillets {
                    free(doc, *id, "Radius")?;
                    if let Some(FeatureKind::EdgeFillet(f)) = kind_mut(doc, *id) {
                        f.radius = *radius;
                    }
                }
            }
            Proposal::Holes { holes, diameter } => {
                for id in holes {
                    free(doc, *id, "Diameter")?;
                    if let Some(FeatureKind::Hole(h)) = kind_mut(doc, *id) {
                        // The size of a thread belongs to its standard.
                        if h.thread.threaded {
                            return Err("err_make_threaded");
                        }
                        h.diameter = *diameter;
                    }
                }
            }
            Proposal::Bend { radius } => {
                let (id, _) = doc.sheet_parameters().ok_or("err_make_no_sheet")?;
                free(doc, id, "BendRadius")?;
                if let Some(FeatureKind::SheetMetalParameters(p)) = kind_mut(doc, id) {
                    p.bend_radius = *radius;
                }
            }
            Proposal::Turn { .. } => {}
        }
        Ok(())
    }
}

/// A number driven by a formula is changed there.
fn free(doc: &Document, id: FeatureId, path: &str) -> Result<(), &'static str> {
    match doc.formula_of(&ParamRef::feature(id, path)) {
        Some(_) => Err("err_field_driven"),
        None => Ok(()),
    }
}

fn kind_mut(doc: &mut Document, id: FeatureId) -> Option<&mut FeatureKind> {
    doc.feature_mut(id).map(|f| &mut f.kind)
}
