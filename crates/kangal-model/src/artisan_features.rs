// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks of the sketch-based features and patterns (artisan-core.md §18):
//! pad and pocket on a body, rib, slot, and the copies of a
//! rectangular, a circular and a point pattern.

use crate::artisan_geometry::{Profile, Shape};
use crate::artisan_limits::{self as limits, limit_of};
use crate::artisan_nodes::{
    chained_pieces, common_profile, input_shape, list, list_shapes, node, num, opt, port, regions,
    ALL,
};
use crate::artisan_solids::{body_in, joined, set_body};
use crate::extrude::Kind;
use crate::i18n::{tr, Lang};
use crate::sketch::{ElementId, SketchEntity as Curve2};
use crate::thin_profile::thicken;
use glam::DVec3;
use kangal_artisan::node::{Call, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::measure::{self, Target};
use kangal_kernel::profile::Region;
use kangal_kernel::rib::{CenterCurve, Control, PathSeg, SweepSpec};
use kangal_kernel::tol;
use kangal_kernel::transform::Transform;
use kangal_kernel::wire_walk::is_closed;
use kangal_kernel::wireframe::Piece;
use std::f64::consts::TAU;
use std::sync::Arc;

/// The most copies one pattern makes.
const MAX_COPIES: i64 = 10_000;

// ---- Pad and pocket ----

/// The regions a pad or pocket extrudes and how many curves bound them: the
/// profile's own, or with a wall on inputs 5 and 6 the thickened curves.
fn outline(c: &mut Call, p: &Profile) -> Result<(Vec<Region>, usize), String> {
    let (left, right) = (c.num(5)?, c.num(6)?);
    if left == 0.0 && right == 0.0 {
        return Ok((regions(c, p)?, p.curves.len()));
    }
    let is_point = |x: &&Curve2| matches!(x, Curve2::Point { .. });
    let lines: Vec<Curve2> = p.curves.iter().filter(|x| !is_point(x)).cloned().collect();
    let ids: Vec<ElementId> = (1..=lines.len() as u32).map(ElementId).collect();
    let thick = thicken(&lines, &ids, left, right).map_err(|f| tr(Lang::En, f.key).to_owned())?;
    Ok((thick.regions, thick.names.len()))
}

/// The inputs of a wall along the profile.
fn wall_ports() -> [PortSpec; 2] {
    [
        length(
            "wall_left",
            0.0,
            "The wall to the left of the curves, in mm; with a wall the curves may be open.",
        ),
        length(
            "wall_right",
            0.0,
            "The wall to the right of the curves, in mm.",
        ),
    ]
}

/// The tool of a pad or pocket: the profile on input 1 with the length and
/// second length on inputs 2 and 3, or up to where the block says.
fn extrusion(c: &mut Call, kind: Kind) -> Result<Option<Solid>, String> {
    let shapes = list_shapes(c, 1)?;
    if shapes.is_empty() {
        c.warn("no profile");
        return Ok(None);
    }
    let (first, second) = (c.num(2)?, c.num(3)?);
    let p = common_profile(&shapes)?;
    let (regions, curves) = outline(c, &p)?;
    let body = body_if_any(c, 0)?;
    if let Some(limit) = limit_of(c, 4, body.as_ref())? {
        let body = body.ok_or("only a body can end it: wire one, or give a length")?;
        return limits::extrude(&body, p.plane, regions, curves, kind, limit, second).map(Some);
    }
    if !(first.is_finite() && second.is_finite()) || first + second <= tol::LINEAR {
        return Err(format!(
            "the profile must get a length above zero (it is {})",
            first + second
        ));
    }
    let (from, to) = match kind {
        Kind::Pad => (-second, first),
        Kind::Pocket => (-first, second),
    };
    let made = kangal_kernel::prism::prism(&p.plane, &regions, from, to);
    Ok(Some(made.0))
}

fn pad(c: &mut Call) -> Result<(), String> {
    let Some(tool) = extrusion(c, Kind::Pad)? else {
        return Ok(());
    };
    // Without a body the pad starts one.
    if c.list(0).is_empty() {
        return set_body(c, tool);
    }
    combine(c, tool, true)
}

fn pocket(c: &mut Call) -> Result<(), String> {
    match extrusion(c, Kind::Pocket)? {
        Some(tool) => combine(c, tool, false),
        None => Ok(()),
    }
}

/// The one body on input `i`, if anything is wired there.
pub(crate) fn body_if_any(c: &Call, i: usize) -> Result<Option<Solid>, String> {
    let shapes = list_shapes(c, i)?;
    match shapes.as_slice() {
        [] => Ok(None),
        [one] => match crate::artisan_nodes::shape(one) {
            s if s.kind == GeometryKind::Body => Ok(Some(s.solid.clone())),
            s => Err(format!("a body is needed, not a {}", s.kind.name())),
        },
        many => Err(format!("one body is needed, not {}", many.len())),
    }
}

pub fn combine(c: &mut Call, tool: Solid, add: bool) -> Result<(), String> {
    let body = body_if_any(c, 0)?.ok_or("one body is needed")?;
    match joined(c, body, &[tool], add)? {
        Some(solid) => set_body(c, solid),
        None => Ok(()),
    }
}

// ---- Rib and slot ----

/// A piece of the path as the sweep takes it.
fn path_segment(piece: &Piece) -> Result<PathSeg, String> {
    let (curve, [t0, t1]) = piece;
    Ok(match curve {
        Curve::Line(_) => PathSeg::Line {
            a: curve.eval(*t0),
            b: curve.eval(*t1),
        },
        Curve::Circle(k) => PathSeg::Arc {
            center: k.center,
            axis: k.normal() * (t1 - t0).signum(),
            start: curve.eval(*t0),
            angle: (t1 - t0).abs(),
        },
        _ => PathSeg::Curve(Arc::new(
            kangal_kernel::gsd_surface::to_bspline(piece).map_err(|e| format!("the path: {e}"))?,
        )),
    })
}

/// The profile on input `i` swept along the curve on input `i + 1`, with
/// the kept direction on input `i + 2`.
fn swept(c: &mut Call, i: usize) -> Result<Option<Solid>, String> {
    let shapes = list_shapes(c, i)?;
    if shapes.is_empty() {
        c.warn("no profile");
        return Ok(None);
    }
    let p = common_profile(&shapes)?;
    let regions = regions(c, &p)?;
    let (pieces, closed) = input_shape(c, i + 1, &[GeometryKind::Curve], |s| {
        Ok((chained_pieces(&s.solid), is_closed(&s.solid)))
    })?;
    let segs = pieces.iter().map(path_segment).collect::<Result<_, _>>()?;
    let up = c.vec3(i + 2)?;
    let control = if up.length() <= tol::LINEAR {
        Control::KeepAngle
    } else {
        Control::Pulling(up)
    };
    let spec = SweepSpec::new(control).with_move_to_path(c.option_bool("move_to_path"));
    let path = CenterCurve { segs, closed };
    let made = kangal_kernel::rib::sweep(&p.plane, &regions, &path, &spec)
        .map_err(|e| format!("the profile cannot follow the curve: {e}"))?;
    Ok(Some(made.solid))
}

fn rib(c: &mut Call) -> Result<(), String> {
    match swept(c, 0)? {
        Some(solid) => set_body(c, solid),
        None => Ok(()),
    }
}

fn slot(c: &mut Call) -> Result<(), String> {
    match swept(c, 1)? {
        Some(tool) => combine(c, tool, false),
        None => Ok(()),
    }
}

// ---- Patterns ----

/// Gives the copies of the geometry on input 0 at every motion.
fn copies(c: &mut Call, motions: &[Transform]) -> Result<(), String> {
    let mut out = Vec::with_capacity(motions.len());
    for t in motions {
        if c.cancelled() {
            return Ok(());
        }
        let s = input_shape(c, 0, &ALL, |s: &Shape| s.transformed(t))?;
        out.push(s.into_value());
    }
    c.set_list(0, out);
    Ok(())
}

fn count(c: &Call, i: usize) -> Result<i64, String> {
    let n = c.int(i)?;
    if !(1..=MAX_COPIES).contains(&n) {
        let name = c.port(i);
        return Err(format!("'{name}' must be 1 to {MAX_COPIES} (it is {n})"));
    }
    Ok(n)
}

fn unit(c: &Call, i: usize) -> Result<DVec3, String> {
    let name = c.port(i);
    let d = c.vec3(i)?.try_normalize();
    d.ok_or_else(|| format!("'{name}' has no direction"))
}

fn rectangular(c: &mut Call) -> Result<(), String> {
    let (u, v) = (unit(c, 1)?, unit(c, 4)?);
    let (nu, nv) = (count(c, 2)?, count(c, 5)?);
    let (du, dv) = (c.num(3)?, c.num(6)?);
    if nu * nv > MAX_COPIES {
        return Err(format!("{} copies are above {MAX_COPIES}", nu * nv));
    }
    // Centred: the given geometry is in the middle of the pattern.
    let start = |n: i64, d: f64| {
        if c.option_bool("centred") {
            -(n - 1) as f64 / 2.0 * d
        } else {
            0.0
        }
    };
    let (su, sv) = (start(nu, du), start(nv, dv));
    let motions: Vec<Transform> = (0..nv)
        .flat_map(|j| (0..nu).map(move |i| (i, j)))
        .map(|(i, j)| Transform::translation(u * (su + i as f64 * du) + v * (sv + j as f64 * dv)))
        .collect();
    copies(c, &motions)
}

fn circular(c: &mut Call) -> Result<(), String> {
    let (origin, axis) = (c.vec3(1)?, unit(c, 2)?);
    let n = count(c, 3)?;
    // More would put copies into each other.
    let angle = crate::artisan_nodes::turn_at_most(c, 4)?;
    // A whole turn is shared by the copies; a smaller angle has one at
    // each end.
    let whole = angle.abs() >= TAU - 1e-9;
    let gaps = if whole { n } else { (n - 1).max(1) };
    let step = angle / gaps as f64;
    let motions = (0..n)
        .map(|k| Transform::rotation(origin, axis, k as f64 * step))
        .collect::<Option<Vec<_>>>()
        .ok_or("the axis has no direction")?;
    copies(c, &motions)
}

fn at_points(c: &mut Call) -> Result<(), String> {
    let from = c.vec3(1)?;
    let to = c.list(2);
    if to.len() > MAX_COPIES as usize {
        return Err(format!("{} copies are above {MAX_COPIES}", to.len()));
    }
    let motions: Vec<Transform> = to
        .iter()
        .filter_map(|v| match v {
            Value::Point(p) => Some(Transform::translation(*p - from)),
            _ => None,
        })
        .collect();
    copies(c, &motions)
}

// ---- Mass ----

fn mass(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let name = c.option_text("material");
    let density = match c.list(1).first().and_then(Value::as_number) {
        Some(d) => d,
        None => {
            crate::material::builtin(&name)
                .ok_or_else(|| format!("there is no material '{name}'"))?
                .density
        }
    };
    let p = kangal_kernel::measure::solid_properties(&body).ok_or("the body has no volume")?;
    // kg/m3 times mm3.
    c.set(0, num(p.volume * density * 1e-9));
    c.set(1, num(density));
    Ok(())
}

/// The faces of a body or surface, or the edges of a curve.
fn targets(s: &Shape) -> Vec<Target<'_>> {
    if s.kind == GeometryKind::Curve {
        let edges = s.solid.edges.iter();
        return edges
            .map(|e| Target::Curve {
                curve: e.curve.clone(),
                range: [e.t0, e.t1],
            })
            .collect();
    }
    (0..s.solid.faces.len())
        .map(|face| Target::Face {
            solid: &s.solid,
            face,
        })
        .collect()
}

