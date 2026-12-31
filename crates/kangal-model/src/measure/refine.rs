// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements of Measure Item and Measure Between
//! (docs/design/general-options.md, "Measuring"): elements taken by their
//! centre or middle, the greatest instead of the least distance, whole
//! bodies between, and the values in the axes of an axis system.

use super::{
    angle, between_in, between_report, infinite, info, item_with, point, reach, reading, target,
    Element, MeasureDef, MeasureMode, Report, Selection,
};
use crate::command::{Field, FieldValue, SelItem, Unit};
use crate::units::NumberFormat;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::{self, Closest, Target, Unbounded};
use serde::{Deserialize, Serialize};

/// Which distance Measure Between gives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeasureReach {
    /// Between the closest points.
    #[default]
    Least,
    /// Between the points farthest from each other.
    Greatest,
}

impl MeasureReach {
    pub const OPTIONS: &'static [&'static str] = &["m_reach_least", "m_reach_greatest"];

    pub fn is_least(&self) -> bool {
        *self == MeasureReach::Least
    }
}

/// How a measure is taken, besides its elements.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Taken {
    pub selection: [Selection; 2],
    pub reach: MeasureReach,
    /// The axis system the coordinates and components are given in.
    pub axes: Option<Frame>,
}

/// Measure Item with its refinements: the values in `axes`, and the size
/// along them.
pub fn item_in(e: &Element, axes: Option<Frame>, d: NumberFormat) -> Report {
    let mut r = item_with(e, d);
    let frame = axes.unwrap_or(Frame::WORLD);
    if !matches!(e, Element::Point(_)) {
        if let Some((size, exact)) = reach::size(e, &frame) {
            // Before the accuracy row.
            let at = r.rows.len().saturating_sub(1);
            let rows = [
                ("f_m_size_x", size.x),
                ("f_m_size_y", size.y),
                ("f_m_size_z", size.z),
            ];
            r.rows.splice(
                at..at,
                rows.map(|(key, v)| reading(key, v, Unit::Length, exact)),
            );
        }
    }
    if let Some(frame) = axes {
        rows_in(&mut r, &frame, d);
    }
    r
}

/// Measure Between with its refinements.
pub fn between_as(taken: &Taken, a: &Element, b: &Element, d: NumberFormat) -> Report {
    let mut r = in_part_axes(taken, a, b, d);
    if let Some(frame) = &taken.axes {
        rows_in(&mut r, frame, d);
    }
    r
}

/// The point an element is taken by, if its mode says one, and whether the
/// point is exact.
fn place(s: Selection, e: &Element) -> Option<(DVec3, bool)> {
    match (s, e) {
        (Selection::Center, _) => reach::center(e),
        (Selection::Middle, Element::Curve { curve, range }) => Some(reach::middle(curve, *range)),
        _ => None,
    }
}

fn in_part_axes(taken: &Taken, a: &Element, b: &Element, d: NumberFormat) -> Report {
    let places = [place(taken.selection[0], a), place(taken.selection[1], b)];
    let exact = places.iter().flatten().all(|p| p.1);
    let by = |at: Option<(DVec3, bool)>, e: &Element| match at {
        Some((p, _)) => Element::Point(p),
        None => e.clone(),
    };
    let (a, b) = (by(places[0], a), by(places[1], b));
    let report = |c: Closest| {
        let c = Closest {
            exact: c.exact && exact,
            ..c
        };
        between_report(c, angle(&a, &b), d)
    };
    if taken.reach == MeasureReach::Greatest {
        // Infinite geometry that is a point has a farthest place.
        let end = |s: Selection, e: &Element| match (s, infinite(e)) {
            (Selection::Infinite, Some(Unbounded::Point(p))) => Some(Element::Point(p)),
            (Selection::Infinite, Some(_)) => None,
            _ => Some(e.clone()),
        };
        let pair = end(taken.selection[0], &a).zip(end(taken.selection[1], &b));
        let Some(c) = pair.and_then(|(a, b)| reach::farthest(&a, &b)) else {
            return refused("m_no_greatest");
        };
        let mut r = report(c);
        for f in &mut r.rows {
            f.key = match f.key {
                "f_m_distance" => "f_m_distance_greatest",
                "f_m_point_1" => "f_m_far_point_1",
                "f_m_point_2" => "f_m_far_point_2",
                key => key,
            };
        }
        return r;
    }
    let whole = |e: &Element| matches!(e, Element::Body(_));
    if whole(&a) || whole(&b) {
        let Some((c, inside)) = bodies(&a, &b) else {
            return refused("m_not_available");
        };
        let mut r = report(c);
        if inside && c.distance > kangal_kernel::tol::LINEAR {
            r.rows.push(info("f_m_note", "m_inside"));
        }
        return r;
    }
    let mut r = between_in(taken.selection, &a, &b, d);
    if !exact {
        for f in &mut r.rows {
            match &mut f.value {
                FieldValue::Reading { approx, unit, .. } if *unit == Unit::Length => *approx = true,
                FieldValue::ReadingPoint { approx, .. } => *approx = true,
                FieldValue::Info("m_exact") => f.value = FieldValue::Info("m_numeric"),
                _ => {}
            }
        }
    }
    r
}

