// SPDX-License-Identifier: AGPL-3.0-or-later
//! The axis systems, reference lines and sketches of an analysed part, where
//! they are in space: results are read along their axes and lines (docs/design/
//! analysis-results-kept.md, "Directions" and "Values along a path").

use crate::doc::{FeatureId, FeatureKind};
use crate::reference::{feature_geometry, Resolved};
use crate::session::Session;
use glam::DVec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct System {
    pub id: FeatureId,
    pub name: String,
    pub origin: DVec3,
    /// X, Y and Z.
    pub axes: [DVec3; 3],
}

/// A reference line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Straight {
    pub id: FeatureId,
    pub name: String,
    pub point: DVec3,
    /// Of length one.
    pub along: DVec3,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawn {
    pub id: FeatureId,
    pub name: String,
    /// Its lines in straight pieces.
    pub pieces: Vec<[DVec3; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReferenceGeometry {
    pub systems: Vec<System>,
    pub lines: Vec<Straight>,
    pub sketches: Vec<Drawn>,
}

impl ReferenceGeometry {
    pub fn of(s: &Session) -> ReferenceGeometry {
        let mut out = ReferenceGeometry::default();
        let (doc, build) = (&s.cx.doc, &s.cx.build);
        for f in &doc.state.features {
            let (id, name) = (f.id, f.name.clone());
            match &f.kind {
                FeatureKind::AxisSystem(_) => {
                    let frame = feature_geometry(doc, build, id);
                    if let Ok(Resolved::Frame { origin, x, y, z }) = frame {
                        out.systems.push(System {
                            id,
                            name,
                            origin,
                            axes: [x, y, z],
                        });
                    }
                }
                FeatureKind::RefLine(_) => {
                    let line = feature_geometry(doc, build, id);
                    if let Ok(Resolved::Line { start, end }) = line {
                        let along = (end - start).try_normalize();
                        out.lines.extend(along.map(|along| Straight {
                            id,
                            name,
                            point: start,
                            along,
                        }));
                    }
                }
                FeatureKind::Sketch(sketch) => {
                    let Some(plane) = s.cx.sketch_plane(id) else {
                        continue;
                    };
                    let lines = sketch.curves().into_iter().map(|c| c.polyline());
                    let in_space = |w: &[glam::DVec2]| [w[0], w[1]].map(|p| plane.point(p, 0.0));
                    let pieces = lines.flat_map(|l| l.windows(2).map(in_space).collect::<Vec<_>>());
                    out.sketches.push(Drawn {
                        id,
                        name,
                        pieces: pieces.collect(),
                    });
                }
                _ => {}
            }
        }
        out.sketches.retain(|s| !s.pieces.is_empty());
        out
    }

    pub fn system(&self, id: FeatureId) -> Option<&System> {
        self.systems.iter().find(|s| s.id == id)
    }

    pub fn sketch(&self, id: FeatureId) -> Option<&Drawn> {
        self.sketches.iter().find(|s| s.id == id)
    }
}
