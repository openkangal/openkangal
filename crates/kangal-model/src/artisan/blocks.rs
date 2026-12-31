// SPDX-License-Identifier: AGPL-3.0-or-later
//! The node types of the part (docs/design/artisan-core.md §9): a parameter,
//! an expression, and those the areas of the program add.

use super::*;
use crate::i18n::Lang;
use crate::params::{ParamId, ParamKind};
use kangal_artisan::node::{Access, Call, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::ValueType;
use std::sync::OnceLock;

fn run_parameter(c: &mut Call) -> Result<(), String> {
    match c.value(0)? {
        // The update writes why it has no value.
        Value::Text(why) => Err(why.clone()),
        v => {
            let x = v
                .as_number()
                .ok_or_else(|| format!("the parameter gives {v}, not a number"))?;
            if !x.is_finite() {
                return Err("the parameter is not a finite number".into());
            }
            c.set(0, Value::Number(x));
            Ok(())
        }
    }
}

/// The input names of the expression node.
const EXPRESSION_INPUTS: [&str; 4] = ["a", "b", "c", "d"];

fn input_ref(i: usize) -> ParamRef {
    ParamRef::User(ParamId(u64::MAX - i as u64))
}

fn run_expression(c: &mut Call) -> Result<(), String> {
    let text = c.option_text("expression");
    let resolve = |name: &str| {
        EXPRESSION_INPUTS
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name.trim()))
            .map(input_ref)
    };
    let e = expr::parse(&text, &resolve).map_err(|e| e.text(Lang::En))?;
    let mut values = [0.0; 4];
    for (i, v) in values.iter_mut().enumerate() {
        *v = c.num(i)?;
    }
    let value = |r: &ParamRef| {
        (0..4)
            .find(|&i| input_ref(i) == *r)
            .map(|i| (values[i], ParamKind::Real))
            .ok_or_else(|| expr::FormulaError::Missing(expr::stored_ref(r)))
    };
    let q = expr::eval(&e, &value, expr::BareUnits::FORMULA).map_err(|e| e.text(Lang::En))?;
    // `eval` refuses a value that is not finite; kept here so no change
    // there lets one into the part.
    if !q.v.is_finite() {
        return Err("the formula's value is not a finite number".into());
    }
    c.set(0, Value::Number(q.v));
    Ok(())
}

fn part_nodes() -> Vec<NodeDef> {
    let number = |name, summary| {
        PortSpec::new(name, ValueType::Number, Access::Item, summary).default(Value::Number(0.0))
    };
    let mut nodes = vec![
        NodeDef {
            id: PARAMETER,
            title: "Part parameter",
            summary: "Gives the value of a parameter of the part: mm for a length, radians for an angle.",
            group: Group::Input,
            inputs: vec![PortSpec::new(
                "value",
                ValueType::Any,
                Access::Item,
                "Filled in from the part at each update.",
            )],
            outputs: vec![PortSpec::new(
                "value",
                ValueType::Number,
                Access::Item,
                "The parameter's value.",
            )],
            options: vec![OptionSpec {
                name: "parameter",
                default: Value::Text(String::new()),
                summary: "The parameter, by name (Length.1, Pad.1\\FirstLimit\\Length); kept by reference, so a rename does not break it.",
            }],
            run: run_parameter,
        },
        NodeDef {
            id: EXPRESSION,
            title: "Expression",
            summary: "Evaluates a formula of a, b, c and d in the part's formula language (sqrt, sin, min, units...).",
            group: Group::Maths,
            inputs: EXPRESSION_INPUTS
                .iter()
                .map(|n| number(*n, "A number the formula reads."))
                .collect(),
            outputs: vec![PortSpec::new(
                "result",
                ValueType::Number,
                Access::Item,
                "The formula's value (mm, radians or a number).",
            )],
            options: vec![OptionSpec {
                name: "expression",
                default: Value::Text("a".into()),
                summary: "The formula: a * 2 + b, sqrt(a^2 + b^2), ... A number typed without unit in sin or cos is in degrees, as in every formula; the inputs a to d are plain numbers, so give them a unit there: sin(a * 1deg), cos(b * 1rad).",
            }],
            run: run_expression,
        },
    ];
    nodes.push(crate::artisan_dimension::dimension_node());
    nodes.extend(crate::artisan_part::part_geometry_nodes());
    nodes.extend(crate::artisan_nodes::geometry_nodes());
    nodes.extend(crate::artisan_curves::curve_tool_nodes());
    nodes.extend(crate::artisan_surfaces::surface_nodes());
    nodes.extend(crate::artisan_topology::topology_nodes());
    nodes.extend(crate::artisan_solids::solid_nodes());
    nodes.extend(crate::artisan_features::feature_nodes());
    nodes.extend(crate::artisan_shapes::shape_nodes());
    nodes.extend(crate::artisan_cuts::cut_and_join_nodes());
    nodes.extend(crate::artisan_joins::join_nodes());
    nodes.extend(crate::artisan_pieces::piece_nodes());
    nodes.extend(crate::artisan_rounds::round_nodes());
    nodes.extend(crate::artisan_deform::deform_nodes());
    nodes.extend(crate::artisan_evaluate::evaluate_nodes());
    nodes.extend(crate::artisan_meetings::meeting_nodes());
    nodes.extend(crate::artisan_text::text_nodes());
    nodes.extend(crate::artisan_table_curve::table_curve_nodes());
    nodes.extend(crate::artisan_field_blocks::field_nodes());
    nodes.extend(crate::artisan_infill::infill_nodes());
    nodes.extend(crate::artisan_mesh_blocks::mesh_nodes());
    nodes.extend(crate::artisan_texture::texture_nodes());
    nodes
}

static OFFERED: OnceLock<Vec<NodeDef>> = OnceLock::new();

/// Node types from outside the program (plugins), given once at its start,
/// before the first graph is read. Ids that are not well formed, that are
/// taken or that stand twice must be left out by the caller.
pub fn offer_nodes(nodes: Vec<NodeDef>) -> bool {
    OFFERED.set(nodes).is_ok()
}

/// Every node type of the part: the engine's, the two above and the
/// geometry nodes.
pub fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(|| {
        let mut r = Registry::standard();
        for d in part_nodes() {
            r.add(d);
        }
        let cluster = crate::artisan_cluster::cluster_node();
        r.add_shaped(cluster, crate::artisan_cluster::shape);
        crate::item::block::register(&mut r);
        crate::artisan_macro::register(&mut r);
        for d in OFFERED.get().into_iter().flatten() {
            r.add(d.clone());
        }
        r
    })
}
