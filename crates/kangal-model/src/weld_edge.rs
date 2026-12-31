// SPDX-License-Identifier: AGPL-3.0-or-later
//! The narrow side of a plate bevelled for a butt weld (docs/design/welds.md,
//! "The prepared edge"): the chamfer that does it, worked out from the
//! thickness of the plate. Straight edges only.

use crate::body::{Body, Failure};
use crate::doc::{Chamfer, ChamferMode, ChamferObject, Propagation};
use crate::naming::FaceName;
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;

/// Steeper bevels leave no plate behind them, rad.
const MOST: f64 = 80.0 * std::f64::consts::PI / 180.0;
/// Lengths and cosines nearer than this are one.
const NEAR: f64 = 1e-6;

/// What the person told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub face: Option<FaceName>,
    pub both: bool,
    /// From the side that is not proposed.
    pub other: bool,
    /// Of this plate, from the straight cut, rad.
    pub angle: f64,
    pub land: f64,
}

/// The chamfer, and what it was worked out from.
#[derive(Clone, Debug, PartialEq)]
pub struct Bevel {
    pub chamfer: Chamfer,
    /// Of the plate, mm.
    pub thick: f64,
    /// Of one bevel, along the thickness, mm.
    pub deep: f64,
}

/// The two long edges of the narrow face `f` and how far they are apart: the
/// thickness of the plate. With each whether the face uses it in its own
/// direction.
fn long_edges(body: &Body, f: usize) -> Result<([(usize, bool); 2], f64), &'static str> {
    let solid = &body.solid;
    let face = &solid.faces[f];
    if !matches!(face.surface, Surface::Plane(_)) {
        return Err("err_weld_edge_flat");
    }
    let mut lines = Vec::new();
    for ce in face.loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        if matches!(e.curve, Curve::Line(_)) {
            let (a, b) = (e.eval(e.t0), e.eval(e.t1));
            lines.push((ce.edge, !ce.reversed, a, b - a));
        }
    }
    lines.sort_by(|a, b| b.3.length().total_cmp(&a.3.length()));
    let [one, two, ..] = lines[..] else {
        return Err("err_weld_edge_narrow");
    };
    let along = one.3.normalize_or_zero();
    let thick = (two.2 - one.2).reject_from_normalized(along).length();
    // As long as wide it is not said which way the plate lies.
    let narrow = thick > NEAR && thick < one.3.length().min(two.3.length()) - NEAR;
    if along.cross(two.3.normalize_or_zero()).length() > NEAR || !narrow {
        return Err("err_weld_edge_narrow");
    }
    // The faces of the plate stand square on its side.
    let own = face.normal(face.surface.project(one.2));
    for (edge, _, at, way) in [one, two] {
        let middle = at + 0.5 * way;
        let uses = |k: &usize| {
            let loops = solid.faces[*k].loops.iter().flatten();
            *k != f && loops.into_iter().any(|c| c.edge == edge)
        };
        let next = (0..solid.faces.len()).find(uses);
        let next = &solid.faces[next.ok_or("err_weld_edge_square")?];
        // The face of a plate is wider than its side.
        let mut corners = next.loops.iter().flatten().flat_map(|c| {
            let e = &solid.edges[c.edge];
            [e.eval(e.t0), e.eval(e.t1)]
        });
        if !corners.any(|p| (p - at).reject_from_normalized(along).length() > thick + NEAR) {
            return Err("err_weld_edge_narrow");
        }
        if next.normal(next.surface.project(middle)).dot(own).abs() > NEAR {
            return Err("err_weld_edge_square");
        }
    }
    let higher = |v: glam::DVec3| v.dot(glam::DVec3::new(1e-6, 1e-3, 1.0));
    let mut pair = [one, two];
    // The one further up is proposed, so that it does not hang on their order.
    pair.sort_by(|a, b| higher(b.2 + 0.5 * b.3).total_cmp(&higher(a.2 + 0.5 * a.3)));
    Ok((pair.map(|l| (l.0, l.1)), thick))
}

/// The chamfer that bevels the side as `asked`.
pub fn worked(body: &Body, asked: &Asked) -> Result<Bevel, Failure> {
    let face = asked.face.ok_or("err_weld_edge_none")?;
    let (edges, thick) = long_edges(body, body.resolve_face(&face)?)?;
    let deep = (thick - asked.land) / if asked.both { 2.0 } else { 1.0 };
    let sound = asked.land >= 0.0 && asked.angle > 0.0 && asked.angle <= MOST;
    if !sound || deep <= NEAR {
        return Err("err_weld_edge_value".into());
    }
    let taken = match (asked.both, asked.other) {
        (true, _) => &edges[..],
        (false, false) => &edges[..1],
        (false, true) => &edges[1..],
    };
    let mut chamfer = Chamfer {
        mode: ChamferMode::TwoLengths,
        length1: deep,
        length2: deep * asked.angle.tan(),
        propagation: Propagation::Minimal,
        ..Chamfer::new(Vec::new())
    };
    for (edge, own) in taken {
        let object = ChamferObject::from_sub(&body.edge_name(*edge));
        let object = object.ok_or("err_weld_edge_narrow")?;
        // Length 1 lies on the face that uses the edge in its own direction;
        // the depth belongs on the side.
        if !own {
            chamfer.flipped.push(object.clone());
        }
        chamfer.objects.push(object);
    }
    Ok(Bevel {
        chamfer,
        thick,
        deep,
    })
}
