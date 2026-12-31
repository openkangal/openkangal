// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline of a flat face or of a sketch, true size, for a cutting
//! machine (docs/design/drawn-files.md).

use crate::build::{self, Build};
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, SubName, SubRef};
use crate::projection::edge_on_plane;
use crate::sketch::{Sketch, SketchEntity, Support};
use glam::DVec2;
use kangal_exchange::export::dxf::{Layer, Outline};
use kangal_exchange::import::drawn::scaled;
use kangal_kernel::profile::{contains, find_loops, Loop};

/// Ends closer than this are one corner, mm.
const TOL: f64 = 1.0e-6;

/// One border of a planar face, in the axes a sketch on it would have.
pub struct Border {
    pub curves: Vec<SketchEntity>,
    /// How high above the face the face behind each curve reaches, mm.
    pub high: Vec<f64>,
    /// The one round all others.
    pub outer: bool,
}

/// The borders of the planar face `face`, seen from outside the body.
pub fn borders(
    doc: &Document,
    built: &Build,
    face: &FaceName,
) -> Result<Vec<Border>, &'static str> {
    let plane = build::support_plane(doc, built, &Support::Face(*face))
        .map_err(|_| "err_outline_not_flat")?;
    let body = built.shape(face.feature).ok_or("err_outline_none")?;
    let SubRef::Face(f) = body.resolve(&SubName::Face(*face))? else {
        return Err("err_outline_none");
    };
    let normal = plane.normal();
    let above = |edge: usize| {
        let uses = |i: &usize| {
            let mut own = body.solid.faces[*i].loops.iter().flatten();
            *i != f && own.any(|c| c.edge == edge)
        };
        let behind: Vec<usize> = (0..body.solid.faces.len()).filter(uses).collect();
        let found = kangal_kernel::extents::faces_along(&body.solid, &behind, &[normal]);
        let found = found.filter(|_| !behind.is_empty());
        found.map_or(0.0, |(spans, _)| spans[0][1] - plane.origin.dot(normal))
    };
    let mut loops: Vec<Border> = Vec::new();
    for l in &body.solid.faces[f].loops {
        let mut own = Border {
            curves: Vec::new(),
            high: Vec::new(),
            outer: false,
        };
        for c in l {
            // A seam is where a round face meets itself, not an edge.
            if body.solid.edges[c.edge].seam {
                continue;
            }
            let curve = edge_on_plane(&plane, &body.solid, c.edge);
            own.curves.push(curve.map_err(|_| "err_outline_curve")?);
            own.high.push(above(c.edge));
        }
        loops.push(own);
    }
    let span = |l: &Border| {
        let curves = l.curves.iter().map(|c| (Layer::Outline, c.clone()));
        let curves = curves.collect();
        let [lo, hi] = Outline { curves }.corners();
        (hi - lo).length()
    };
    let outer = (0..loops.len()).max_by(|a, b| span(&loops[*a]).total_cmp(&span(&loops[*b])));
    if let Some(i) = outer {
        loops[i].outer = true;
    }
    Ok(loops)
}

/// The outline of the planar face `face`, seen from outside the body, in the
/// axes a sketch on it would have.
pub fn of_face(doc: &Document, built: &Build, face: &FaceName) -> Result<Outline, &'static str> {
    let mut out = Outline::default();
    for l in borders(doc, built, face)? {
        let layer = if l.outer {
            Layer::Outline
        } else {
            Layer::Holes
        };
        out.curves.extend(l.curves.into_iter().map(|c| (layer, c)));
    }
    if out.curves.is_empty() {
        return Err("err_outline_none");
    }
    Ok(out)
}

/// The outline of sketch `id`; with `help` its construction lines too.
pub fn of_sketch(doc: &Document, id: FeatureId, help: bool) -> Result<Outline, &'static str> {
    of_elements(doc.sketch(id).ok_or("err_outline_none")?, help)
}

fn of_elements(sketch: &Sketch, help: bool) -> Result<Outline, &'static str> {
    let own: Vec<SketchEntity> = sketch
        .profile_elements()
        .into_iter()
        .map(|e| e.curve.clone())
        .collect();
    let loops = find_loops(&own, TOL);
    let outlines: Vec<Vec<DVec2>> = loops.iter().map(Loop::outline).collect();
    // A loop in one other is an opening, one in an opening an island.
    let depth = |i: usize| {
        let inside = |j: &usize| *j != i && contains(&outlines[*j], outlines[i][0]);
        (0..loops.len()).filter(inside).count()
    };
    let mut layers = vec![Layer::Open; own.len()];
    for (i, l) in loops.iter().enumerate() {
        let layer = if depth(i) % 2 == 0 {
            Layer::Outline
        } else {
            Layer::Holes
        };
        for k in &l.src {
            layers[*k] = layer;
        }
    }
    let mut curves: Vec<(Layer, SketchEntity)> = layers.into_iter().zip(own).collect();
    if help {
        let more = sketch
            .elements
            .iter()
            .filter(|e| e.role != crate::sketch::ElementRole::Standard && !e.infinite);
        curves.extend(more.map(|e| (Layer::Help, e.curve.clone())));
    }
    if curves.is_empty() {
        return Err("err_outline_none");
    }
    Ok(Outline { curves })
}

/// `outline` with the lower left corner of its box at the origin.
pub fn at_corner(outline: &Outline) -> Outline {
    let [lo, _] = outline.corners();
    let moved = outline.curves.iter();
    Outline {
        curves: moved.map(|(l, c)| (*l, scaled(c, 1.0, -lo))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openings_islands_and_loose_lines_go_to_their_layers() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let circle = |r: f64| SketchEntity::Circle {
            center: DVec2::new(50.0, 40.0),
            radius: r,
        };
        for r in [30.0, 20.0, 10.0] {
            s.add(circle(r));
        }
        s.add(SketchEntity::Line {
            a: DVec2::new(0.0, 0.0),
            b: DVec2::new(5.0, 0.0),
        });
        let help = s.add(circle(5.0));
        s.set_role(help, crate::sketch::ElementRole::Construction);
        let layers = |help| -> Vec<Layer> {
            let out = of_elements(&s, help).unwrap();
            out.curves.iter().map(|c| c.0).collect()
        };
        use Layer::*;
        assert_eq!(layers(false), [Outline, Holes, Outline, Open]);
        assert_eq!(layers(true), [Outline, Holes, Outline, Open, Help]);
        let moved = at_corner(&of_elements(&s, false).unwrap());
        assert_eq!(moved.corners()[0], DVec2::ZERO);
    }
}
