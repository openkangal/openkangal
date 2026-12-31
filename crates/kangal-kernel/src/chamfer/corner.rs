// SPDX-License-Identifier: AGPL-3.0-or-later
//! The corner where three chamfers meet (docs/design/chamfer.md §3).

use super::*;

/// The corner tool at `v` where three chamfered straight edges between three
/// planes meet: beyond the plane through the corners of the chamfer lines on
/// the three faces.
pub(super) fn corner_tool(
    solid: &Solid,
    elems: &[Element],
    v: VertexId,
    convex: bool,
    reach: f64,
) -> Result<(Solid, Vec<ToolTag>), ChamferError> {
    let faces = solid.vertex_faces(v);
    let refuse = |what| ChamferError::UnsupportedVertex {
        vertex: v,
        faces: faces.clone(),
        what,
    };
    let at: Vec<&Element> = elems
        .iter()
        .filter(|el| {
            let e = &solid.edges[el.edge];
            e.start == v || e.end == v
        })
        .collect();
    // The chamfer plane of every element: through its chamfer line.
    let mut chamfer_planes = Vec::new();
    for el in &at {
        let Path::Line { p0, t, .. } = el.path else {
            return Err(refuse("corners of chamfered arcs are not supported"));
        };
        let ([a, b, apex], _) = section(solid, el, p0, t, reach)?;
        chamfer_planes.push((el.faces, side_plane(a, b, t, apex)));
    }
    let mut corners = Vec::new();
    let mut bounds = Vec::new();
    let mut min = f64::INFINITY;
    let mut max = 0.0f64;
    for el in &at {
        min = min.min(el.lengths[0].min(el.lengths[1]));
        max = max.max(el.lengths[0].max(el.lengths[1]));
    }
    let s = if convex { 1.0 } else { -1.0 };
    for &f in &faces {
        let plane = solid.faces[f]
            .plane()
            .ok_or_else(|| refuse("a face at the corner is not planar"))?;
        let two: Vec<HalfSpace> = chamfer_planes
            .iter()
            .filter(|(fs, _)| fs.contains(&f))
            .map(|(_, h)| *h)
            .collect();
        if two.len() != 2 {
            return Err(refuse(
                "a face at the corner is not next to two chamfered edges",
            ));
        }
        let n = plane.normal();
        let p = three_planes(
            [plane.origin, two[0].n * two[0].d, two[1].n * two[1].d],
            [n, two[0].n, two[1].n],
        )
        .ok_or_else(|| refuse("the chamfer lines on a face are parallel"))?;
        corners.push(p);
        bounds.push(HalfSpace {
            n: n * s,
            d: s * n.dot(plane.origin) + 0.5 * reach * min,
        });
    }
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    if normal.length() <= tol::LINEAR * max {
        return Err(refuse("the corner face would be degenerate"));
    }
    let p = solid.vertices[v];
    let normal = normal.normalize();
    let normal = if normal.dot(p - corners[0]) > 0.0 {
        -normal
    } else {
        normal
    };
    let mut planes = vec![HalfSpace::through(corners[0], normal)];
    planes.extend(bounds);
    let (s, idx) = convex_polyhedron(&planes, p, 10.0 * max)
        .ok_or_else(|| refuse("the corner tool could not be built"))?;
    let tags = idx
        .iter()
        .map(|&i| {
            if i == 0 {
                ToolTag::Corner(v)
            } else {
                ToolTag::Aux
            }
        })
        .collect();
    Ok((s, tags))
}
