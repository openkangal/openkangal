// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rules a finished skin is held against, each with its limit, the worst
//! value found and the places that break it.

use crate::brep::{EdgeId, Solid};
use crate::geom::Tri;
use crate::gsd_ops::joints::{connections, joints, Connection, Gap};
use crate::gsd_ops::most_bent::most_bent;
use crate::surface::Surface;
use crate::wireframe::length;
use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The gap at a joint, mm.
    Gap,
    /// How much the skin turns at a joint, radians.
    Angle,
    /// The jump of its bend there, a part of 1.
    Jump,
    /// Edges of one face only: how many there may be.
    Open,
    /// The length of an edge, mm.
    Short,
    /// The width of a face (twice its area over its border), mm.
    Narrow,
    /// The least radius, mm.
    Radius,
    /// Inner lines of a free-form face in one direction.
    Lines,
    /// Its degree.
    Degree,
}

impl Rule {
    pub const ALL: [Rule; 9] = [
        Rule::Gap,
        Rule::Angle,
        Rule::Jump,
        Rule::Open,
        Rule::Short,
        Rule::Narrow,
        Rule::Radius,
        Rule::Lines,
        Rule::Degree,
    ];

    /// Is a small value the bad one?
    pub fn at_least(self) -> bool {
        matches!(self, Rule::Short | Rule::Narrow | Rule::Radius)
    }
}

/// A place that breaks a rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fault {
    pub at: DVec3,
    pub value: f64,
}

/// What came of one rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub rule: Rule,
    pub limit: f64,
    /// The worst value there is; `None`: nothing the rule speaks of.
    pub worst: Option<f64>,
    /// The worst one first.
    pub faults: Vec<Fault>,
    /// Places the rule could not be read at.
    pub unread: usize,
}

impl Verdict {
    pub fn passed(&self) -> bool {
        self.faults.is_empty() && self.unread == 0
    }
}

/// Readings along a joint.
const SAMPLES: usize = 25;

fn middle(solid: &Solid, e: EdgeId) -> DVec3 {
    let e = &solid.edges[e];
    e.eval(0.5 * (e.t0 + e.t1))
}

/// Holds the skins, each with its display triangles, against `rules`. Edges of
/// two skins within `reach` of each other are a joint.
pub fn judge(skins: &[(&Solid, &[Tri])], rules: &[(Rule, f64)], reach: f64) -> Vec<Verdict> {
    let asked = |r: Rule| rules.iter().any(|x| x.0 == r);
    // Joints are read once for the three rules on them.
    let mut met: Vec<Connection> = Vec::new();
    let mut gaps: Vec<Fault> = Vec::new();
    if asked(Rule::Gap) || asked(Rule::Angle) || asked(Rule::Jump) {
        for (i, (a, _)) in skins.iter().enumerate() {
            met.extend(joints(a, SAMPLES));
            for (b, _) in &skins[i + 1..] {
                met.extend(connections(a, Some(*b), reach, SAMPLES));
            }
        }
        gaps = skins.iter().flat_map(|(s, _)| shared_gaps(s)).collect();
    }
    let along = |value: &dyn Fn(&Gap) -> f64| -> Vec<Fault> {
        (met.iter())
            .filter_map(|c| {
                c.gaps()
                    .map(|g| Fault {
                        at: g.at,
                        value: value(g),
                    })
                    .max_by(|a, b| a.value.total_cmp(&b.value))
            })
            .collect()
    };
    rules
        .iter()
        .map(|&(rule, limit)| {
            let mut unread = 0;
            let all: Vec<Fault> = match rule {
                Rule::Gap => {
                    let mut all = along(&|g| g.distance);
                    all.extend(&gaps);
                    all.extend(met.iter().flat_map(|c| &c.open).map(|o| Fault {
                        at: o.widest[0],
                        value: o.width(),
                    }));
                    all
                }
                Rule::Angle => along(&|g| g.angle),
                Rule::Jump => along(&|g| g.curvature),
                Rule::Open => {
                    let open: Vec<Fault> = (skins.iter())
                        .flat_map(|(s, _)| {
                            let uses = uses(s);
                            let one = move |e: &usize| uses[*e] == 1;
                            (0..s.edges.len()).filter(one).map(move |e| Fault {
                                at: middle(s, e),
                                value: 1.0,
                            })
                        })
                        .collect();
                    // The rule is on their number.
                    let count = open.len() as f64;
                    return Verdict {
                        rule,
                        limit,
                        worst: Some(count),
                        faults: if count > limit { open } else { Vec::new() },
                        unread,
                    };
                }
                Rule::Short => (skins.iter())
                    .flat_map(|(s, _)| {
                        (0..s.edges.len()).map(move |e| {
                            let edge = &s.edges[e];
                            Fault {
                                at: middle(s, e),
                                value: length(&edge.curve, edge.t0, edge.t1),
                            }
                        })
                    })
                    .collect(),
                Rule::Narrow => skins.iter().flat_map(|(s, t)| widths(s, t)).collect(),
                Rule::Radius => (skins.iter())
                    .filter_map(|(s, _)| {
                        let found = most_bent(s);
                        unread += found.without_value + found.unread;
                        found.most.filter(|m| m.bend > 1e-12).map(|m| Fault {
                            at: m.at,
                            value: 1.0 / m.bend,
                        })
                    })
                    .collect(),
                Rule::Lines | Rule::Degree => (skins.iter())
                    .flat_map(|(s, t)| patches(s, t, rule == Rule::Degree))
                    .collect(),
            };
            let sign = if rule.at_least() { -1.0 } else { 1.0 };
            let worst =
                (all.iter().map(|f| f.value)).max_by(|a, b| (a * sign).total_cmp(&(b * sign)));
            let mut faults: Vec<Fault> = (all.into_iter())
                .filter(|f| !f.value.is_finite() || (f.value - limit) * sign > 1e-12)
                .collect();
            faults.sort_by(|a, b| (b.value * sign).total_cmp(&(a.value * sign)));
            Verdict {
                rule,
                limit,
                worst,
                faults,
                unread,
            }
        })
        .collect()
}

