// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts a drill would go through, in the order it meets them.

use super::shape::{reach, turned, BEYOND};
use crate::build::Shape;
use crate::product::ComponentId;
use glam::DVec3;
use kangal_kernel::boolean::{intersect, BooleanResult};
use kangal_kernel::geom::Mesh;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::tess::preview_mesh;
use kangal_kernel::transform::Transform;
use std::f64::consts::PI;

/// A part as the product has it, without the product's own cuts.
#[derive(Clone, Debug)]
pub struct PartHere {
    /// `product::part_id` of the view.
    pub part: u64,
    /// As in [`super::CutTarget::path`].
    pub path: Vec<ComponentId>,
    /// `Pump.1\Flange.2`.
    pub name: String,
    /// The permanent id of its document.
    pub document: String,
    pub at: Transform,
    pub hidden: bool,
    pub shapes: Vec<Shape>,
}

/// A part in the way of the drill.
#[derive(Clone, Debug, PartialEq)]
pub struct Met {
    /// Which of the parts asked about.
    pub index: usize,
    /// From where to where it is drilled, from the point the hole begins at.
    pub span: [f64; 2],
    /// How much of the drill's way between them is material, 0 to 1: little
    /// means that the rim only grazes the part.
    pub filled: f64,
}

/// What a drill of `diameter` from `p` along `d` meets of `parts`.
pub fn met_by(parts: &[PartHere], p: DVec3, d: DVec3, diameter: f64) -> Vec<Met> {
    let r = 0.5 * diameter;
    let mut out = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let back = part.at.inverse();
        let (q, e) = (back.point(p), back.vector(d).normalize());
        let mut found: Option<([f64; 2], f64)> = None;
        for shape in &part.shapes {
            let Some((span, volume)) = plug(shape, q, e, r) else {
                continue;
            };
            found = Some(match found {
                None => (span, volume),
                Some((s, v)) => ([s[0].min(span[0]), s[1].max(span[1])], v + volume),
            });
        }
        if let Some((span, volume)) = found {
            let way = (span[1] - span[0]).max(1e-9);
            out.push(Met {
                index,
                span,
                filled: volume / (PI * r * r * way),
            });
        }
    }
    out.sort_by(|a, b| a.span[0].total_cmp(&b.span[0]));
    out
}

/// What the drill takes out of `shape`: from where to where, and how much.
fn plug(shape: &Shape, p: DVec3, d: DVec3, r: f64) -> Option<([f64; 2], f64)> {
    if shape.solid.faces.is_empty() || !near(shape, p, d, r) {
        return None;
    }
    let [_, last] = reach(&shape.solid, p, d)?;
    if last <= 0.0 {
        return None;
    }
    let end = last + BEYOND;
    let line = [(0.0, 0.0), (r, 0.0), (r, end), (0.0, end)];
    let (drill, _) = turned(p, d, &line).ok()?;
    match intersect(&shape.solid, &drill).ok()? {
        BooleanResult::Empty => None,
        BooleanResult::Solid { solid, .. } => {
            Some((reach(&solid, p, d)?, solid_properties(&solid)?.volume))
        }
    }
}

/// Does the drill come near the ball around the part?
fn near(shape: &Shape, p: DVec3, d: DVec3, r: f64) -> bool {
    shape.mesh.bounds().is_none_or(|(lo, hi)| {
        let (middle, half) = (0.5 * (lo + hi), 0.5 * (hi - lo).length());
        (middle - p).reject_from_normalized(d).length() <= 1.05 * half + r
    })
}

/// The drill as it is shown: from `p` along `d` to `end`, with a head to
/// `head[1]` below `from`.
pub fn tool_mesh(
    p: DVec3,
    d: DVec3,
    r: f64,
    [from, end]: [f64; 2],
    head: Option<[f64; 2]>,
) -> Mesh {
    let mut line = vec![(0.0, from)];
    match head.filter(|h| from + h[1] < end) {
        Some([wide, deep]) => {
            let (w, floor) = (0.5 * wide, from + deep);
            line.extend([(w, from), (w, floor), (r, floor)]);
        }
        None => line.push((r, from)),
    }
    line.extend([(r, end), (0.0, end)]);
    turned(p, d, &line).map_or(Mesh::default(), |(solid, _)| preview_mesh(&solid))
}
