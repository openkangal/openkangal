// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mesh Size in a Region (docs/design/analysis-options.md, "Mesh"): an
//! element size inside a ball, a box or a cylinder, wherever it lies. A
//! click on the part places it: around a corner, an edge or a face, a
//! cylinder around a round face; every value can be typed. The region is
//! drawn while it is changed. A box can be turned, and another body can
//! stand for the region: it is picked, not typed.

use super::analysis_setup::{write, NO_ANALYSIS};
use crate::analysis::{turned_axes, Item, ItemId, LocalSize, Region};
use crate::analysis_case::size_of;
use crate::analysis_mesh_picture::around;
use crate::analysis_state::{current_mesh, mesh_to_edit};
use crate::build::Shape;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::naming::SubRef;
use glam::DVec3;
use kangal_kernel::surface::Surface;
use std::f64::consts::TAU;

const PLACE: &str = "f_ana_region_place";
const SHAPE: &str = "f_ana_region_shape";
const SHAPES: &[&str] = &[
    "ana_region_ball",
    "ana_region_box",
    "ana_region_cylinder",
    "ana_region_body",
];
/// The one of them that is another body.
const BODY_SHAPE: usize = 3;
const POINT: [&str; 3] = ["f_ana_point_x", "f_ana_point_y", "f_ana_point_z"];
const TO: [&str; 3] = ["f_ana_to_x", "f_ana_to_y", "f_ana_to_z"];
const SIDE: [&str; 3] = ["f_ana_side_x", "f_ana_side_y", "f_ana_side_z"];
const TURN: [&str; 3] = [
    "f_ana_region_turn_x",
    "f_ana_region_turn_y",
    "f_ana_region_turn_z",
];
const BODY: &str = "f_ana_region_body";
const BEYOND: &str = "f_ana_region_beyond";
const RADIUS: &str = "f_ana_region_radius";
const SIZE: &str = "f_ana_local_size";
/// A region placed by a click reaches this much further than what was
/// clicked.
const WIDER: f64 = 1.25;
/// Straight pieces of a circle of the drawing.
const PIECES: usize = 48;

pub struct SizeRegion {
    editing: Option<ItemId>,
    region: Region,
    size: f64,
    /// The size of the rest of the mesh.
    usual: f64,
    placed: Option<Pick>,
    /// The region while another body stands for it: what the other shapes
    /// come back to.
    before: Region,
    /// The corners of the box around that body; none while no body is there.
    around: Option<[DVec3; 2]>,
}

impl Default for SizeRegion {
    fn default() -> SizeRegion {
        let region = Region::Ball {
            center: [0.0; 3],
            radius: 1.0,
        };
        SizeRegion {
            editing: None,
            region,
            before: region,
            around: None,
            size: 1.0,
            usual: 1.0,
            placed: None,
        }
    }
}

/// The middle of a region and half of its sides along X, Y and Z. Another
/// body has no place of its own here.
fn extent(r: Region) -> (DVec3, DVec3) {
    match r {
        Region::Ball { center, radius } => (center.into(), DVec3::splat(radius)),
        Region::Box {
            center,
            sides,
            turned,
        } => {
            let axes = turned_axes(turned);
            let half = (0..3).map(|i| axes[i].abs() * sides[i] / 2.0).sum();
            (center.into(), half)
        }
        Region::Body { .. } => (DVec3::ZERO, DVec3::ONE),
        Region::Cylinder { ends, radius } => {
            let [a, b] = ends.map(DVec3::from);
            let half = ((b - a) / 2.0).abs();
            ((a + b) / 2.0, half.max(DVec3::splat(radius)))
        }
    }
}

/// The region of shape `i` in the place and about the size of `r`.
fn as_shape(r: Region, i: usize) -> Region {
    let (middle, half) = extent(r);
    let center = middle.to_array();
    match i {
        0 => Region::Ball {
            center,
            radius: half.max_element(),
        },
        1 => Region::Box {
            center,
            sides: (half * 2.0).to_array(),
            turned: [0.0; 3],
        },
        _ => {
            let up = DVec3::Z * half.z;
            Region::Cylinder {
                ends: [middle - up, middle + up].map(|p| p.to_array()),
                radius: half.x.max(half.y),
            }
        }
    }
}

