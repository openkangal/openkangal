// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which of two shapes whose faces coincide is seen (docs/design/renderer.md
//! §2, "Faces that coincide"): the one made later. A solid closed from a
//! surface, or a surface split from another one, lies on what it was made
//! from; their triangles differ, so that the depth alone would show spots of
//! both. Every shape gets a layer, and a layer is drawn a little further back
//! than the one before it: in the window and in the pictures of the agent
//! interface by the same numbers.

use crate::build::Shape;
use crate::doc::{Document, FeatureId};
use kangal_kernel::brep::BodyKind;
use std::collections::{HashMap, HashSet};

/// No shape is drawn further back than this layer: a wall seen edge-on must
/// not let through what lies close behind it.
pub const DEEPEST: u8 = 4;

/// How far a face of `layer` goes back, in pixels, where it falls away by
/// `falls` pixels over one across the view.
pub fn pixels_back(layer: u8, falls: f64) -> f64 {
    /// The most a slanted face counts for (`MOST_BACK` in `scene.wgsl`).
    const MOST: f64 = 3.0;
    0.5 * f64::from(layer) * (1.0 + falls.min(MOST))
}

/// The layer of each of the `shown` shapes, 0 in front. A shape lies behind
/// the shapes made from it; where neither was made from the other, a surface
/// lies behind a solid.
pub fn layers(doc: &Document, shown: &[&Shape]) -> Vec<u8> {
    let sheets: Vec<bool> = (shown.iter())
        .map(|s| s.solid.kind() == Some(BodyKind::Sheet))
        .collect();
    if !sheets.contains(&true) {
        return vec![0; shown.len()];
    }
    let made_from = Origins::new(doc, shown);
    let mut over: Vec<(usize, usize)> = Vec::new();
    for (later, shape) in shown.iter().enumerate() {
        for earlier in made_from.of(shape.feature) {
            // Two solids that share a face stand side by side.
            if earlier != later && (sheets[later] || sheets[earlier]) {
                over.push((later, earlier));
            }
        }
    }
    // A surface taken from a body that is then cut by it: each is made from
    // the other. The one that changed last is the later one.
    let all: HashSet<(usize, usize)> = over.iter().copied().collect();
    over.retain(|&(a, b)| !all.contains(&(b, a)) || made_from.last(a) > made_from.last(b));
    stacked(&sheets, &over)
}

/// The layers of shapes of which some are `sheets`, where `over` holds pairs
/// of a shape and one it is to be seen in front of.
fn stacked(sheets: &[bool], over: &[(usize, usize)]) -> Vec<u8> {
    let mut layers: Vec<u8> = sheets.iter().map(|&sheet| u8::from(sheet)).collect();
    // As often as there are layers: a longer row of shapes ends in the last.
    for _ in 0..DEEPEST {
        for &(front, behind) in over {
            layers[behind] = layers[behind].max((layers[front] + 1).min(DEEPEST));
        }
    }
    layers
}

/// What the shown shapes of a document were made from.
struct Origins<'a> {
    doc: &'a Document,
    /// Places in the list of features.
    place: HashMap<FeatureId, usize>,
    /// The body whose solid a feature changes.
    body: HashMap<FeatureId, FeatureId>,
    /// The features that change the solid of a body, in order.
    members: HashMap<FeatureId, Vec<FeatureId>>,
    /// Which shown shape is of a feature or a body.
    shown: HashMap<FeatureId, usize>,
    /// Where the last feature of each shown shape stands.
    last: Vec<usize>,
}

impl<'a> Origins<'a> {
    fn new(doc: &'a Document, shapes: &[&Shape]) -> Self {
        let mut place = HashMap::new();
        let mut body = HashMap::new();
        let mut members: HashMap<FeatureId, Vec<FeatureId>> = HashMap::new();
        let mut container = None;
        for (i, f) in doc.state.features.iter().enumerate() {
            place.insert(f.id, i);
            if f.kind.is_container() {
                container = doc.is_body(f.id).then_some(f.id);
            } else if let Some(of) = container.filter(|_| f.kind.is_solid_feature()) {
                body.insert(f.id, of);
                members.entry(of).or_default().push(f.id);
            }
        }
        let shown: HashMap<_, _> = (shapes.iter().enumerate())
            .map(|(i, s)| (s.feature, i))
            .collect();
        let last = (shapes.iter())
            .map(|s| {
                let own = members.get(&s.feature).and_then(|m| m.last());
                let last = own.unwrap_or(&s.feature);
                place.get(last).copied().unwrap_or(0)
            })
            .collect();
        Origins {
            doc,
            place,
            body,
            members,
            shown,
            last,
        }
    }

    fn last(&self, shape: usize) -> usize {
        self.last[shape]
    }

    /// The shown shapes `feature` was made from, directly or through hidden
    /// ones; what those were made from in turn is theirs to say.
    fn of(&self, feature: FeatureId) -> Vec<usize> {
        let mut out = Vec::new();
        let mut seen = HashSet::from([feature]);
        let mut todo = self.parents(feature);
        while let Some(id) = todo.pop() {
            let id = self.body.get(&id).copied().unwrap_or(id);
            if !seen.insert(id) {
                continue;
            }
            match self.shown.get(&id) {
                Some(&shape) => out.push(shape),
                None => todo.extend(self.parents(id)),
            }
        }
        out
    }

    /// What a feature refers to; of a body, what all its features do.
    fn parents(&self, id: FeatureId) -> Vec<FeatureId> {
        let own = [id];
        let of = self.members.get(&id).map_or(&own[..], Vec::as_slice);
        (of.iter())
            .filter_map(|id| self.doc.state.features.get(*self.place.get(id)?))
            .flat_map(|f| f.kind.depends_on())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_lies_behind_a_solid_and_a_source_behind_its_result() {
        // Nothing made from another: the surface goes behind.
        assert_eq!(stacked(&[false, true], &[]), [0, 1]);
        // A surface taken from a solid is seen on it.
        assert_eq!(stacked(&[false, true], &[(1, 0)]), [2, 1]);
        // Extruded, split, closed: the first lies behind all.
        assert_eq!(
            stacked(&[true, true, false], &[(1, 0), (2, 1)]),
            [2, 1, 0],
            "in whatever order the pairs come"
        );
        assert_eq!(stacked(&[true, true, false], &[(2, 1), (1, 0)]), [2, 1, 0]);
    }

    #[test]
    fn a_long_row_and_a_ring_end_in_the_last_layer() {
        let row: Vec<(usize, usize)> = (1..9).map(|i| (i, i - 1)).collect();
        let layers = stacked(&[true; 9], &row);
        assert_eq!(layers, [4, 4, 4, 4, 4, 4, 3, 2, 1]);
        let ring = stacked(&[true; 3], &[(0, 1), (1, 2), (2, 0)]);
        assert!(ring.iter().all(|&l| l <= DEEPEST));
    }

    #[test]
    fn each_layer_goes_further_back_also_where_a_face_is_slanted() {
        for falls in [0.0, 1.0, 50.0] {
            assert_eq!(pixels_back(0, falls), 0.0);
            for layer in 0..DEEPEST {
                let step = pixels_back(layer + 1, falls) - pixels_back(layer, falls);
                assert!((0.5..=2.0).contains(&step), "{step}");
            }
        }
    }
}