/// The closest points of two shapes; none when they cannot be measured or the
/// run was cancelled.
pub(crate) fn nearest(c: &Call, a: &Shape, b: &Shape) -> Option<measure::Closest> {
    let others = targets(b);
    let mut best: Option<measure::Closest> = None;
    for x in targets(a) {
        for y in &others {
            if c.cancelled() {
                return None;
            }
            let Some(found) = measure::closest(&x, y) else {
                continue;
            };
            if best.as_ref().is_none_or(|b| found.distance < b.distance) {
                best = Some(found);
            }
        }
    }
    best
}

fn distance(c: &mut Call) -> Result<(), String> {
    let (a, b) = (c.geometry(0)?, c.geometry(1)?);
    let (Some(a), Some(b)) = (a.downcast::<Shape>(), b.downcast::<Shape>()) else {
        return Err("the geometry was not made by this part".into());
    };
    let best = nearest(c, a, b).ok_or("the distance cannot be measured")?;
    c.set(0, num(best.distance));
    c.set(1, Value::Point(best.a));
    c.set(2, Value::Point(best.b));
    Ok(())
}

// ---- The registry ----

pub fn length(name: &'static str, v: f64, summary: &'static str) -> PortSpec {
    port(name, T::Number, summary).default(num(v))
}

fn whole(name: &'static str, v: i64, summary: &'static str) -> PortSpec {
    port(name, T::Integer, summary).default(Value::Integer(v))
}