fn shape_index(r: Region) -> usize {
    match r {
        Region::Ball { .. } => 0,
        Region::Box { .. } => 1,
        Region::Cylinder { .. } => 2,
        Region::Body { .. } => BODY_SHAPE,
    }
}

/// The region a click on `sub` gives, at least `least` in every direction.
/// A round face gets a cylinder about its axis, other things keep the shape
/// chosen.
fn placed_on(solid: &Shape, sub: SubRef, now: Region, least: f64) -> Option<Region> {
    let points: Vec<DVec3> = match sub {
        SubRef::Vertex(v) => vec![*solid.solid.vertices.get(v)?],
        SubRef::Edge(e) => {
            let edge = solid.solid.edges.get(e)?;
            let at = |i: usize| edge.eval(edge.t0 + (edge.t1 - edge.t0) * i as f64 / 32.0);
            (0..=32).map(at).collect()
        }
        SubRef::Face(f) => {
            let on = |t: &&kangal_kernel::geom::Tri| t.face as usize == f;
            let tris = solid.mesh.tris.iter().filter(on);
            tris.flat_map(|t| t.p).collect()
        }
    };
    if let SubRef::Face(f) = sub {
        if let Surface::Cylinder(c) = solid.solid.faces.get(f)?.surface {
            let along = |p: &DVec3| (*p - c.frame.origin).dot(c.frame.z);
            let from = points.iter().map(along).fold(f64::INFINITY, f64::min);
            let to = points.iter().map(along).fold(f64::NEG_INFINITY, f64::max);
            let end = |t: f64| (c.frame.origin + c.frame.z * t).to_array();
            return Some(Region::Cylinder {
                ends: [end(from), end(to)],
                radius: c.radius * WIDER,
            });
        }
    }
    let [lo, hi] = around(points.into_iter(), 0.0)?;
    let half = ((hi - lo) / 2.0 * WIDER).max(DVec3::splat(least));
    let whole = Region::Box {
        center: ((lo + hi) / 2.0).to_array(),
        sides: (half * 2.0).to_array(),
        turned: [0.0; 3],
    };
    Some(match shape_index(now) {
        // A ball that holds the thing, not its box.
        0 => Region::Ball {
            center: ((lo + hi) / 2.0).to_array(),
            radius: (lo.distance(hi) / 2.0 * WIDER).max(least),
        },
        i => as_shape(whole, i),
    })
}

/// The circle about `axis` through the points `radius` from `center`.
fn circle(center: DVec3, axis: DVec3, radius: f64) -> impl Iterator<Item = [DVec3; 2]> {
    let (x, y) = axis.any_orthonormal_pair();
    let at = move |i: usize| {
        let a = TAU * i as f64 / PIECES as f64;
        center + (x * a.cos() + y * a.sin()) * radius
    };
    (0..PIECES).map(move |i| [at(i), at(i + 1)])
}

/// The lines a region is drawn with.
fn outline(r: Region) -> Vec<[DVec3; 2]> {
    match r {
        Region::Ball { center, radius } => {
            let all = DVec3::AXES.into_iter();
            all.flat_map(|a| circle(center.into(), a, radius)).collect()
        }
        Region::Box {
            center,
            sides,
            turned,
        } => {
            let axes = turned_axes(turned);
            let corner = |i: usize| {
                let sign = |bit: usize| if i >> bit & 1 == 1 { 0.5 } else { -0.5 };
                let along = |k: usize| axes[k] * (sides[k] * sign(k));
                DVec3::from(center) + along(0) + along(1) + along(2)
            };
            let beside = |i: usize| (0..3).map(move |bit| (i, i | 1 << bit));
            let edges = (0..8).flat_map(beside).filter(|(a, b)| a != b);
            edges.map(|(a, b)| [corner(a), corner(b)]).collect()
        }
        Region::Cylinder { ends, radius } => {
            let [a, b] = ends.map(DVec3::from);
            let axis = (b - a).normalize_or(DVec3::Z);
            let rims = circle(a, axis, radius).chain(circle(b, axis, radius));
            let mut out: Vec<[DVec3; 2]> = rims.collect();
            let (x, y) = axis.any_orthonormal_pair();
            out.extend([x, y, -x, -y].map(|d| [a + d * radius, b + d * radius]));
            out
        }
        Region::Body { .. } => Vec::new(),
    }
}