fn refused(why: &'static str) -> Report {
    Report {
        rows: vec![info("f_m_note", why)],
        ..Report::default()
    }
}

/// The least distance between two elements of which one or both are whole
/// bodies, and whether one lies inside the other.
fn bodies(a: &Element, b: &Element) -> Option<(Closest, bool)> {
    let solid = |e: &Element| match e {
        Element::Body(s) => s.kind() == Some(BodyKind::Solid) && !s.vertices.is_empty(),
        _ => false,
    };
    if let (true, true, Element::Body(x), Element::Body(y)) = (solid(a), solid(b), a, b) {
        // Some pair of corners bounds the search.
        let reach = x
            .vertices
            .iter()
            .flat_map(|p| y.vertices.iter().map(move |q| p.distance(*q)))
            .fold(f64::INFINITY, f64::min);
        let c = measure::solids_within(x, y, reach * (1.0 + 1e-9) + 1e-6)?;
        return Some((c, inside(x, c.b) || inside(y, c.a)));
    }
    let mut best: Option<Closest> = None;
    let others = targets(b)?;
    for x in targets(a)? {
        for y in &others {
            if let Some(c) = measure::closest(&x, y) {
                if best.as_ref().is_none_or(|k| c.distance < k.distance) {
                    best = Some(c);
                }
            }
        }
    }
    let c = best?;
    let within = match (a, b) {
        (Element::Body(x), _) if inside(x, c.b) => true,
        (_, Element::Body(y)) => inside(y, c.a),
        _ => false,
    };
    Some((c, within))
}

fn inside(solid: &Solid, p: DVec3) -> bool {
    solid.kind() == Some(BodyKind::Solid)
        && kangal_kernel::boolean::point_in_solid(solid, p) == Some(true)
}

/// What an element is measured by: a body by its faces, a wire by its
/// edges, a point body by its points.
fn targets(e: &Element) -> Option<Vec<Target<'_>>> {
    let Element::Body(solid) = e else {
        return Some(vec![target(e)?]);
    };
    Some(if !solid.faces.is_empty() {
        (0..solid.faces.len())
            .map(|face| Target::Face { solid, face })
            .collect()
    } else if !solid.edges.is_empty() {
        let edges = solid.edges.iter();
        edges
            .map(|e| Target::Curve {
                curve: e.curve.clone(),
                range: [e.t0, e.t1],
            })
            .collect()
    } else {
        solid.vertices.iter().map(|p| Target::Point(*p)).collect()
    })
}

/// The rows that are places, and those that are directions.
const PLACES: [&str; 14] = [
    "f_m_coordinates",
    "f_m_start",
    "f_m_end",
    "f_m_center",
    "f_m_cog",
    "f_m_origin",
    "f_m_area_center",
    "f_m_center_of_area",
    "f_m_axis_point",
    "f_m_apex",
    "f_m_point_1",
    "f_m_point_2",
    "f_m_far_point_1",
    "f_m_far_point_2",
];
const DIRECTIONS: [&str; 3] = ["f_m_direction", "f_m_normal", "f_m_axis"];
const COMPONENTS: [&str; 3] = ["f_m_dx", "f_m_dy", "f_m_dz"];

