// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known of the bars of a Frame feature (docs/design/frame.md, "In the frame
//! study"): each from node to node, and which meet at a node. No connection has to be
//! made for them.

use crate::analysis_source::Source;
use crate::build::Shape;
use crate::doc::FeatureId;
use crate::engines::BodyOf;
use kangal_analysis::thin::bars::BarShape;
use kangal_analysis::thin::Weld;

/// The bar in `body` from node to node.
pub(super) fn bar(source: &Source, body: FeatureId) -> Option<&Shape> {
    let mut all = source.frames.iter().flat_map(|f| &f.bars);
    all.find(|b| b.feature == body)
}

/// The nodes as joints of those of `bodies` that meet there.
pub(super) fn joints(source: &Source, bodies: &[BodyOf], shapes: &[BarShape]) -> Vec<Weld> {
    let mut out = Vec::new();
    for frame in &source.frames {
        for joint in &frame.joints {
            let place = |k: usize| {
                let mut all = bodies.iter();
                all.position(|b| b.solid.feature == joint.bars[k])
            };
            let (Some(one), Some(two)) = (place(0), place(1)) else {
                continue;
            };
            let faces = [one, two].into_iter().zip(joint.ends).map(|(n, ends)| {
                let shape = &shapes[n];
                let far = shape.ends.map(|p| p.distance(joint.at));
                match ends {
                    true => shape.end_faces[usize::from(far[1] < far[0])].clone(),
                    false => Vec::new(),
                }
            });
            let faces: Vec<Vec<usize>> = faces.collect();
            let Ok(faces) = <[Vec<usize>; 2]>::try_from(faces) else {
                continue;
            };
            out.push(Weld {
                name: frame.name.clone(),
                bodies: [one, two],
                faces,
                gap: 0.0,
            });
        }
    }
    out
}
