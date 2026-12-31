// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fills of a 3D printer (docs/design/infill.md): a pattern of walls or
//! branches inside a body, with a skin at the sides, the top and the bottom.
//!
//! An infill is a [`Generator::Graph`] whose document names its pattern in the
//! member `infill`; the expression is written from the parameters like that of
//! any generator. Whoever edits the expression by hand gets a graph of their
//! own.

use super::{document, fill, leaf_name, p, raw, Grade, ImplicitBody, Input, Param};
use crate::body::Failure;
use crate::doc::FeatureId;
use glam::DVec3;
use kangal_implicit::infill::{Axes, Depth, Infill, Outline, OutlineError, Tree};
pub use kangal_implicit::InfillPattern;
use kangal_implicit::{DistanceLeaf, Graph, NodeId, Tape};
use serde_json::{json, Value};
use std::any::Any;
use std::sync::{Arc, Mutex};

/// The share of the inside that is wall, percent; 0: `Cell` says it.
pub const DENSITY: &str = "Density";
/// The walls are turned about the build direction by this, radians.
pub const TURN: &str = "Turn";
/// The skins, mm.
pub const SKINS: [&str; 3] = ["SkinSide", "SkinTop", "SkinBottom"];
/// The wall at the surface, and how far in it takes to become `Wall`; 0: the
/// wall does not change with the depth.
pub const WALL_NEAR: &str = "WallNear";
pub const NEAR: &str = "Near";

/// What a leaf name of a pattern begins with, and the leaf of the depth under
/// the outline.
pub(super) const WALLS_LEAF: &str = "infill:";
const DEPTH_LEAF: &str = "infill-depth";
/// Values that follow from the parameters and the build direction: half a
/// wall, the way down by the top skin and up by the bottom skin, less half a
/// wall and less the skin at the sides (added to what is no distance).
const DERIVED: [&str; 9] = [
    "@half", "@tx", "@ty", "@tz", "@bx", "@by", "@bz", "@less", "@side",
];

impl ImplicitBody {
    /// `input` filled with `pattern` to `density` percent, walls of `wall`
    /// and a skin of `skin` all round.
    pub fn infill(
        pattern: InfillPattern,
        input: Option<FeatureId>,
        density: f64,
        wall: f64,
        skin: f64,
    ) -> ImplicitBody {
        let params = [
            (DENSITY, density),
            ("Cell", 10.0),
            ("Wall", wall),
            (SKINS[0], skin),
            (SKINS[1], skin),
            (SKINS[2], skin),
            (TURN, 0.0),
        ];
        let param = |(name, value): (&str, f64)| Param {
            name: name.to_string(),
            value,
        };
        let params = params.map(param).to_vec();
        let mut b = ImplicitBody::graph(String::new(), input.into_iter().collect(), params);
        b.set_infill(pattern);
        b
    }

    /// The pattern, if the feature is an infill.
    pub fn infill_pattern(&self) -> Option<InfillPattern> {
        if self.generator != super::Generator::Graph {
            return None;
        }
        let from = self.graph.split_once("\"infill\":\"")?.1;
        InfillPattern::from_name(from.split_once('"')?.0)
    }

    /// The feature with an expression of its own: no dialog writes it again.
    pub fn by_hand(mut self) -> ImplicitBody {
        if let Some(pattern) = self.infill_pattern() {
            let mark = format!("\"infill\":\"{}\",", pattern.name());
            self.graph = self.graph.replacen(&mark, "", 1);
        }
        self
    }

    /// Writes the expression of `pattern`.
    pub fn set_infill(&mut self, pattern: InfillPattern) {
        let text = document(self.infill_nodes(pattern));
        // The name of the pattern beside the format, for whoever opens the
        // dialog again.
        let mark = format!("{{\"infill\":\"{}\",", pattern.name());
        self.graph = text.replacen('{', &mark, 1);
    }