/// Gives the rows of a report in the axes of `frame`.
fn rows_in(r: &mut Report, frame: &Frame, d: NumberFormat) {
    let turned = |v: DVec3| DVec3::new(v.dot(frame.x), v.dot(frame.y), v.dot(frame.z));
    let component = |key: &str| COMPONENTS.iter().position(|k| *k == key);
    let mut delta = DVec3::ZERO;
    for f in &r.rows {
        if let (Some(i), FieldValue::Reading { value, .. }) = (component(f.key), &f.value) {
            delta[i] = *value;
        }
    }
    let delta = turned(delta);
    for f in &mut r.rows {
        match &mut f.value {
            FieldValue::Reading { value, .. } => {
                if let Some(i) = component(f.key) {
                    *value = delta[i];
                }
            }
            FieldValue::ReadingPoint { v, .. } => {
                let p = DVec3::from_array(*v);
                if PLACES.contains(&f.key) {
                    *v = turned(p - frame.origin).to_array();
                } else if DIRECTIONS.contains(&f.key) {
                    *v = turned(p).to_array();
                }
            }
            _ => {}
        }
    }
    // A point's label is its coordinates.
    let at = r.rows.iter().find(|f| f.key == "f_m_coordinates");
    if let (Some(f), Some(label)) = (at, r.overlay.labels.first_mut()) {
        label.1 = f.value.reading_text_in(&d).unwrap_or_default();
    }
}

/// The axes an item of the Axis system box stands for.
pub fn axes_of(
    doc: &crate::doc::Document,
    built: &crate::build::Build,
    item: &SelItem,
) -> Option<Frame> {
    let system = match item {
        SelItem::Feature(id) => *id,
        // An arrow or the origin point of the part's own axes.
        SelItem::Frame(frame) => match frame.system {
            Some(id) => id,
            None => return Some(Frame::WORLD),
        },
        _ => return None,
    };
    match crate::reference::feature_geometry(doc, built, system).ok()? {
        crate::reference::Resolved::Frame { origin, x, y, z } => Some(Frame { origin, x, y, z }),
        _ => None,
    }
}

impl MeasureDef {
    /// A measure as it is taken without any refinement.
    pub fn new(mode: MeasureMode, references: Vec<crate::doc::Reference>) -> MeasureDef {
        MeasureDef {
            mode,
            references,
            selection: Default::default(),
            reach: Default::default(),
            axes: None,
            after: None,
            values: Default::default(),
        }
    }

    /// Everything it points at: the elements, then the axis system.
    pub fn all_references(&self) -> impl Iterator<Item = &crate::doc::Reference> {
        self.references.iter().chain(&self.axes)
    }

    pub fn all_references_mut(&mut self) -> impl Iterator<Item = &mut crate::doc::Reference> {
        self.references.iter_mut().chain(&mut self.axes)
    }

    /// The readings of the measured elements (`elements` in the order of
    /// the references, then the axis system's axes), with `decimals` in the
    /// view's label.
    pub fn report(&self, elements: &[Element], decimals: NumberFormat) -> Report {
        let (elements, axes) = match elements {
            [rest @ .., Element::Axes(f)] => (rest, Some(*f)),
            all => (all, None),
        };
        match (self.mode, elements) {
            (MeasureMode::Item, [e]) => item_in(e, axes, decimals),
            (MeasureMode::Between, [a, b]) => {
                let taken = Taken {
                    selection: self.selection,
                    reach: self.reach,
                    axes,
                };
                between_as(&taken, a, b, decimals)
            }
            _ => Report::default(),
        }
    }
}