/// How many times faces run along each edge.
fn uses(solid: &Solid) -> Vec<usize> {
    let mut uses = vec![0; solid.edges.len()];
    for ce in solid.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
        uses[ce.edge] += 1;
    }
    uses
}

/// How far the two faces of a shared edge lie apart along it.
fn shared_gaps(solid: &Solid) -> Vec<Fault> {
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            beside[ce.edge].push(f);
        }
    }
    (beside.iter().enumerate())
        .filter_map(|(e, faces)| {
            let [f, g] = faces.as_slice() else {
                return None;
            };
            let edge = &solid.edges[e];
            (0..SAMPLES)
                .map(|k| {
                    let t = edge.t0 + (edge.t1 - edge.t0) * k as f64 / (SAMPLES - 1) as f64;
                    let at = edge.eval(t);
                    let on = |f: usize| solid.faces[f].surface.closest(at).1;
                    Fault {
                        at,
                        value: on(*f).distance(on(*g)),
                    }
                })
                .max_by(|a, b| a.value.total_cmp(&b.value))
        })
        .collect()
}

/// The width of every face: twice its area over the length of its border.
fn widths(solid: &Solid, tris: &[Tri]) -> Vec<Fault> {
    let mut area = vec![0.0; solid.faces.len()];
    let mut place = vec![(0.0, DVec3::ZERO); solid.faces.len()];
    for t in tris {
        let size = 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
        let f = t.face as usize;
        area[f] += size;
        if size > place[f].0 {
            place[f] = (size, (t.p[0] + t.p[1] + t.p[2]) / 3.0);
        }
    }
    (solid.faces.iter().enumerate())
        .filter_map(|(f, face)| {
            let border: f64 = (face.loops.iter().flatten())
                .map(|ce| {
                    let e = &solid.edges[ce.edge];
                    length(&e.curve, e.t0, e.t1)
                })
                .sum();
            // A whole ball has no border and is not narrow.
            (border > 0.0 && area[f] > 0.0).then(|| Fault {
                at: place[f].1,
                value: 2.0 * area[f] / border,
            })
        })
        .collect()
}

/// The larger number of inner lines, or the larger degree, of free-form faces.
fn patches(solid: &Solid, tris: &[Tri], degree: bool) -> Vec<Fault> {
    (solid.faces.iter().enumerate())
        .filter_map(|(f, face)| {
            let Surface::Bspline(b) = &face.surface else {
                return None;
            };
            let value = if degree {
                b.degree().into_iter().max()?
            } else {
                [0, 1]
                    .map(|d| b.breaks(d).len().saturating_sub(2))
                    .into_iter()
                    .max()?
            };
            let tri = tris.iter().find(|t| t.face as usize == f)?;
            Some(Fault {
                at: (tri.p[0] + tri.p[1] + tri.p[2]) / 3.0,
                value: value as f64,
            })
        })
        .collect()
}
