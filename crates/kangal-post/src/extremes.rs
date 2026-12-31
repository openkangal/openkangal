// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest and lowest values with their places, kept apart from each
//! other.

use std::collections::BTreeSet;

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::{Location, ResultField};
use crate::measure::Measure;
use crate::model::Model;

/// How many extremes, how far apart, and what is not looked at.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtremeOptions {
    /// How many of each.
    pub count: usize,
    /// Least distance between two of the same list.
    pub distance: f64,
    /// Elements left out, with all their nodes.
    pub without_elements: Vec<u32>,
    /// Element faces left out, with their nodes: a clamped face, where the
    /// stress grows without end as elements shrink.
    pub without_faces: Vec<(u32, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Extreme {
    pub value: f64,
    pub point: DVec3,
    /// The node, unless the field has one value per element.
    pub node: Option<u32>,
    /// The element, unless the field has one value per node.
    pub element: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Extremes {
    /// Largest first.
    pub highest: Vec<Extreme>,
    /// Smallest first.
    pub lowest: Vec<Extreme>,
}

/// Looks at the places where the field has values: nodes, or element centres.
/// Lists are shorter than asked when nothing further is left.
pub fn extremes(
    model: &Model,
    field: &ResultField,
    measure: impl Into<Measure>,
    options: &ExtremeOptions,
) -> Result<Extremes, PostError> {
    let values = measure.into().values(model, field)?;
    if options.distance.is_nan() || options.distance < 0.0 {
        return Err(PostError::Input(
            "The distance between extremes is negative",
        ));
    }
    let elements = model.element_count() as u32;
    let mut no_element: BTreeSet<u32> = options.without_elements.iter().copied().collect();
    if no_element.last().is_some_and(|&e| e >= elements) {
        return Err(PostError::Input("An element left out is not on the mesh"));
    }
    let mut no_node: BTreeSet<u32> = no_element
        .iter()
        .flat_map(|&e| model.element(e).iter().copied())
        .collect();
    if !options.without_faces.is_empty() {
        for (e, f) in model.check_faces(&options.without_faces)? {
            let nodes = model.element(e);
            let face = crate::element::kind(nodes.len()).face_nodes(f as usize);
            no_node.extend(face.into_iter().map(|i| nodes[i]));
            no_element.insert(e);
        }
    }
    if field.location() == Location::Node {
        // A node of no element has no result.
        let used: BTreeSet<u32> = (0..elements)
            .flat_map(|e| model.element(e).iter().copied())
            .collect();
        no_node.extend((0..model.node_count() as u32).filter(|n| !used.contains(n)));
    }

    let mut found: Vec<Extreme> = Vec::new();
    for (i, value) in values.into_iter().enumerate() {
        let element = field.entry_element(model, i);
        let node = match field.location() {
            Location::Node => Some(i as u32),
            Location::Element => None,
            Location::ElementNode => Some(field.entry_node(model, i)),
        };
        let left_out = match (node, element) {
            (Some(node), _) => no_node.contains(&node),
            (None, element) => element.is_some_and(|e| no_element.contains(&e)),
        };
        if !left_out {
            found.push(Extreme {
                value,
                point: field.entry_point(model, i),
                node,
                element,
            });
        }
    }
    if found.is_empty() {
        return Err(PostError::Input("Everything is left out"));
    }
    // Stable sorting keeps the lowest number first among equal values.
    found.sort_by(|a, b| a.value.total_cmp(&b.value));
    let lowest = apart(&found, options);
    found.sort_by(|a, b| b.value.total_cmp(&a.value));
    let highest = apart(&found, options);
    Ok(Extremes { highest, lowest })
}

/// The first ones that keep the distance to those before them. A node counts
/// once even without a distance.
fn apart(sorted: &[Extreme], options: &ExtremeOptions) -> Vec<Extreme> {
    let mut kept: Vec<Extreme> = Vec::new();
    for e in sorted {
        if kept.len() == options.count {
            break;
        }
        let free = kept.iter().all(|k| {
            k.point.distance(e.point) >= options.distance && (e.node.is_none() || k.node != e.node)
        });
        if free {
            kept.push(*e);
        }
    }
    kept
}
