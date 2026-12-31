// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that bring two curves or two surfaces together (artisan-core.md
//! §18): connect curve, trim, blend. Each calls the operation of the
//! command of the same name.

use crate::artisan_geometry::{pieces, Shape};
use crate::artisan_nodes::{
    chained_pieces, input_shape, list, list_shapes, node, num, opt, port, set_shape, shape,
};
use crate::artisan_solids::choice;
use crate::artisan_surfaces::chain_of;
use crate::i18n::{tr, Lang};
use crate::law::{connected, ConnectCurve, ConnectEnd, Continuity as CurveContinuity};
use glam::DVec3;
use kangal_artisan::node::{Call, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::{Geometry, GeometryKind, Value, ValueType as T};
use kangal_kernel::boolean::split::{split, split_curve, Keep};
use kangal_kernel::brep::Solid;
use kangal_kernel::gsd_ops::{blend as blend_sides, BlendSide, BlendSpec, Continuity};
use kangal_kernel::gsd_surface::Chain;
use kangal_kernel::sew::{join, JoinOptions};
use kangal_kernel::wireframe::Piece;

/// The point on the optional input `i`.
fn point(c: &Call, i: usize) -> Result<Option<DVec3>, String> {
    match c.list(i).as_slice() {
        [] => Ok(None),
        [Value::Point(p)] => Ok(Some(*p)),
        _ => Err(format!("input '{}' takes one point", c.port(i))),
    }
}

fn connect(c: &mut Call) -> Result<(), String> {
    let curve = |i| {
        input_shape(c, i, &[GeometryKind::Curve], |s| {
            Ok(chained_pieces(&s.solid))
        })
    };
    let (a, b) = (curve(0)?, curve(1)?);
    let continuity = choice(
        c,
        "continuity",
        &[
            ("point", CurveContinuity::Point),
            ("tangent", CurveContinuity::Tangency),
            ("curvature", CurveContinuity::Curvature),
        ],
    )?;
    let end = |tension, reversed| ConnectEnd {
        continuity,
        tension,
        reversed,
        ..ConnectEnd::default()
    };
    let def = ConnectCurve {
        first: end(c.num(2)?, c.option_bool("turn_first")),
        second: end(c.num(3)?, c.option_bool("turn_second")),
        trim: c.option_bool("join"),
        base: None,
    };
    let made = connected(&def, [&a, &b], [point(c, 4)?, point(c, 5)?])
        .map_err(|f| tr(Lang::En, f.key).to_owned())?;
    set_shape(c, 0, Shape::of_pieces(&made))
}

/// Two curves, each cut where the other crosses it and joined there.
fn trimmed_curves(a: &Solid, b: &Solid, other: [bool; 2]) -> Result<Shape, String> {
    let cut = |x: &Solid, by: &Solid, other| -> Result<Vec<Piece>, String> {
        let found = split_curve(x, &pieces(by), &[], other).map_err(|e| format!("no cut: {e}"))?;
        Ok(found.into_iter().map(|(c, r, _)| (c, r)).collect())
    };
    let mut kept = cut(a, b, other[0])?;
    kept.extend(cut(b, a, other[1])?);
    Shape::of_pieces(&kept)
}

/// Two surfaces, each cut by the other and joined there.
fn trimmed_surfaces(a: &Solid, b: &Solid, other: [bool; 2]) -> Result<Shape, String> {
    let cut = |x: &Solid, by: &Solid, other| {
        let keep = if other { Keep::Back } else { Keep::Front };
        split(x, by, keep).map_err(|e| format!("no cut: {e}"))
    };
    let (ka, kb) = (cut(a, b, other[0])?, cut(b, a, other[1])?);
    let made = join(&[&ka.body, &kb.body], &JoinOptions::default());
    Shape::of_body(
        made.map_err(|e| format!("the pieces do not join: {e}"))?
            .body,
    )
}

fn trim(c: &mut Call) -> Result<(), String> {
    let kinds = [GeometryKind::Curve, GeometryKind::Surface];
    let given = |i| input_shape(c, i, &kinds, |s| Ok((s.kind, s.solid.clone())));
    let ((ka, a), (kb, b)) = (given(0)?, given(1)?);
    let other = [c.option_bool("other_first"), c.option_bool("other_second")];
    if ka != kb {
        return Err("two curves or two surfaces are needed, not one of each".into());
    }
    let made = match ka {
        GeometryKind::Curve => trimmed_curves(&a, &b, other),
        _ => trimmed_surfaces(&a, &b, other),
    };
    set_shape(c, 0, made)
}

/// One side of a blend: a curve and, if given, the surface it lies on.
fn side<'a>(
    curve: &'a Chain,
    on: &'a [Geometry],
    tension: f64,
    flip: bool,
    asked: Continuity,
) -> BlendSide<'a> {
    let support = on.first().map(|g| &shape(g).solid);
    BlendSide {
        curve,
        // Without a surface there is nothing to be tangent to.
        continuity: support.map_or(Continuity::Point, |_| asked),
        support,
        tension,
        tension_end: None,
        flip,
        closing: None,
        form: Default::default(),
    }
}