    fn infill_nodes(&self, pattern: InfillPattern) -> Vec<Value> {
        let get = |n: &str| self.param(n).unwrap_or(0.0);
        let mut nodes = vec![json!({"op": "leaf@1", "name": leaf_name(0)})];
        let walls = json!({"op": "leaf@1", "name": format!("{WALLS_LEAF}{}", pattern.name())});
        let push = |nodes: &mut Vec<Value>, v: Value| {
            nodes.push(v);
            nodes.len() - 1
        };
        let near = get(NEAR) > 0.0;
        if self.grading.thickness == Grade::Constant && !near {
            let at = push(&mut nodes, walls);
            if matches!(pattern, InfillPattern::Rings | InfillPattern::Spiral) {
                let less = push(&mut nodes, json!({"op": "const@1", "value": p(DERIVED[7])}));
                nodes.push(json!({"op": "add@1", "a": at, "b": less}));
            } else {
                nodes.push(json!({"op": "offset@1", "a": at, "distance": p(DERIVED[0])}));
            }
        } else {
            let wall = if near {
                let depth = push(&mut nodes, json!({"op": "distance@1", "a": 0}));
                let held = json!({"op": "clamp@1", "a": depth, "lo": 0.0, "hi": p(NEAR)});
                let held = push(&mut nodes, held);
                let to = [p(WALL_NEAR), p("Wall")];
                push(
                    &mut nodes,
                    json!({"op": "remap@1", "a": held, "from": [0.0, p(NEAR)], "to": to}),
                )
            } else {
                self.graded(&mut nodes, "Wall")
            };
            let less = push(&mut nodes, json!({"op": "const@1", "value": -0.5}));
            let half = push(&mut nodes, json!({"op": "mul@1", "a": wall, "b": less}));
            let at = push(&mut nodes, walls);
            nodes.push(json!({"op": "add@1", "a": at, "b": half}));
        }
        let mut nodes = fill(nodes, false, &self.keep_out);
        for skin in self.skin_nodes(&mut nodes) {
            let filled = nodes.len() - 1;
            nodes.push(json!({"op": "union@1", "a": filled, "b": skin}));
        }
        nodes
    }

    /// The nodes of the skins, not joined yet. The last node stays the last:
    /// they are put before it.
    pub(super) fn skin_nodes(&self, nodes: &mut Vec<Value>) -> Vec<usize> {
        let [side, top, bottom] = SKINS.map(|n| self.param(n).unwrap_or(0.0));
        let last = nodes.pop().unwrap_or_default();
        let mut skins = Vec::new();
        let mut push = |v: Value| {
            nodes.push(v);
            nodes.len() - 1
        };
        if side > 0.0 && side == top && side == bottom {
            skins.push(push(
                json!({"op": "shell@1", "a": 0, "thickness": p(SKINS[0])}),
            ));
        } else {
            if side > 0.0 {
                let depth = push(json!({"op": "leaf@1", "name": DEPTH_LEAF}));
                let less = push(json!({"op": "const@1", "value": p(DERIVED[8])}));
                let under = push(json!({"op": "add@1", "a": depth, "b": less}));
                skins.push(push(json!({"op": "intersection@1", "a": under, "b": 0})));
            }
            // Under the top is what a move down by the skin does not cover.
            for (size, way) in [(top, 1), (bottom, 4)] {
                if size > 0.0 {
                    let by = [0, 1, 2].map(|k| p(DERIVED[way + k]));
                    let moved = push(json!({"op": "translate@1", "a": 0, "by": by}));
                    skins.push(push(json!({"op": "difference@1", "a": 0, "b": moved})));
                }
            }
        }
        nodes.push(last);
        skins
    }

    /// The cell in use, mm.
    pub fn infill_cell(&self) -> Option<f64> {
        self.cell_of(self.infill_pattern()?)
    }

    fn cell_of(&self, pattern: InfillPattern) -> Option<f64> {
        let (cell, wall) = (self.param("Cell")?, self.param("Wall")?);
        let density = self.param(DENSITY).unwrap_or(0.0);
        let cell = if density == 0.0 {
            cell
        } else {
            pattern.cell_for(wall, density / 100.0)?
        };
        (cell.is_finite() && wall > 0.0 && wall < cell).then_some(cell)
    }

    /// The value of a derived parameter, with `up` the build direction.
    pub(super) fn infill_param(&self, name: &str, up: DVec3) -> Option<f64> {
        let get = |n: &str| self.param(n).unwrap_or(0.0);
        let at = DERIVED.iter().position(|d| *d == name)?;
        Some(match at {
            0 => 0.5 * get("Wall"),
            1..=3 => -get(SKINS[1]) * up[at - 1],
            4..=6 => get(SKINS[2]) * up[at - 4],
            7 => -0.5 * get("Wall"),
            _ => -get(SKINS[0]),
        })
    }
}