fn lengths(keys: [&'static str; 3], v: [f64; 3], out: &mut Vec<Field>) {
    out.extend((0..3).map(|i| Field {
        key: keys[i],
        value: FieldValue::Length(v[i]),
    }));
}

/// The value of `keys` that row `key` shows.
fn slot<'a>(keys: [&str; 3], key: &str, v: &'a mut [f64; 3]) -> Option<&'a mut f64> {
    keys.iter().position(|k| *k == key).map(|i| &mut v[i])
}

/// The value row `key` shows, and whether it must be positive.
fn value_of<'a>(r: &'a mut Region, key: &str) -> Option<(&'a mut f64, bool)> {
    match r {
        Region::Ball { center, radius } => match key {
            RADIUS => Some((radius, true)),
            _ => slot(POINT, key, center).map(|v| (v, false)),
        },
        Region::Box { center, sides, .. } => match slot(SIDE, key, sides) {
            Some(v) => Some((v, true)),
            None => slot(POINT, key, center).map(|v| (v, false)),
        },
        Region::Cylinder { ends, radius } => {
            let [from, to] = ends;
            match key {
                RADIUS => Some((radius, true)),
                _ => (slot(POINT, key, from).or(slot(TO, key, to))).map(|v| (v, false)),
            }
        }
        // Not below 0, which `set_field` sees to.
        Region::Body { .. } => None,
    }
}

impl SizeRegion {
    /// Another shape was chosen.
    fn reshape(&mut self, selected: usize) {
        if selected == shape_index(self.region) {
            return;
        }
        let of_body = matches!(self.region, Region::Body { .. });
        let from = if of_body { self.before } else { self.region };
        if selected == BODY_SHAPE {
            self.before = from;
            (self.around, self.placed) = (None, None);
            self.region = Region::Body {
                body: FeatureId(0),
                beyond: 0.0,
            };
        } else if selected == shape_index(from) {
            self.region = from;
        } else {
            self.region = as_shape(from, selected);
        }
    }

    /// Finds the box around the body that stands for the region.
    fn look_at_body(&mut self, cx: &Cx) {
        self.around = match self.region {
            Region::Body { body, .. } => {
                let source = cx.analysis.source.as_ref();
                let solid = source.and_then(|s| s.solid(Some(body)));
                let found = solid.and_then(|s| s.mesh.bounds());
                self.placed = found.map(|_| Pick::Feature(body));
                found.map(|(lo, hi)| [lo, hi])
            }
            _ => None,
        };
    }

    /// The lines drawn: of another body the box around it.
    fn lines(&self) -> Vec<[DVec3; 2]> {
        outline(match self.around {
            Some([lo, hi]) => Region::Box {
                center: ((lo + hi) / 2.0).to_array(),
                sides: (hi - lo).to_array(),
                turned: [0.0; 3],
            },
            None => self.region,
        })
    }

    fn is_drawn(&self) -> bool {
        match self.region {
            Region::Cylinder { ends, .. } => ends[0] != ends[1],
            Region::Body { .. } => self.around.is_some(),
            _ => true,
        }
    }
}

