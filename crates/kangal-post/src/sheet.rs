// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles that lie in elements: a cut, a skin, a surface of equal value.
//! Each corner knows its place in its element, so any field can be read on it.

use std::collections::{BTreeMap, HashMap};

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::element::sub_triangles;
use crate::error::PostError;
use crate::field::{Location, ResultField};
use crate::measure::Measure;
use crate::model::Model;
use crate::spots;

/// What a corner sits on: a node or another spot (twice the same number) or the line between
/// two nodes. It is the same in every element that meets there.
pub(crate) type Key = (u32, u32);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    pub key: Key,
    pub natural: DVec3,
    pub point: DVec3,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SheetTriangle {
    pub element: u32,
    pub corners: [Corner; 3],
}

/// Triangles in elements, all turned to the same side.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub(crate) triangles: Vec<SheetTriangle>,
}

/// Plain triangles with values at the points, ready to be shown. Points are
/// shared between triangles where the value is the same on both sides.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub points: Vec<DVec3>,
    /// One value per point; empty without a field.
    pub values: Vec<f64>,
    pub triangles: Vec<[u32; 3]>,
    /// The element of each triangle.
    pub elements: Vec<u32>,
}

impl Sheet {
    /// The given element faces, parabolic ones as four triangles each, those
    /// with four sides as four or eight about their middle.
    pub fn of_faces(model: &Model, faces: &[(u32, u8)]) -> Result<Sheet, PostError> {
        let faces = model.check_faces(faces)?;
        let triangles = faces
            .iter()
            .flat_map(|&(element, face)| {
                let nodes = model.element(element);
                sub_triangles(nodes.len(), face as usize)
                    .into_iter()
                    .map(move |t| SheetTriangle {
                        element,
                        corners: t.map(|i| node_corner(model, element, i)),
                    })
            })
            .collect();
        Ok(Sheet { triangles })
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// The element each triangle lies in.
    pub fn elements(&self) -> impl Iterator<Item = u32> + '_ {
        self.triangles.iter().map(|t| t.element)
    }

    /// Sum of the areas of the triangles.
    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| t.area_vector().length())
            .sum()
    }

    /// The triangles without values.
    pub fn plain(&self) -> Patch {
        self.weld(false, None)
    }

    /// The triangles with a value of the field at each point.
    pub fn paint(
        &self,
        model: &Model,
        field: &ResultField,
        measure: impl Into<Measure>,
    ) -> Result<Patch, PostError> {
        let measure = measure.into();
        measure.check(model, field)?;
        model.check_elements(self.triangles.iter().map(|t| t.element))?;
        let read = |element: u32, c: &Corner| measure.at(model, field, element, c.natural, c.point);
        Ok(self.weld(field.location() != Location::Node, Some(&read)))
    }

    fn weld(&self, per_element: bool, read: Option<&dyn Fn(u32, &Corner) -> f64>) -> Patch {
        let mut patch = Patch::default();
        let mut known: HashMap<(u32, Key), u32> = HashMap::new();
        for t in &self.triangles {
            let owner = if per_element { t.element } else { u32::MAX };
            let ids = t.corners.each_ref().map(|c| {
                *known.entry((owner, c.key)).or_insert_with(|| {
                    patch.points.push(c.point);
                    patch.values.extend(read.map(|read| read(t.element, c)));
                    patch.points.len() as u32 - 1
                })
            });
            patch.triangles.push(ids);
            patch.elements.push(t.element);
        }
        patch
    }

    /// The border of the triangles as closed loops, the first point not
    /// repeated. The sheet lies left of each loop seen from its front.
    pub fn outline(&self) -> Vec<Vec<DVec3>> {
        let mut points = BTreeMap::new();
        // Sides walked once more in the rising direction than back.
        let mut sides: BTreeMap<(Key, Key), i32> = BTreeMap::new();
        for t in &self.triangles {
            for i in 0..3 {
                let (a, b) = (t.corners[i], t.corners[(i + 1) % 3]);
                points.insert(a.key, a.point);
                if a.key < b.key {
                    *sides.entry((a.key, b.key)).or_default() += 1;
                } else {
                    *sides.entry((b.key, a.key)).or_default() -= 1;
                }
            }
        }
        let mut next: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
        for ((a, b), count) in sides {
            let (from, to) = if count > 0 { (a, b) } else { (b, a) };
            for _ in 0..count.unsigned_abs() {
                next.entry(from).or_default().push(to);
            }
        }
        let mut loops = Vec::new();
        while let Some((&start, _)) = next.first_key_value() {
            let mut border = Vec::new();
            let mut at = start;
            // As many sides leave a corner as arrive, so the walk comes back.
            while let Some(ways) = next.get_mut(&at) {
                border.push(points[&at]);
                let to = ways.pop();
                if ways.is_empty() {
                    next.remove(&at);
                }
                match to {
                    Some(to) if to != start => at = to,
                    _ => break,
                }
            }
            if border.len() > 2 {
                loops.push(border);
            }
        }
        loops
    }
}

impl SheetTriangle {
    /// Area times the normal.
    pub fn area_vector(&self) -> DVec3 {
        let [a, b, c] = self.corners.map(|c| c.point);
        0.5 * (b - a).cross(c - a)
    }
}

/// The corner at spot `i` of an element: a node, or one of those after them.
pub(crate) fn node_corner(model: &Model, element: u32, i: usize) -> Corner {
    let nodes = model.element(element);
    let spot = model.spots_of(element)[i];
    let natural = spots::natural(nodes.len(), i);
    Corner {
        key: (spot, spot),
        natural,
        point: match nodes.get(i) {
            Some(node) => model.node(*node),
            None => model.position(element, natural),
        },
    }
}