/// The rows of an axis system taken as an element.
pub(super) fn axes_rows(f: &Frame) -> Vec<Field> {
    vec![
        point("f_m_origin", f.origin, true),
        point("f_m_axis", f.z, true),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::READING_DECIMALS;
    use kangal_kernel::curve::{Circle, Curve};
    use kangal_kernel::primitive::{make_box, make_cylinder, make_sphere};

    fn d() -> NumberFormat {
        NumberFormat::metric(READING_DECIMALS)
    }

    fn num(r: &Report, key: &str) -> f64 {
        match r.rows.iter().find(|f| f.key == key).map(|f| f.value) {
            Some(FieldValue::Reading { value, .. }) => value,
            other => panic!("{key}: {other:?} in {:?}", r.rows),
        }
    }

    fn point_of(r: &Report, key: &str) -> DVec3 {
        match r.rows.iter().find(|f| f.key == key).map(|f| f.value) {
            Some(FieldValue::ReadingPoint { v, .. }) => DVec3::from_array(v),
            other => panic!("{key}: {other:?}"),
        }
    }

    fn at(x: f64, y: f64, z: f64) -> Frame {
        Frame {
            origin: DVec3::new(x, y, z),
            ..Frame::WORLD
        }
    }

    #[test]
    fn the_farthest_points_of_a_plate_and_a_pin() {
        let plate = Element::Body(make_box(&Frame::WORLD, 80.0, 50.0, 10.0).unwrap());
        let pin = Element::Body(make_cylinder(&at(120.0, 25.0, 0.0), 6.0, 30.0).unwrap());
        let taken = Taken {
            reach: MeasureReach::Greatest,
            ..Taken::default()
        };
        let r = between_as(&taken, &plate, &pin, d());
        // From a far corner of the plate through the pin's axis to the far
        // side of its top: across sqrt(120² + 25²) + 6, up 30.
        let across = 120f64.hypot(25.0) + 6.0;
        assert!((num(&r, "f_m_distance_greatest") - across.hypot(30.0)).abs() < 1e-6);
        // Corner to corner of the plate itself.
        let r = between_as(&taken, &plate, &plate, d());
        let diagonal = DVec3::new(80.0, 50.0, 10.0).length();
        assert!((num(&r, "f_m_distance_greatest") - diagonal).abs() < 1e-9);
        // The least distance of the two bodies.
        let r = between_as(&Taken::default(), &plate, &pin, d());
        assert!((num(&r, "f_m_distance") - 34.0).abs() < 1e-6);
        // A plane goes on for ever.
        let plane = Element::Plane(kangal_kernel::geom::Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        });
        let r = between_as(&taken, &plate, &plane, d());
        assert_eq!(r.rows[0].value, FieldValue::Info("m_no_greatest"));
    }

    #[test]
    fn a_ball_in_a_box_is_inside_and_its_centre_is_measured() {
        let housing = Element::Body(make_box(&Frame::WORLD, 100.0, 60.0, 40.0).unwrap());
        let ball = Element::Body(make_sphere(&at(30.0, 25.0, 18.0), 8.0).unwrap());
        let r = between_as(&Taken::default(), &housing, &ball, d());
        assert!((num(&r, "f_m_distance") - 10.0).abs() < 1e-6);
        assert!(r
            .rows
            .iter()
            .any(|f| f.value == FieldValue::Info("m_inside")));
        let taken = Taken {
            selection: [Selection::Any, Selection::Center],
            ..Taken::default()
        };
        let r = between_as(&taken, &housing, &ball, d());
        assert!((num(&r, "f_m_distance") - 18.0).abs() < 1e-6);
        let r = item_in(&ball, None, d());
        assert!((num(&r, "f_m_size_x") - 16.0).abs() < 1e-9);
    }

    #[test]
    fn the_middle_of_an_arc_in_the_axes_of_a_system() {
        let arc = Element::Curve {
            curve: Curve::Circle(Circle {
                center: DVec3::new(50.0, 20.0, 5.0),
                x: DVec3::X,
                y: DVec3::Y,
                radius: 10.0,
            }),
            range: [0.0, std::f64::consts::PI],
        };
        // Axes turned a quarter about Z.
        let axes = Frame {
            origin: DVec3::new(50.0, 0.0, 0.0),
            x: DVec3::Y,
            y: -DVec3::X,
            z: DVec3::Z,
        };
        let taken = Taken {
            selection: [Selection::Middle, Selection::Any],
            axes: Some(axes),
            ..Taken::default()
        };
        let corner = Element::Point(DVec3::new(44.0, 38.0, 5.0));
        let r = between_as(&taken, &arc, &corner, d());
        // The middle (50, 30, 5); the corner 6 back in X, 8 on in Y.
        assert!((num(&r, "f_m_distance") - 10.0).abs() < 1e-9);
        assert!((num(&r, "f_m_dx") - 8.0).abs() < 1e-9);
        assert!((num(&r, "f_m_dy") - 6.0).abs() < 1e-9);
        assert!(point_of(&r, "f_m_point_1").distance(DVec3::new(30.0, 0.0, 5.0)) < 1e-9);
        // The half circle is 10 high and 20 wide, seen along the turned axes.
        let r = item_in(&arc, Some(axes), d());
        assert!((num(&r, "f_m_size_x") - 10.0).abs() < 1e-9);
        assert!((num(&r, "f_m_size_y") - 20.0).abs() < 1e-9);
        assert!(point_of(&r, "f_m_center").distance(DVec3::new(20.0, 0.0, 5.0)) < 1e-9);
    }
}
