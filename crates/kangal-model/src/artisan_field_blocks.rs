// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks of Generative Texture (docs/design/artisan-core.md §20): fills,
//! walls, offsets, booleans and voxel grids of fields, and sizes that change
//! from place to place. They build the expressions the commands of the same
//! names write.

use crate::artisan_fields::{built, key_words, leaf_name, words, Mix};
use crate::artisan_nodes::{list, node, num, opt, port};
use crate::artisan_solids::choice;
use crate::implicit::grids::{check_reach, sample};
use glam::DVec3;
use kangal_artisan::hash::Fnv;
use kangal_artisan::node::{Call, Group, NodeDef, PortSpec};
use kangal_artisan::{Value, ValueType as T};
use kangal_implicit::texture::VoronoiCells;
use kangal_implicit::{CellGrading, GridLeaf, LatticeKind, NodeId, Tape, TpmsKind};
use std::sync::Arc;

/// `filling` inside `body`, with a solid skin of `skin` when that is over 0.
fn filled(m: &mut Mix, body: NodeId, filling: NodeId, skin: f64) -> Result<NodeId, String> {
    let inside = built(m.graph.intersection(filling, body))?;
    if skin <= 0.0 {
        return Ok(inside);
    }
    let wall = built(m.graph.shell(body, skin))?;
    built(m.graph.union(inside, wall))
}

fn tpms(c: &mut Call) -> Result<(), String> {
    let kind = choice(c, "type", &TpmsKind::ALL.map(|k| (k.name(), k)))?;
    let mut m = Mix::default();
    let body = m.input(c, 0)?;
    let wall = m.sizes(c, 4, c.num(2)?)?;
    let cell = CellGrading::constant(c.num(1)?);
    let sheet = built(m.graph.tpms_graded(kind, cell, wall))?;
    let root = filled(&mut m, body, sheet, c.num(3)?)?;
    m.give(c, 0, root)
}

fn lattice(c: &mut Call) -> Result<(), String> {
    let kind = choice(c, "type", &LatticeKind::ALL.map(|k| (k.name(), k)))?;
    let mut m = Mix::default();
    let body = m.input(c, 0)?;
    let radius = m.sizes(c, 5, c.num(2)?)?;
    let struts = built(m.graph.lattice(kind, c.num(1)?, radius, c.num(4)?))?;
    let root = filled(&mut m, body, struts, c.num(3)?)?;
    m.give(c, 0, root)
}

fn voronoi(c: &mut Call) -> Result<(), String> {
    let (cell, wall, seed) = (c.num(1)?, c.num(2)?, c.int(4)?);
    if !(cell.is_finite() && wall > 0.0 && wall < cell) {
        return Err(key_words("err_gt_voronoi_values"));
    }
    let seed = u64::try_from(seed).map_err(|_| "the seed must not be below 0")?;
    let mut h = Fnv::new();
    h.f64(cell);
    h.f64(wall);
    h.u64(seed);
    let name = leaf_name("voronoi", h.finish());
    let mut m = Mix::default();
    let body = m.input(c, 0)?;
    let cells = m.leaf(Arc::new(VoronoiCells::new(name, cell, wall, seed)));
    let root = filled(&mut m, body, cells, c.num(3)?)?;
    m.give(c, 0, root)
}

fn shell(c: &mut Call) -> Result<(), String> {
    let mut m = Mix::default();
    let body = m.input(c, 0)?;
    let root = if c.list(2).is_empty() {
        built(m.graph.shell(body, c.num(1)?))?
    } else {
        let sizes = m.sizes(c, 2, 0.0)?;
        built(m.graph.shell_field(body, sizes))?
    };
    m.give(c, 0, root)
}

fn offset(c: &mut Call) -> Result<(), String> {
    let mut m = Mix::default();
    let body = m.input(c, 0)?;
    let root = built(m.graph.offset(body, c.num(1)?))?;
    m.give(c, 0, root)
}

#[derive(Clone, Copy)]
enum Op {
    Union,
    Difference,
    Intersection,
}

fn boolean(c: &mut Call) -> Result<(), String> {
    let op = choice(
        c,
        "operation",
        &[
            ("union", Op::Union),
            ("difference", Op::Difference),
            ("intersection", Op::Intersection),
        ],
    )?;
    let blend = c.num(2)?;
    let mut m = Mix::default();
    let mut root = m.input(c, 0)?;
    for tool in c.list(1) {
        let tool = m.take(&tool)?;
        root = built(match op {
            Op::Union if blend > 0.0 => m.graph.smooth_union(root, tool, blend),
            Op::Union => m.graph.union(root, tool),
            Op::Difference if blend > 0.0 => m.graph.smooth_difference(root, tool, blend),
            Op::Difference => m.graph.difference(root, tool),
            Op::Intersection => m.graph.intersection(root, tool),
        })?;
    }
    if blend > 0.0 && matches!(op, Op::Intersection) {
        c.warn("an intersection is not blended");
    }
    m.give(c, 0, root)
}