fn blend(c: &mut Call) -> Result<(), String> {
    let (a, b) = (chain_of(c, 0)?, chain_of(c, 1)?);
    let (on_a, on_b) = (list_shapes(c, 2)?, list_shapes(c, 3)?);
    let asked = choice(
        c,
        "continuity",
        &[
            ("point", Continuity::Point),
            ("tangent", Continuity::Tangent),
            ("curvature", Continuity::Curvature),
        ],
    )?;
    let sides = [
        &side(&a, &on_a, c.num(4)?, c.option_bool("turn_first"), asked),
        &side(&b, &on_b, c.num(5)?, c.option_bool("turn_second"), asked),
    ];
    let made = blend_sides(sides, BlendSpec::Ratio).map_err(|e| format!("no blend: {e}"))?;
    set_shape(c, 0, Shape::new(GeometryKind::Surface, made, None))
}

// ---- The registry ----

fn tension(name: &'static str) -> PortSpec {
    let text = "How far it follows the curve or surface it leaves; 1 is usual.";
    port(name, T::Number, text).default(num(1.0))
}

fn yes_no(name: &'static str, summary: &'static str) -> OptionSpec {
    opt(name, Value::Bool(false), summary)
}

fn turns() -> [OptionSpec; 2] {
    [
        yes_no("turn_first", "Leave the first one the other way."),
        yes_no("turn_second", "Leave the second one the other way."),
    ]
}

fn continuity(summary: &'static str) -> OptionSpec {
    opt("continuity", Value::Text("tangent".into()), summary)
}

fn connect_node() -> NodeDef {
    let curve = |name, summary| port(name, T::Curve, summary);
    let at = |name, summary| list(name, T::Point, summary).optional();
    let [first, second] = turns();
    node(
        "curve.connect@1",
        "Connect curve",
        Group::Curves,
        "Joins two curves by a smooth one, from the ends nearest each other or from points on them.",
        vec![
            curve("a", "The first curve."),
            curve("b", "The second curve."),
            tension("tension_a"),
            tension("tension_b"),
            at("point_a", "A point on the first curve to start from."),
            at("point_b", "A point on the second curve to end at."),
        ],
        vec![curve("curve", "The connecting curve.")],
        vec![
            continuity("How it meets the curves: point, tangent or curvature."),
            yes_no("join", "Cut the curves there and give the whole."),
            first,
            second,
        ],
        connect,
    )
}

fn trim_node() -> NodeDef {
    let part = |name, summary| port(name, T::Geometry, summary);
    node(
        "geometry.trim@1",
        "Trim",
        Group::Surfaces,
        "Cuts two curves or two surfaces by each other and joins what is kept.",
        vec![
            part("a", "The first curve or surface."),
            part("b", "The second one."),
        ],
        vec![part("geometry", "The kept parts as one.")],
        vec![
            yes_no("other_first", "Keep the other part of the first."),
            yes_no("other_second", "Keep the other part of the second."),
        ],
        trim,
    )
}

fn blend_node() -> NodeDef {
    let on = |name, summary| list(name, T::Surface, summary).optional();
    let [first, second] = turns();
    node(
        "surface.blend@1",
        "Blend",
        Group::Surfaces,
        "Lays a surface between two curves, smooth with the surfaces they lie on.",
        vec![
            port("a", T::Curve, "The first curve."),
            port("b", T::Curve, "The second curve."),
            on("support_a", "The surface the first curve lies on."),
            on("support_b", "The surface the second curve lies on."),
            tension("tension_a"),
            tension("tension_b"),
        ],
        vec![port("surface", T::Surface, "The blend.")],
        vec![
            continuity("How it meets the surfaces: point, tangent or curvature."),
            first,
            second,
        ],
        blend,
    )
}

/// The blocks that join two curves or surfaces, for the part's registry.
pub fn join_nodes() -> Vec<NodeDef> {
    vec![connect_node(), trim_node(), blend_node()]
}
