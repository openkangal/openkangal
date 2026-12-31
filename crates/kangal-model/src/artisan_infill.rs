// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block that fills a body as a 3D printer does (docs/design/infill.md):
//! the walls the command Infill makes.

use crate::artisan_fields::{built, key_words, leaf_name, words, Mix};
use crate::artisan_nodes::{list, node, num, opt, port};
use crate::artisan_solids::choice;
use crate::implicit::infill::{Is, Walls, Within};
use crate::implicit::InfillPattern;
use glam::DVec3;
use kangal_artisan::hash::Fnv;
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{Value, ValueType as T};
use kangal_implicit::NodeId;

fn infill(c: &mut Call) -> Result<(), String> {
    let pattern = choice(c, "type", &InfillPattern::ALL.map(|p| (p.name(), p)))?;
    let [density, wall, cell, side, top, bottom] = [
        c.num(1)?,
        c.num(2)?,
        c.num(3)?,
        c.num(4)?,
        c.num(5)?,
        c.num(6)?,
    ];
    let refused = || key_words("err_gt_infill_values");
    if ![side, top, bottom]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
    {
        return Err(refused());
    }
    let cell = if cell > 0.0 {
        cell
    } else {
        pattern
            .cell_for(wall, density / 100.0)
            .ok_or_else(refused)?
    };
    if !(cell.is_finite() && wall > 0.0 && wall < cell) {
        return Err(refused());
    }
    let up = c
        .vec3(7)?
        .try_normalize()
        .ok_or("the build direction has no length")?;
    let turn = c.num(8)?;
    let mut m = Mix::default();
    let body = m.input(c, 0)?;
    let sizes = !c.list(9).is_empty();
    let wall_field = m.sizes(c, 9, wall)?;
    let bounds = (m.graph.bounds(body)).ok_or("the field has no end: intersect it with a body")?;
    // What the walls depend on names them: the outline is that of the body.
    let mut h = Fnv::new();
    h.u64(m.hash());
    let of_body = h.finish();
    h.str(pattern.name());
    for v in [cell, wall, up.x, up.y, up.z, turn] {
        h.f64(v);
    }
    let name = |kind: &str| leaf_name(kind, h.clone().finish());
    let source = m.graph.clone();
    let within = Within {
        graph: &source,
        root: body,
        bounds,
        is: Is::Hash(of_body),
    };
    let walls = Walls {
        pattern,
        cell,
        wall,
        up,
        turn,
    };
    let said = |f: crate::body::Failure| words(&f);
    let leaf = m.leaf(within.walls(name("infill"), &walls).map_err(said)?);
    let filling = if sizes {
        let less = built(m.graph.constant(-0.5))?;
        let half = built(m.graph.mul_nodes(wall_field, less))?;
        built(m.graph.add_nodes(leaf, half))?
    } else if matches!(pattern, InfillPattern::Rings | InfillPattern::Spiral) {
        let less = built(m.graph.constant(-0.5 * wall))?;
        built(m.graph.add_nodes(leaf, less))?
    } else {
        built(m.graph.offset(leaf, 0.5 * wall))?
    };
    let mut root = built(m.graph.intersection(filling, body))?;
    let mut skins: Vec<NodeId> = Vec::new();
    if side > 0.0 && side == top && side == bottom {
        skins.push(built(m.graph.shell(body, side))?);
    } else {
        if side > 0.0 {
            let depth = m.leaf(within.depth(name("depth"), &walls).map_err(said)?);
            let less = built(m.graph.constant(-side))?;
            let under = built(m.graph.add_nodes(depth, less))?;
            skins.push(built(m.graph.intersection(under, body))?);
        }
        for (size, way) in [(top, -up), (bottom, up)] {
            if size > 0.0 {
                let moved = built(m.graph.translate(body, way * size))?;
                skins.push(built(m.graph.difference(body, moved))?);
            }
        }
    }
    for skin in skins {
        root = built(m.graph.union(root, skin))?;
    }
    c.set(1, num(cell));
    m.give(c, 0, root)
}

/// The blocks of this file, for the part's registry.
pub fn infill_nodes() -> Vec<NodeDef> {
    let length = |name, v: f64, summary| port(name, T::Number, summary).default(num(v));
    vec![node(
        "field.infill@1",
        "Infill",
        Group::Fields,
        "Fills a body as a 3D printer does, with walls or branches along a build direction and a skin, as Infill does.",
        vec![
            port("field", T::Field, "The body or field that is filled."),
            length("density", 20.0, "How much of the inside is wall, in percent."),
            length("wall", 1.0, "The thickness of the walls, in mm."),
            length("cell", 0.0, "The size of a cell, in mm, instead of the density (0: the density counts)."),
            length("side", 2.0, "The solid skin at the sides, in mm."),
            length("top", 2.0, "The solid skin at the top, in mm along the build direction."),
            length("bottom", 2.0, "The solid skin at the bottom, in mm along the build direction."),
            port("direction", T::Vector, "The build direction.").default(Value::Vector(DVec3::Z)),
            length("turn", 0.0, "How far the walls are turned about it, in radians."),
            list("sizes", T::Field, "A field that gives the wall at every place, instead of one number.").optional(),
        ],
        vec![
            port("field", T::Field, "The filled body."),
            port("cell", T::Number, "The size of a cell, in mm."),
        ],
        vec![opt(
            "type",
            Value::Text("honeycomb".into()),
            "lines, grid, triangles, triangles_hexagons, honeycomb, wavy, cross, corner_cubes, quarter_cubes, space_honeycomb, rings, spiral or tree.",
        )],
        infill,
    )]
}