fn grid(c: &mut Call) -> Result<(), String> {
    let (voxel, band) = (c.num(1)?, c.num(2)?);
    let mut m = Mix::default();
    let root = m.input(c, 0)?;
    let bounds = m
        .graph
        .bounds(root)
        .ok_or("the field has no end: intersect it with a body first")?;
    check_reach(&m.graph, root).map_err(|f| words(&f))?;
    let made = sample(&m.graph, root, bounds, voxel, band).map_err(|f| words(&f))?;
    let mut h = Fnv::new();
    h.str(&m.graph.to_json(root).unwrap_or_default());
    h.f64(voxel);
    h.f64(band);
    let name = leaf_name("grid", h.finish());
    let mut out = Mix::default();
    let root = out.leaf(Arc::new(GridLeaf::distance(name, made)));
    out.give(c, 0, root)
}

/// Sizes that follow how far a place is from something.
fn near_sizes(c: &mut Call) -> Result<(), String> {
    let mut m = Mix::default();
    let body = m.input(c, 0)?;
    let away = built(m.graph.distance_to(body))?;
    let range = c.num(3)?;
    if !(range.is_finite() && range > 0.0) {
        return Err(format!("the range must be above zero (it is {range})"));
    }
    let root = built(m.graph.ramp(away, [0.0, range], [c.num(1)?, c.num(2)?]))?;
    m.give(c, 0, root)
}

/// Sizes that change along a line.
fn line_sizes(c: &mut Call) -> Result<(), String> {
    let (a, b) = (c.vec3(0)?, c.vec3(1)?);
    let length = a.distance(b);
    if length <= kangal_kernel::tol::LINEAR {
        return Err("the line needs two different points".into());
    }
    let mut m = Mix::default();
    let along = built(m.graph.axis(a, b - a))?;
    let root = built(m.graph.ramp(along, [0.0, length], [c.num(2)?, c.num(3)?]))?;
    m.give(c, 0, root)
}

fn values(c: &mut Call) -> Result<(), String> {
    let mut m = Mix::default();
    let root = m.input(c, 0)?;
    let tape = built(Tape::new(&m.graph, root))?;
    let mut eval = kangal_implicit::GradEval::new();
    let (mut numbers, mut slopes) = (Vec::new(), Vec::new());
    for p in c.list(1) {
        let Value::Point(p) = p else {
            return Err("places are points".into());
        };
        let (v, g) = eval.eval(&tape, p);
        numbers.push(num(v));
        slopes.push(Value::Vector(if g.is_finite() { g } else { DVec3::ZERO }));
    }
    c.set_list(0, numbers);
    c.set_list(1, slopes);
    Ok(())
}

// ---- The registry ----

fn length(name: &'static str, v: f64, summary: &'static str) -> PortSpec {
    port(name, T::Number, summary).default(num(v))
}

fn field_in(summary: &'static str) -> PortSpec {
    port("field", T::Field, summary)
}

fn field_out(summary: &'static str) -> Vec<PortSpec> {
    vec![port("field", T::Field, summary)]
}

fn sizes_in(summary: &'static str) -> PortSpec {
    list("sizes", T::Field, summary).optional()
}

fn filled_body() -> PortSpec {
    field_in("The body or field that is filled.")
}

