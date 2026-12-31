// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a section is to a beam, from the flat end of a solid or from a cut.

use super::cut::{axes, Slice};
use crate::AnalysisError;
use glam::{DVec2, DVec3};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Plane;
use kangal_geom::prism::{checked, FaceTag};
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_geom::tess::tessellate;
use kangal_shell::{meshed_section, Section};
use kangal_volmesh::{surface_mesh_of, MeshOptions};

/// Elements along the size of a section.
const FINE: f64 = 24.0;
/// A corner of a cut that is nearer to the line between its neighbours than this part
/// of the section only comes from cutting curved faces into triangles.
const FLAT: f64 = 2.5e-4;

/// The section on `faces` at the end of a solid, seen along the bar, `d`, into the
/// solid, and its middle. `long`: the solid along `d`.
pub(super) fn on_faces(
    solid: &Solid,
    faces: &[FaceId],
    [d, up]: [DVec3; 2],
    long: f64,
    stopped: fn() -> bool,
) -> Result<(Section, DVec3), AnalysisError> {
    let [y, up] = axes(d, up);
    let (mut least, mut most) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let skin = tessellate(solid);
    let own = skin
        .tris
        .iter()
        .filter(|t| faces.contains(&(t.face as usize)));
    for p in own.flat_map(|t| t.p) {
        for (k, axis) in [y, up].into_iter().enumerate() {
            least[k] = least[k].min(p.dot(axis));
            most[k] = most[k].max(p.dot(axis));
        }
    }
    let size = (most[0] - least[0]).hypot(most[1] - least[1]);
    let mut mesh = MeshOptions::new((size / FINE).max(long / 20.0));
    mesh.local_sizes = faces.iter().map(|f| (*f, size / FINE)).collect();
    mesh.stop = Some(stopped);
    let net = surface_mesh_of(solid, &mesh, &|f| faces.contains(&f)).map_err(|e| match e {
        kangal_volmesh::MeshError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Mesh(e),
    })?;
    // The end is seen from outside, against the way of the bar.
    // The points of the triangles come first, those of the other edges after
    // them; the section must not hold points that nothing carries.
    let used = net.triangles.iter().flatten().max();
    let used = used.map_or(0, |p| *p as usize + 1);
    let flat: Vec<[f64; 2]> = (net.points[..used].iter())
        .map(|p| [p.dot(y), p.dot(up)])
        .collect();
    let turned: Vec<[u32; 3]> = net.triangles.iter().map(|[a, b, c]| [*a, *c, *b]).collect();
    let section = meshed_section(&flat, &turned).map_err(|_| {
        AnalysisError::Condition("its section at one end is not in one piece".into())
    })?;
    let mut middle = [0.0; 2];
    let mut whole = 0.0;
    for t in &turned {
        let [a, b, c] = t.map(|p| flat[p as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        whole += area;
        (0..2).for_each(|k| middle[k] += area * (a[k] + b[k] + c[k]) / 3.0);
    }
    Ok((section, y * (middle[0] / whole) + up * (middle[1] / whole)))
}

/// An outline without the corners that only come from triangles.
fn cleaned(line: &[DVec2], size: f64) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(line.len());
    for (n, p) in line.iter().enumerate() {
        let next = line[(n + 1) % line.len()];
        let far = out.last().is_none_or(|last| {
            let way = next - *last;
            let off = way.perp_dot(*p - *last).abs();
            off > FLAT * size * way.length() || (*p - *last).dot(way) < 0.0
        });
        if far {
            out.push(*p);
        }
    }
    out
}

/// The section of a cut, in the axes it was cut in.
pub(super) fn of_slice(slice: &Slice, stopped: fn() -> bool) -> Result<Section, AnalysisError> {
    let size = slice.area.sqrt();
    let mut curves = Vec::new();
    for line in &slice.lines {
        let own = cleaned(line, size);
        let next = own.iter().cycle().skip(1);
        curves.extend(
            own.iter()
                .zip(next)
                .map(|(a, b)| Curve2::Line { a: *a, b: *b }),
        );
    }
    let areas = regions(&find_loops(&curves, 1e-9 * size));
    let (solid, tags) = checked(&Plane::XY, &areas, 0.0, size, DVec3::Z)
        .map_err(|e| AnalysisError::Condition(format!("a cut across it is no section: {e}")))?;
    let tags = tags.iter().enumerate();
    let end: Vec<FaceId> = tags
        .filter(|(_, tag)| matches!(tag, FaceTag::StartCap { .. }))
        .map(|(face, _)| face)
        .collect();
    // With `y` up, `up × along` is `x`.
    Ok(on_faces(&solid, &end, [DVec3::Z, DVec3::Y], size, stopped)?.0)
}