impl Command for SizeRegion {
    fn id(&self) -> &'static str {
        "ana_size_region"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_region"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.region {
                Region::Body { .. } => SelFilter::Body,
                _ => SelFilter::Geometry,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let mesh = current_mesh(a, &cx.analysis);
        let source = cx.analysis.source.as_ref();
        if let Some(solid) = source.and_then(|s| s.solid(mesh.body)) {
            self.usual = size_of(mesh, solid);
            let (lo, hi) = solid.mesh.bounds().unwrap_or_default();
            self.region = Region::Ball {
                center: ((lo + hi) / 2.0).to_array(),
                radius: 2.0 * self.usual,
            };
        }
        self.size = self.usual / 2.0;
        if let Some(id) = cx.analysis.edit.take() {
            let mut all = a.meshes.iter().flat_map(|m| &m.local_sizes);
            if let Some(old) = all.find(|i| i.id == id) {
                if let Some(region) = old.what.region {
                    self.before = self.region;
                    (self.editing, self.region) = (Some(id), region);
                    self.size = old.what.size;
                }
            }
        }
        self.look_at_body(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let of_body = matches!(self.region, Region::Body { .. });
        let mut out = vec![
            Field {
                key: if of_body { BODY } else { PLACE },
                value: FieldValue::Slot {
                    filled: self.placed,
                    active: true,
                },
            },
            Field {
                key: SHAPE,
                value: FieldValue::Choice {
                    options: SHAPES,
                    selected: shape_index(self.region),
                },
            },
        ];
        let mut radius = None;
        match self.region {
            Region::Ball { center, radius: r } => {
                lengths(POINT, center, &mut out);
                radius = Some(r);
            }
            Region::Box {
                center,
                sides,
                turned,
            } => {
                lengths(POINT, center, &mut out);
                lengths(SIDE, sides, &mut out);
                out.extend((0..3).map(|i| Field {
                    key: TURN[i],
                    value: FieldValue::Angle(turned[i]),
                }));
            }
            Region::Body { beyond, .. } => out.push(Field {
                key: BEYOND,
                value: FieldValue::Length(beyond),
            }),
            Region::Cylinder { ends, radius: r } => {
                lengths(POINT, ends[0], &mut out);
                lengths(TO, ends[1], &mut out);
                radius = Some(r);
            }
        }
        out.extend(radius.map(|r| Field {
            key: RADIUS,
            value: FieldValue::Length(r),
        }));
        out.push(Field {
            key: SIZE,
            value: FieldValue::Length(self.size),
        });
        if self.size >= self.usual {
            out.push(Field {
                key: "f_ana_note",
                value: FieldValue::Info("ana_note_region_coarse"),
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (SHAPE, FieldValue::Choice { selected, .. }) if selected < SHAPES.len() => {
                self.reshape(selected);
            }
            (PLACE, FieldValue::Slot { filled: None, .. }) => self.placed = None,
            (BODY, FieldValue::Slot { filled: None, .. }) => {
                (self.placed, self.around) = (None, None);
            }
            (BEYOND, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => {
                if let Region::Body { beyond, .. } = &mut self.region {
                    *beyond = v;
                }
            }
            (_, FieldValue::Angle(v)) if v.is_finite() => {
                if let Region::Box { turned, .. } = &mut self.region {
                    if let Some(old) = slot(TURN, key, turned) {
                        *old = v;
                    }
                }
            }
            (SIZE, FieldValue::Length(v)) if v > 0.0 => self.size = v,
            (_, FieldValue::Length(v)) if v.is_finite() => {
                if let Some((old, positive)) = value_of(&mut self.region, key) {
                    if v > 0.0 || !positive {
                        *old = v;
                        self.placed = None;
                    }
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Region::Body { body, .. } = &mut self.region {
            if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
                *body = cx.build.home(*f);
                self.look_at_body(cx);
            }
            return Flow::Continue;
        }
        let source = cx.analysis.source.as_ref();
        let SelItem::Sub { feature, name } = item else {
            return Flow::Continue;
        };
        let solids = source.into_iter().flat_map(|s| s.solids());
        let found = solids
            .filter_map(|s| Some((s, s.resolve(name).ok()?)))
            .next();
        let Some((solid, sub)) = found else {
            return Flow::Continue;
        };
        if let Some(region) = placed_on(solid, sub, self.region, self.usual) {
            self.region = region;
            self.placed = Some(Pick::Sub(*feature, sub));
        }
        Flow::Continue
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            curves: self.lines(),
            ..Overlay::default()
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.region {
            _ if self.is_drawn() => Ok(()),
            Region::Body { .. } => Err("err_ana_region_no_body"),
            _ => Err("err_ana_region_flat"),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let what = LocalSize {
            region: Some(self.region),
            ..LocalSize::of(self.size)
        };
        let mut all = next.meshes.iter_mut().flat_map(|m| &mut m.local_sizes);
        if let Some(old) = all.find(|i| Some(i.id) == self.editing) {
            old.what = what;
        } else {
            let mesh = mesh_to_edit(&mut next, &cx.analysis)?;
            let (id, name) = next.name_new(what.base());
            let mesh = next.mesh_mut(mesh).ok_or(NO_ANALYSIS)?;
            mesh.local_sizes.push(Item {
                id,
                name,
                supports: Vec::new(),
                groups: Vec::new(),
                what,
                over_time: Vec::new(),
                rows: Vec::new(),
                varies: None,
            });
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
#[path = "analysis_region_tests.rs"]
mod tests;