/// What a fill is made in: the expression of the body and what tells it from
/// others.
pub(crate) struct Within<'a> {
    pub graph: &'a Graph,
    pub root: NodeId,
    pub bounds: (DVec3, DVec3),
    pub is: Is,
}

/// What a body is remembered by.
#[derive(Clone)]
pub(crate) enum Is {
    /// The address of what is held here, which therefore stays its own.
    Held(usize, #[allow(dead_code)] Arc<dyn Any + Send + Sync>),
    Hash(u64),
}

impl Is {
    pub fn held<T: Any + Send + Sync>(of: &Arc<T>) -> Is {
        Is::Held(super::leaf_key(of), of.clone())
    }

    /// What an input is made of.
    pub(super) fn of(input: &Input) -> Result<Is, Failure> {
        match input {
            Input::Leaf(_, body) => Ok(Is::held(body)),
            Input::Field(made) => Ok(Is::held(made)),
            Input::Mesh(_) => Err("err_gt_mesh_input".into()),
        }
    }

    pub fn same(&self, other: &Is) -> bool {
        match (self, other) {
            (Is::Held(a, _), Is::Held(b, _)) => a == b,
            (Is::Hash(a), Is::Hash(b)) => a == b,
            _ => false,
        }
    }
}

/// How the walls stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Walls {
    pub pattern: InfillPattern,
    pub cell: f64,
    pub wall: f64,
    pub up: DVec3,
    pub turn: f64,
}

/// The outlines and trees made last: the dialog, its OK and the update ask
/// for the same, and most changes of a value keep the outline.
struct Last {
    is: Is,
    axes: Axes,
    outline: Arc<Outline>,
    tree: Option<(f64, f64, Arc<Tree>)>,
}

static LAST: Mutex<Vec<Last>> = Mutex::new(Vec::new());

pub(super) fn forget() {
    super::last::take(&LAST);
}

const REMEMBERED: usize = 4;

fn stopped() -> bool {
    kangal_kernel::interrupt::stopped()
}

impl Within<'_> {
    fn axes(&self, w: &Walls) -> Axes {
        Axes::of_box(self.bounds.0, self.bounds.1, w.up, w.turn)
    }

    fn tape(&self) -> Result<Tape, Failure> {
        Tape::new(self.graph, self.root).map_err(|e| raw("err_gt_graph", e.to_string()))
    }

    /// The body in layers along the build direction.
    pub fn outline(&self, w: &Walls) -> Result<Arc<Outline>, Failure> {
        let axes = self.axes(w);
        if let Ok(last) = LAST.lock() {
            if let Some(own) = last.iter().find(|l| l.is.same(&self.is) && l.axes == axes) {
                return Ok(own.outline.clone());
            }
        }
        let tape = self.tape()?;
        let distance = self.graph.kind(self.root).is_some_and(|k| k.is_distance());
        let made = Outline::new(axes, self.bounds, distance, &|q| tape.eval(q), &stopped);
        let outline = Arc::new(made.map_err(|e| match e {
            OutlineError::Empty => Failure::from("err_gt_empty"),
            OutlineError::Stopped => raw("err_gt_infill", e.to_string()),
        })?);
        if let Ok(mut last) = LAST.lock() {
            last.truncate(REMEMBERED - 1);
            last.insert(
                0,
                Last {
                    is: self.is.clone(),
                    axes,
                    outline: outline.clone(),
                    tree: None,
                },
            );
        }
        Ok(outline)
    }

    fn tree(&self, w: &Walls) -> Result<Arc<Tree>, Failure> {
        let outline = self.outline(w)?;
        let own = |l: &&mut Last| Arc::ptr_eq(&l.outline, &outline);
        if let Ok(mut last) = LAST.lock() {
            if let Some((cell, wall, tree)) = last.iter_mut().find(own).and_then(|l| l.tree.clone())
            {
                if (cell, wall) == (w.cell, w.wall) {
                    return Ok(tree);
                }
            }
        }
        let (tape, axes) = (self.tape()?, *outline.axes());
        let value = |q: DVec3| tape.eval(axes.world(q));
        let tree = Tree::new(&outline, self.bounds, w.cell, w.wall, &value, &stopped)
            .map_err(|e| raw("err_gt_infill", e.to_string()))?;
        let tree = Arc::new(tree);
        if let Ok(mut last) = LAST.lock() {
            if let Some(l) = last.iter_mut().find(own) {
                l.tree = Some((w.cell, w.wall, tree.clone()));
            }
        }
        Ok(tree)
    }

    /// The leaf `name`: how far a place is from the middle of a wall.
    pub fn walls(&self, name: String, w: &Walls) -> Result<Arc<dyn DistanceLeaf>, Failure> {
        let (pattern, cell) = (w.pattern, w.cell);
        Ok(Arc::new(match pattern {
            InfillPattern::Tree => Infill::of_tree(name, cell, self.axes(w), self.tree(w)?),
            _ if pattern.reads_outline() => Infill::within(name, pattern, cell, self.outline(w)?),
            _ => Infill::new(name, pattern, cell, self.axes(w)),
        }))
    }

    /// The leaf `name`: how deep a place lies under the outline.
    pub fn depth(&self, name: String, w: &Walls) -> Result<Arc<dyn DistanceLeaf>, Failure> {
        Ok(Arc::new(Depth::new(name, self.outline(w)?)))
    }
}