fn direction(name: &'static str, v: DVec3, summary: &'static str) -> PortSpec {
    port(name, T::Vector, summary).default(Value::Vector(v))
}

/// `first`, then the ports of a sweep along a curve.
fn path_ports(mut first: Vec<PortSpec>) -> Vec<PortSpec> {
    first.push(port("path", T::Curve, "The curve it follows."));
    first.push(direction(
        "up",
        DVec3::ZERO,
        "A direction the profile keeps (none: its angle to the curve).",
    ));
    first
}

fn move_option() -> OptionSpec {
    opt(
        "move_to_path",
        Value::Bool(false),
        "Take the profile to the start of the curve first, square to it.",
    )
}

fn profile_nodes() -> Vec<NodeDef> {
    let g = Group::Solids;
    let profile = || {
        list(
            "profile",
            T::Curve,
            "Closed curves in one plane; those inside others are holes.",
        )
    };
    let out = || vec![port("body", T::Body, "The new body.")];
    let [left, right] = wall_ports();
    vec![
        node(
            "solid.pad@1",
            "Pad",
            g,
            "Adds a profile, given a length along its normal, to a body.",
            vec![
                list(
                    "body",
                    T::Body,
                    "The body it is added to (none: the pad alone).",
                )
                .optional(),
                profile(),
                length("length", 20.0, "The length along the normal."),
                length("second", 0.0, "The length to the other side."),
                limits::up_to_port(),
                left.clone(),
                right.clone(),
            ],
            out(),
            vec![limits::end_option()],
            pad,
        ),
        node(
            "solid.pocket@1",
            "Pocket",
            g,
            "Cuts a profile out of a body, against the normal of its plane.",
            vec![
                list("body", T::Body, "The body."),
                profile(),
                length("depth", 10.0, "The depth against the normal."),
                length("second", 0.0, "The depth to the other side."),
                limits::up_to_port(),
                left.clone(),
                right.clone(),
            ],
            out(),
            vec![limits::end_option()],
            pocket,
        ),
        node(
            "solid.rib@1",
            "Rib",
            g,
            "Sweeps a closed profile along a smooth curve into a body.",
            path_ports(vec![profile()]),
            out(),
            vec![move_option()],
            rib,
        ),
        node(
            "solid.slot@1",
            "Slot",
            g,
            "Cuts out of a body what a closed profile sweeps along a smooth curve.",
            path_ports(vec![list("body", T::Body, "The body."), profile()]),
            out(),
            vec![move_option()],
            slot,
        ),
        crate::artisan_stiffener::stiffener_node(),
    ]
}

