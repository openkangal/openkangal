// SPDX-License-Identifier: AGPL-3.0-or-later
//! What closes the open profile of a shaft or groove whose ends do not both lie
//! on the axis, and the other side of a groove's (docs/design/revolve.md §5,
//! "Reverse Side").
//!
//! A shaft fills the gap between the chain and the material: the segment
//! between its ends must lie on material. A groove takes everything on one
//! side of the chain, as a turning tool does: the ends are carried on along
//! their directions to the axis or out of the body.

use crate::body::{self, Body, Failure};
use crate::build::SKETCH_TOL;
use crate::extrude::Profile;
use crate::open_chain::{closes_on_material, open_chain, signed_area, Frame, Link};
use crate::sketch::{Element, ElementId, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use kangal_kernel::profile;

/// The axis in the sketch plane, seen from the side the profile is on.
pub(super) struct Axis {
    pub origin: DVec2,
    /// Unit, from the axis's start to its end.
    pub unit: DVec2,
    /// What names it.
    pub element: ElementId,
}

impl Axis {
    /// The signed distance of `p` from it.
    fn off(&self, p: DVec2) -> f64 {
        self.unit.perp_dot(p - self.origin)
    }
}

/// The profile of a shaft closed by the material its ends lie on.
pub(super) fn on_material(
    plane: Plane,
    elements: &[&Element],
    body: Option<&Body>,
) -> Result<Profile, Failure> {
    const OFF: &str = "err_revolve_open_off_axis";
    let chain = open_chain(elements).ok_or(OFF)?;
    let body = body.ok_or(OFF)?;
    let (start, end) = ends(&chain);
    let mut outline: Vec<DVec2> = chain.iter().flat_map(|l| l.points()).collect();
    outline.dedup_by(|a, b| a.distance(*b) <= SKETCH_TOL);
    let left = signed_area(&outline) > 0.0;
    if !closes_on_material(body, &plane, start, end, left) {
        return Err(OFF.into());
    }
    let mut curves: Vec<SketchEntity> = chain.iter().map(|l| l.curve.clone()).collect();
    let mut ids: Vec<ElementId> = chain.iter().map(|l| l.element).collect();
    curves.push(SketchEntity::Line { a: end, b: start });
    ids.push(chain[0].element);
    closed(plane, &curves, ids)
}

/// The profile of a groove: the side of the chain toward the axis, or the
/// other one (`reverse_side`), within a frame around `body`.
pub(super) fn side_of_chain(
    plane: Plane,
    elements: &[&Element],
    axis: &Axis,
    body: Option<&Body>,
    reverse_side: bool,
) -> Result<Profile, Failure> {
    let chain = open_chain(elements).ok_or("err_open_profile")?;
    let body = body.ok_or("err_open_profile_no_material")?;
    let points: Vec<DVec2> = chain.iter().flat_map(|l| l.points()).collect();
    let far = |s: f64| points.iter().map(|p| s * axis.off(*p)).fold(0.0, f64::max);
    let (left, right) = (far(1.0), far(-1.0));
    if left.min(right) > SKETCH_TOL {
        return Err("err_revolve_crosses_axis".into());
    }
    let frame = frame(&plane, &points, axis, left > right, body)?;
    let (curves, ids, [e0, e1]) = carried_on(&chain, axis, &frame)?;
    // The two ways back along the frame close the two sides.
    let both = [true, false].map(|way| frame.corners_between(e1, e0, way));
    let inner =
        usize::from(toward_axis(&both[1], left > right) > toward_axis(&both[0], left > right));
    let corners = &both[if reverse_side { 1 - inner } else { inner }];
    let mut path = vec![e1];
    path.extend(corners.iter().map(|&k| frame.0[k]));
    path.push(e0);
    let (mut curves, mut ids) = (curves, ids);
    for w in path.windows(2) {
        curves.push(SketchEntity::Line { a: w[0], b: w[1] });
        ids.push(axis.element);
    }
    closed(plane, &curves, ids)
}

/// How much a way round the frame keeps to the axis: the fewer corners far
/// from it the better, then the one that passes the axis's start.
fn toward_axis(corners: &[usize], left: bool) -> (i32, bool) {
    let far = corners.iter().filter(|k| **k >= 2).count() as i32;
    let start = if left { 0 } else { 1 };
    (-far, corners.contains(&start))
}

/// The half plane of the profile around the body: the first side of the
/// frame lies on the axis.
fn frame(
    plane: &Plane,
    points: &[DVec2],
    axis: &Axis,
    left: bool,
    body: &Body,
) -> Result<Frame, Failure> {
    let (lo, hi) = body::room(&body.solid).ok_or("err_open_profile_no_material")?;
    let pivot = plane.point(axis.origin, 0.0);
    let corner = |i: usize| {
        let pick = |bit: usize, a: f64, b: f64| if i & bit == 0 { a } else { b };
        DVec3::new(
            pick(1, lo.x, hi.x),
            pick(2, lo.y, hi.y),
            pick(4, lo.z, hi.z),
        )
    };
    let reach = (0..8)
        .map(|i| corner(i).distance(pivot))
        .chain(points.iter().map(|p| p.distance(axis.origin)))
        .fold(0.0, f64::max);
    let half = 2.0 * reach + 10.0;
    let out = if left {
        axis.unit.perp()
    } else {
        -axis.unit.perp()
    };
    let at = |u: f64, r: f64| axis.origin + (axis.unit * u + out * r) * half;
    Ok(Frame(if left {
        [at(-1.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(-1.0, 1.0)]
    } else {
        [at(1.0, 0.0), at(-1.0, 0.0), at(-1.0, 1.0), at(1.0, 1.0)]
    }))
}

/// The chain's curves with its ends carried on to the frame, and where they
/// arrive. An end on the axis is there already; a line is lengthened, so
/// that its face stays one.
fn carried_on(
    chain: &[Link],
    axis: &Axis,
    frame: &Frame,
) -> Result<(Vec<SketchEntity>, Vec<ElementId>, [DVec2; 2]), Failure> {
    let mut curves: Vec<SketchEntity> = chain.iter().map(|l| l.curve.clone()).collect();
    let mut ids: Vec<ElementId> = chain.iter().map(|l| l.element).collect();
    let (start, end) = ends(chain);
    let mut arrive = [start, end];
    for (i, link, leaving) in [
        (0, &chain[0], false),
        (chain.len() - 1, &chain[chain.len() - 1], true),
    ] {
        let from = arrive[usize::from(leaving)];
        if axis.off(from).abs() <= SKETCH_TOL {
            continue;
        }
        let along = link.tangent(leaving);
        if along == DVec2::ZERO {
            return Err("err_open_profile".into());
        }
        let to = frame.exit(from, if leaving { along } else { -along });
        arrive[usize::from(leaving)] = to;
        if let SketchEntity::Line { a, b } = &mut curves[i] {
            // The line's end the chain has here.
            *(if leaving != link.reversed { b } else { a }) = to;
        } else {
            curves.push(SketchEntity::Line { a: from, b: to });
            ids.push(link.element);
        }
    }
    Ok((curves, ids, arrive))
}

fn ends(chain: &[Link]) -> (DVec2, DVec2) {
    (chain[0].ends()[0], chain[chain.len() - 1].ends()[1])
}

fn closed(plane: Plane, curves: &[SketchEntity], ids: Vec<ElementId>) -> Result<Profile, Failure> {
    let regions = profile::regions(&profile::find_loops(curves, SKETCH_TOL));
    if regions.is_empty() {
        return Err("err_open_profile_side".into());
    }
    Ok(Profile::closed(plane, regions, ids))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::ElementRole;

    fn line(id: u32, a: [f64; 2], b: [f64; 2]) -> Element {
        Element {
            id: ElementId(id),
            curve: SketchEntity::Line {
                a: a.into(),
                b: b.into(),
            },
            role: ElementRole::Standard,
            infinite: false,
        }
    }

    /// A 100 x 40 x 40 bar about the x axis.
    fn bar() -> Body {
        let square = [[-20.0, -20.0], [20.0, -20.0], [20.0, 20.0], [-20.0, 20.0]];
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::Y,
            y: DVec3::Z,
        };
        let points = square.map(DVec2::from).to_vec();
        let region = profile::Region {
            outer: profile::Loop::polygon(points, (0..4).collect()),
            holes: Vec::new(),
        };
        let (solid, tags) = kangal_kernel::prism::prism(&plane, &[region], 0.0, 100.0);
        let name = crate::naming::FaceName {
            feature: crate::doc::FeatureId(1),
            role: crate::naming::Role::Side,
            element: ElementId(1),
            piece: 0,
            instance: None,
            seen: None,
        };
        Body::new(solid, vec![name; tags.len()])
    }

    /// The area of the side of `elements` within u in [0, 100], r in
    /// [0, 20], about the x axis of the xy plane.
    fn bounds_of(elements: &[Element], reverse: bool) -> (DVec2, DVec2) {
        let axis = Axis {
            origin: DVec2::ZERO,
            unit: DVec2::X,
            element: ElementId(9),
        };
        let all: Vec<&Element> = elements.iter().collect();
        let made = side_of_chain(Plane::XY, &all, &axis, Some(&bar()), reverse).unwrap();
        assert_eq!(made.regions.len(), 1);
        made.regions[0]
            .outer
            .points
            .iter()
            .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(*p), hi.max(*p))
            })
    }

    #[test]
    fn a_line_along_the_axis_parts_the_core_from_the_rest() {
        let turned = [line(1, [10.0, 15.0], [90.0, 15.0])];
        let (lo, hi) = bounds_of(&turned, false);
        assert!(lo.y.abs() < 1e-9 && (hi.y - 15.0).abs() < 1e-9);
        let (lo, hi) = bounds_of(&turned, true);
        assert!((lo.y - 15.0).abs() < 1e-9 && hi.y > 100.0);
        // Drawn below the axis it is the same.
        let below = [line(1, [10.0, -15.0], [90.0, -15.0])];
        let (lo, hi) = bounds_of(&below, true);
        assert!((hi.y + 15.0).abs() < 1e-9 && lo.y < -100.0);
    }

    #[test]
    fn a_chain_on_the_axis_has_an_inside_and_an_outside() {
        let cup = [
            line(1, [20.0, 0.0], [20.0, 10.0]),
            line(2, [20.0, 10.0], [60.0, 10.0]),
            line(3, [60.0, 10.0], [60.0, 0.0]),
        ];
        let (lo, hi) = bounds_of(&cup, false);
        assert!(lo.abs_diff_eq(DVec2::new(20.0, 0.0), 1e-9));
        assert!(hi.abs_diff_eq(DVec2::new(60.0, 10.0), 1e-9));
        let (lo, hi) = bounds_of(&cup, true);
        assert!(lo.x < -100.0 && hi.x > 200.0 && hi.y > 100.0);
    }

    #[test]
    fn a_facing_cut_takes_the_side_of_the_axis_start_first() {
        let face = [line(1, [70.0, 0.0], [70.0, 25.0])];
        assert!((bounds_of(&face, false).1.x - 70.0).abs() < 1e-9);
        assert!((bounds_of(&face, true).0.x - 70.0).abs() < 1e-9);
    }
}