/// The leaves an expression with infill walls reads.
#[derive(Default)]
pub(super) struct Leaves {
    walls: Option<Arc<dyn DistanceLeaf>>,
    depth: Option<Arc<dyn DistanceLeaf>>,
}

impl Leaves {
    pub fn get(&self, name: &str) -> Option<Arc<dyn DistanceLeaf>> {
        if name == DEPTH_LEAF {
            return self.depth.clone();
        }
        self.walls.clone().filter(|w| w.name() == name)
    }
}

/// What a fill is made in, from the input; `own` holds the expression of a
/// solid.
pub(super) fn within<'a>(
    input: Option<&'a Input>,
    own: &'a mut Graph,
) -> Result<Within<'a>, Failure> {
    let from = input.ok_or("err_gt_missing")?;
    let is = Is::of(from)?;
    match from {
        Input::Leaf(leaf, _) => {
            let root = own.leaf(leaf.clone());
            let bounds = own.bounds(root).ok_or("err_gt_unbounded")?;
            Ok(Within {
                graph: own,
                root,
                bounds,
                is,
            })
        }
        Input::Field(made) => Ok(Within {
            graph: &made.graph,
            root: made.root,
            bounds: made.bounds,
            is,
        }),
        Input::Mesh(_) => Err("err_gt_mesh_input".into()),
    }
}

/// The leaves of `data` with the build direction `up`; none if its expression
/// names none.
pub(super) fn leaves(
    data: &ImplicitBody,
    input: Option<&Input>,
    up: DVec3,
) -> Result<Leaves, Failure> {
    let begin = format!("\"name\":\"{WALLS_LEAF}");
    let Some((_, rest)) = data.graph.split_once(&begin) else {
        return Ok(Leaves::default());
    };
    let name = rest.split('"').next().unwrap_or_default();
    let pattern = InfillPattern::from_name(name)
        .ok_or_else(|| raw("err_gt_graph", format!("unknown infill \"{name}\"")))?;
    let get = |n: &str| data.param(n).unwrap_or(0.0);
    let sizes = [WALL_NEAR, NEAR, SKINS[0], SKINS[1], SKINS[2]].map(get);
    let cell = data.cell_of(pattern);
    let cell = cell.filter(|_| sizes.iter().all(|v| v.is_finite() && *v >= 0.0));
    let walls = Walls {
        pattern,
        cell: cell.ok_or("err_gt_infill_values")?,
        wall: get("Wall"),
        up,
        turn: get(TURN),
    };
    let mut own = Graph::new();
    let within = within(input, &mut own)?;
    let reads = |leaf: &str| data.graph.contains(&format!("\"name\":\"{leaf}\""));
    Ok(Leaves {
        walls: Some(within.walls(format!("{WALLS_LEAF}{name}"), &walls)?),
        depth: if reads(DEPTH_LEAF) {
            Some(within.depth(DEPTH_LEAF.into(), &walls)?)
        } else {
            None
        },
    })
}