fn pattern_nodes() -> Vec<NodeDef> {
    let g = Group::Transform;
    let geometry = || port("geometry", T::Geometry, "What is copied.");
    let out = || {
        vec![list(
            "copies",
            T::Geometry,
            "The copies, the first in place.",
        )]
    };
    vec![
        node(
            "pattern.rectangular@1",
            "Rectangular pattern",
            g,
            "Copies geometry in rows and columns.",
            vec![
                geometry(),
                direction("first", DVec3::X, "The first direction."),
                whole("first_count", 3, "How many along it."),
                length("first_spacing", 20.0, "The spacing along it."),
                direction("second", DVec3::Y, "The second direction."),
                whole("second_count", 1, "How many along it."),
                length("second_spacing", 20.0, "The spacing along it."),
            ],
            out(),
            vec![opt(
                "centred",
                Value::Bool(false),
                "Put the given geometry in the middle of the pattern.",
            )],
            rectangular,
        ),
        node(
            "pattern.circular@1",
            "Circular pattern",
            g,
            "Copies geometry round an axis.",
            vec![
                geometry(),
                port("origin", T::Point, "A point of the axis.").default(Value::Point(DVec3::ZERO)),
                direction("axis", DVec3::Z, "The direction of the axis."),
                whole("count", 6, "How many, the given one included."),
                length(
                    "angle",
                    TAU,
                    "The angle they share, in radians; a whole turn by default.",
                ),
            ],
            out(),
            vec![],
            circular,
        ),
        node(
            "pattern.points@1",
            "Pattern at points",
            g,
            "Copies geometry from one point to each of several.",
            vec![
                geometry(),
                port("from", T::Point, "The point of the geometry that moves.")
                    .default(Value::Point(DVec3::ZERO)),
                list("to", T::Point, "Where the copies go."),
            ],
            vec![list("copies", T::Geometry, "One copy for each point.")],
            vec![],
            at_points,
        ),
    ]
}

