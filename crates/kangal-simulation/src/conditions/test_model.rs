// SPDX-License-Identifier: AGPL-3.0-or-later
//! A host for the tests: an angle bracket with four holes, a bore and a
//! fillet, and a pin, as plain facts about their faces and edges.

use super::{Frame, Host, Quantity, Reference};
use crate::selection::{EntityKind, EntityRef, SelectionHost, SurfaceShape, Test};
use std::collections::BTreeMap;

struct Fact {
    entity: EntityRef,
    shape: Option<SurfaceShape>,
    radius: f64,
    hole: bool,
    normal: [f64; 3],
    /// Ids of neighbours over a tangent joint.
    tangent: Vec<&'static str>,
    /// Ids of the faces an edge bounds.
    bounds: Vec<&'static str>,
}

pub(crate) struct Model {
    facts: Vec<Fact>,
    /// Entities that were split: id, ids of the pieces.
    pub split: BTreeMap<String, Vec<String>>,
    pub parameters: BTreeMap<String, f64>,
}

pub(crate) fn face(id: &str) -> EntityRef {
    let body = if id.starts_with("pin") {
        "pin"
    } else {
        "bracket"
    };
    EntityRef::face(body, id, &format!("Face {id}"))
}

pub(crate) fn edge(id: &str) -> EntityRef {
    EntityRef::new(EntityKind::Edge, "bracket", id, &format!("Edge {id}"))
}

pub(crate) fn body(id: &str) -> EntityRef {
    EntityRef::body(id, id)
}

impl Model {
    pub fn bracket() -> Self {
        let fact = |entity, shape| Fact {
            entity,
            shape,
            radius: 0.0,
            hole: false,
            normal: [0.0; 3],
            tangent: Vec::new(),
            bounds: Vec::new(),
        };
        let plane = |id: &str, normal| Fact {
            normal,
            ..fact(face(id), Some(SurfaceShape::Plane))
        };
        let cylinder = |id: &str, radius, hole| Fact {
            radius,
            hole,
            ..fact(face(id), Some(SurfaceShape::Cylinder))
        };
        let mut facts = vec![fact(body("bracket"), None), fact(body("pin"), None)];
        facts.push(plane("bottom", [0.0, 0.0, -1.0]));
        facts.push(Fact {
            tangent: vec!["fillet"],
            ..plane("top", [0.0, 0.0, 1.0])
        });
        facts.push(Fact {
            tangent: vec!["fillet"],
            ..plane("wall", [1.0, 0.0, 0.0])
        });
        facts.push(Fact {
            tangent: vec!["top", "wall"],
            ..cylinder("fillet", 5.0, true)
        });
        for id in ["hole1", "hole2", "hole3", "hole4"] {
            facts.push(cylinder(id, 5.0, true));
        }
        facts.push(cylinder("bore", 12.0, true));
        facts.push(cylinder("pin_side", 12.0, false));
        facts.push(Fact {
            bounds: vec!["bottom", "hole1"],
            ..fact(edge("rim1"), None)
        });
        facts.push(Fact {
            bounds: vec!["bottom", "hole2"],
            ..fact(edge("rim2"), None)
        });
        facts.push(Fact {
            bounds: vec!["top", "wall"],
            ..fact(edge("side"), None)
        });
        Self {
            facts,
            split: BTreeMap::new(),
            parameters: BTreeMap::new(),
        }
    }

    /// The part was edited: the face or edge is gone.
    pub fn delete(&mut self, id: &str) {
        self.facts.retain(|f| f.entity.id != id);
    }

    fn fact(&self, id: &str) -> Option<&Fact> {
        self.facts.iter().find(|f| f.entity.id == id)
    }

    fn passes(&self, f: &Fact, test: &Test) -> Result<bool, String> {
        Ok(match test {
            Test::All => true,
            Test::OnBodies { bodies } => bodies.iter().any(|b| b.body == f.entity.body),
            Test::Shape { shape } => f.shape == Some(*shape),
            Test::Radius {
                radius,
                tolerance,
                hole,
            } => {
                f.shape == Some(SurfaceShape::Cylinder)
                    && (f.radius - radius).abs() <= *tolerance
                    && hole.map_or(true, |h| h == f.hole)
            }
            Test::TangentTo { seeds, .. } => {
                let mut chain: Vec<&str> = seeds.iter().map(|s| s.id.as_str()).collect();
                let mut i = 0;
                while i < chain.len() {
                    for next in self
                        .fact(chain[i])
                        .map(|f| f.tangent.clone())
                        .unwrap_or_default()
                    {
                        if !chain.contains(&next) {
                            chain.push(next);
                        }
                    }
                    i += 1;
                }
                chain.contains(&f.entity.id.as_str())
            }
            Test::Facing { direction: d, .. } => {
                (0..3).map(|i| d[i] * f.normal[i]).sum::<f64>() > 0.99
            }
            Test::BoundaryOf { of } => of.iter().any(|e| f.bounds.contains(&e.id.as_str())),
            other => return Err(format!("no answer to \"{}\"", other.name())),
        })
    }
}

impl SelectionHost for Model {
    fn follow(&self, entity: &EntityRef) -> Vec<EntityRef> {
        if let Some(pieces) = self.split.get(&entity.id) {
            return pieces.iter().map(|p| face(p)).collect();
        }
        self.facts
            .iter()
            .filter(|f| f.entity.same(entity))
            .map(|f| f.entity.clone())
            .collect()
    }

    fn find(&self, kind: EntityKind, test: &Test) -> Result<Vec<EntityRef>, String> {
        let mut found = Vec::new();
        for f in self.facts.iter().filter(|f| f.entity.kind == kind) {
            if self.passes(f, test)? {
                found.push(f.entity.clone());
            }
        }
        Ok(found)
    }
}

/// An axis system turned a quarter around Z at (100, 0, 0): its X is the Y of
/// the model.
pub(crate) const TURNED: Frame = Frame {
    origin: [100.0, 0.0, 0.0],
    axes: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
};

impl Host for Model {
    fn evaluate(&self, text: &str, _: Quantity) -> Result<f64, String> {
        self.parameters
            .get(text)
            .copied()
            .ok_or_else(|| format!("{text} is unknown"))
    }

    fn direction(&self, r: &Reference) -> Option<[f64; 3]> {
        (r.id == "shaft_axis").then_some([0.0, 0.0, 2.0])
    }

    fn point(&self, r: &Reference) -> Option<[f64; 3]> {
        (r.id == "shaft_axis").then_some([30.0, 40.0, 0.0])
    }

    fn frame(&self, r: &Reference) -> Option<Frame> {
        (r.id == "turned").then_some(TURNED)
    }

    fn shape(&self, face: &EntityRef) -> Option<SurfaceShape> {
        self.fact(&face.id)?.shape
    }
}
