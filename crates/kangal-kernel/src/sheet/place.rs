// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a wall on edge starts, how its ends lean and where it stops
//! (docs/design/sheetmetal-walls.md): the bend's place in words, slanted
//! ends, up to a plane, and the turn that brings a wall parallel or square to a
//! plane.

use super::*;

/// What lies at the picked edge. The clearance and an inverted material side
/// are added to it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BendStart {
    /// The outer mould line, where the outer faces of both walls meet.
    #[default]
    Mould,
    /// The bend: the support keeps its length.
    Bend,
    /// The outermost point of the bend and the wall: the same as `Mould` up to
    /// 90 degrees, less far out above.
    Outermost,
    /// The bend starts this far inside the edge, or outside it below 0.
    Back(f64),
}

impl BendStart {
    /// How far the bend's tangent line lies inside the edge; `outer` is the
    /// outer radius of the bend.
    pub(super) fn back(self, setback: f64, outer: f64, angle: f64) -> f64 {
        match self {
            BendStart::Mould => setback,
            BendStart::Bend => 0.0,
            BendStart::Outermost if angle > PI / 2.0 => outer,
            BendStart::Outermost => setback,
            BendStart::Back(d) => d,
        }
    }
}

/// The plane a wall goes up to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Until {
    pub point: DVec3,
    /// Either way round.
    pub normal: DVec3,
    /// How far before the plane the wall stops, square to it, mm; below 0 it
    /// goes past.
    pub offset: f64,
}

/// The ends of a wall lean no more than this.
const LEAN_MOST: f64 = 85.0 * PI / 180.0;

impl WallOnEdgeSpec {
    pub(super) fn validate_shape(&self) -> Result<(), SheetError> {
        if self.ends.iter().any(|a| a.is_nan() || a.abs() > LEAN_MOST) {
            return Err(SheetError::BadValue(
                "the ends of a wall lean by at most 85 degrees",
            ));
        }
        if let BendStart::Back(d) = self.start {
            if !d.is_finite() {
                return Err(SheetError::BadValue("the bend's place is not finite"));
            }
        }
        match self.until {
            Some(u) if !(u.offset.is_finite() && u.point.is_finite()) => {
                Err(SheetError::BadValue("the offset is not finite"))
            }
            Some(u) if u.normal.try_normalize().is_none() => {
                Err(SheetError::BadValue("the plane has no direction"))
            }
            _ => Ok(()),
        }
    }
}

/// The corners of a new wall in its own plane, whose x runs away from the bend
/// and whose y runs along the edge: `straight` high or up to a plane, the ends
/// leaning as the spec says. `heights` are those of its two faces.
pub(super) fn outline(
    spec: &WallOnEdgeSpec,
    plane: &Plane,
    heights: [f64; 2],
    straight: f64,
    len: f64,
) -> Result<Vec<DVec2>, SheetError> {
    let misfit = |what| SheetError::DoesNotFit {
        edge: spec.edge,
        what,
    };
    // The top edge: x = high - slope y.
    let (high, slope) = match spec.until {
        None => (straight, 0.0),
        Some(u) => top_edge(&u, plane, heights).ok_or_else(|| {
            misfit("the wall runs along the plane it is to go up to and never meets it")
        })?,
    };
    let lean = spec.ends.map(f64::tan);
    // Each side line crossed with the top edge.
    let (below, above) = (1.0 - slope * lean[0], 1.0 + slope * lean[1]);
    if below <= ANGULAR || above <= ANGULAR {
        return Err(misfit("an end of the wall never meets its top edge"));
    }
    let x = [high / below, (high - slope * len) / above];
    if x.iter().any(|x| x.is_nan() || *x <= LINEAR) {
        return Err(misfit(
            "the plane the wall is to go up to lies before the end of its bend",
        ));
    }
    let y = [-lean[0] * x[0], len + lean[1] * x[1]];
    if y[1] - y[0] <= LINEAR {
        return Err(misfit("the leaning ends meet below the top of the wall"));
    }
    Ok(vec![
        DVec2::ZERO,
        DVec2::new(x[0], y[0]),
        DVec2::new(x[1], y[1]),
        DVec2::new(0.0, len),
    ])
}

/// Where a wall in `plane` ends at the plane `u`: the height at the start of
/// the edge and what it loses for every millimetre along it. The lower of both
/// faces counts, so that nothing goes past.
fn top_edge(u: &Until, plane: &Plane, heights: [f64; 2]) -> Option<(f64, f64)> {
    let n = u.normal.normalize();
    let up = plane.x.dot(n);
    if up.abs() < 1e-6 {
        return None;
    }
    let (n, up) = (n * up.signum(), up.abs());
    let high = heights.map(|h| ((u.point - plane.point(DVec2::ZERO, h)).dot(n) - u.offset) / up);
    Some((high[0].min(high[1]), plane.y.dot(n) / up))
}

/// The angle a wall on `edge` turns the sheet by, bent to `side`, so that it
/// stands parallel to a plane of the given normal, or `square` to it. Refused
/// when the edge does not run along such a wall.
pub fn turn_to(
    part: &SheetPart,
    edge: EdgeRef,
    side: BendSide,
    normal: DVec3,
    square: bool,
) -> Result<f64, SheetError> {
    let wall = part.wall(edge.wall)?;
    let outer = &wall.region.outer;
    if outer.segs.get(edge.edge) != Some(&Seg::Line) {
        return Err(SheetError::NotStraight(edge));
    }
    let n = outer.points.len();
    let (pa, pb) = (outer.points[edge.edge], outer.points[(edge.edge + 1) % n]);
    let lift = |v: DVec2| wall.plane.x * v.x + wall.plane.y * v.y;
    let (out, along) = (lift(outward(pa, pb)), lift((pb - pa).normalize()));
    let up = wall.plane.normal() * side.sign();
    let normal = normal
        .try_normalize()
        .ok_or(SheetError::BadValue("the plane has no direction"))?;
    let misfit = |what| SheetError::DoesNotFit { edge, what };
    // The wall stands along `cos a out + sin a up`, its normal is
    // `sin a out - cos a up`.
    if along.dot(normal).abs() > 1e-6 {
        return Err(misfit(match square {
            true => "no wall on this edge stands square to that face",
            false => "no wall on this edge stands parallel to that face",
        }));
    }
    let (o, z) = (out.dot(normal), up.dot(normal));
    let turn = match square {
        true => z.atan2(o),
        false => (-o).atan2(z),
    }
    .rem_euclid(PI);
    if !(1e-6..=PI - 1e-6).contains(&turn) {
        return Err(misfit(
            "a wall as that face asks for lies in line with its support",
        ));
    }
    Ok(turn)
}