fn measure_nodes() -> Vec<NodeDef> {
    let g = Group::Analysis;
    vec![
        node(
            "measure.mass@1",
            "Mass",
            g,
            "Weighs a body made of a material.",
            vec![
                port("body", T::Body, "The body."),
                list(
                    "density",
                    T::Number,
                    "The density in kg/m3 (none: that of the material).",
                )
                .optional(),
            ],
            vec![
                port("mass", T::Number, "The mass in kilograms."),
                port("density", T::Number, "The density used, in kg/m3."),
            ],
            vec![opt(
                "material",
                Value::Text("Steel".into()),
                "The name of a material of the library.",
            )],
            mass,
        ),
        node(
            "measure.distance@1",
            "Distance between",
            g,
            "Measures the shortest distance between two pieces of geometry.",
            vec![
                port("a", T::Geometry, "The first."),
                port("b", T::Geometry, "The second."),
            ],
            vec![
                port(
                    "distance",
                    T::Number,
                    "The distance; zero where they touch.",
                ),
                port("on_a", T::Point, "The nearest point of the first."),
                port("on_b", T::Point, "The nearest point of the second."),
            ],
            vec![],
            distance,
        ),
    ]
}

/// The blocks of features, patterns and measures, for the part's registry.
pub fn feature_nodes() -> Vec<NodeDef> {
    let mut out = profile_nodes();
    out.extend(pattern_nodes());
    out.extend(measure_nodes());
    out
}