fn fill_nodes() -> Vec<NodeDef> {
    let g = Group::Fields;
    let skin = || {
        length(
            "skin",
            2.0,
            "A solid skin inside the surface, in mm (0: none).",
        )
    };
    vec![
        node(
            "field.tpms@1",
            "TPMS fill",
            g,
            "Fills a body with a wavy wall that repeats in all directions, as TPMS Fill does.",
            vec![
                filled_body(),
                length("cell", 10.0, "The size of a cell, in mm."),
                length("wall", 1.0, "The thickness of the wall, in mm."),
                skin(),
                sizes_in("A field that gives the wall at every place, instead of one number."),
            ],
            field_out("The filled body."),
            vec![opt(
                "type",
                Value::Text("gyroid".into()),
                "The wall: gyroid, schwarz_p, diamond, iwp, neovius or frd.",
            )],
            tpms,
        ),
        node(
            "field.lattice@1",
            "Lattice fill",
            g,
            "Fills a body with struts that repeat in all directions, as Lattice Fill does.",
            vec![
                filled_body(),
                length("cell", 10.0, "The size of a cell, in mm."),
                length("radius", 1.0, "The radius of a strut, in mm."),
                skin(),
                length(
                    "blend",
                    0.0,
                    "How far the struts run into each other, in mm.",
                ),
                sizes_in("A field that gives the radius at every place, instead of one number."),
            ],
            field_out("The filled body."),
            vec![opt(
                "type",
                Value::Text("octet".into()),
                "The cell: cubic, bcc, fcc, octet or kelvin.",
            )],
            lattice,
        ),
        node(
            "field.voronoi@1",
            "Voronoi fill",
            g,
            "Fills a body with walls between scattered points, as Voronoi Fill does.",
            vec![
                filled_body(),
                length("cell", 10.0, "How far the points are apart, in mm."),
                length("wall", 1.0, "The thickness of the walls, in mm."),
                skin(),
                port(
                    "seed",
                    T::Integer,
                    "Another number scatters the points anew.",
                )
                .default(Value::Integer(1)),
            ],
            field_out("The filled body."),
            vec![],
            voronoi,
        ),
    ]
}

fn change_nodes() -> Vec<NodeDef> {
    let g = Group::Fields;
    vec![
        node(
            "field.shell@1",
            "Shell field",
            g,
            "Keeps a wall inside the surface of a body or field.",
            vec![
                field_in("The body or field."),
                length("thickness", 2.0, "The wall, in mm."),
                sizes_in("A field that gives the wall at every place, instead of one number."),
            ],
            field_out("The wall."),
            vec![],
            shell,
        ),
        node(
            "field.offset@1",
            "Offset field",
            g,
            "Grows a body or field on all sides, or shrinks it below zero.",
            vec![
                field_in("The body or field."),
                length("distance", 1.0, "How far, in mm."),
            ],
            field_out("The grown field."),
            vec![],
            offset,
        ),
        node(
            "field.boolean@1",
            "Field boolean",
            g,
            "Joins fields and bodies, cuts them from each other or keeps what they share, with a blend if wanted.",
            vec![
                field_in("The first body or field."),
                list("tools", T::Field, "The others, one after the other."),
                length("blend", 0.0, "How softly they run into each other, in mm."),
            ],
            field_out("The result."),
            vec![opt(
                "operation",
                Value::Text("union".into()),
                "union, difference or intersection.",
            )],
            boolean,
        ),
        node(
            "field.grid@1",
            "Voxel grid",
            g,
            "Samples a body or field into voxels, so that what follows is quick and its walls are even, as Voxel Grid does.",
            vec![
                field_in("The body or field."),
                length("voxel", 1.0, "The side of a voxel, in mm."),
                length("band", 0.0, "How far from the surface distances are kept, in mm (0: four voxels)."),
            ],
            field_out("The sampled field."),
            vec![],
            grid,
        ),
    ]
}

fn size_nodes() -> Vec<NodeDef> {
    let g = Group::Fields;
    vec![
        node(
            "field.sizes_near@1",
            "Sizes by distance",
            g,
            "Gives a size that changes with the distance from the surface of a body or field, for walls and struts.",
            vec![
                field_in("The body or field the distance is taken from."),
                length("near", 2.0, "The size at its surface."),
                length("far", 1.0, "The size beyond the range."),
                length("range", 10.0, "Where the second size is reached, in mm."),
            ],
            field_out("The size at every place."),
            vec![],
            near_sizes,
        ),
        node(
            "field.sizes_along@1",
            "Sizes along a line",
            g,
            "Gives a size that changes from one point to another and is the same across, for walls and struts.",
            vec![
                port("start", T::Point, "Where the first size holds.")
                    .default(Value::Point(DVec3::ZERO)),
                port("end", T::Point, "Where the second size holds.")
                    .default(Value::Point(DVec3::Z * 100.0)),
                length("first", 1.0, "The size at the start and before it."),
                length("last", 2.0, "The size at the end and beyond it."),
            ],
            field_out("The size at every place."),
            vec![],
            line_sizes,
        ),
        node(
            "field.values@1",
            "Field values",
            g,
            "Reads a field at points: below zero inside a body, and how it changes there.",
            vec![
                field_in("The body or field."),
                list("points", T::Point, "The places."),
            ],
            vec![
                list("values", T::Number, "The value at each point."),
                list("slopes", T::Vector, "Where the value grows, and how fast."),
            ],
            vec![],
            values,
        ),
    ]
}

/// The blocks of this file, for the part's registry.
pub fn field_nodes() -> Vec<NodeDef> {
    let mut out = fill_nodes();
    out.extend(change_nodes());
    out.extend(size_nodes());
    out
}
