// SPDX-License-Identifier: AGPL-3.0-or-later
//! Classic features on Generative Texture results (docs/design/implicit-core.md
//! §13).
//!
//! A Pad, Pocket, Shaft, Groove or Hole placed in a geometrical set that
//! holds a texture result (an implicit body, a conversion, a mesh) acts on
//! the nearest such result before it in the set
//! (`Document::texture_target`), as a body's features act on its solid; a
//! rectangular, circular or user pattern or a mirror there repeats the
//! tools of the features it lists. The feature's B-rep tool is made as in a
//! body (with no body: Up to Next says so; Up to Last of a cut runs past the
//! whole result, `texture_reach`) and combined with the result:
//!
//! - **in the field** when the result is still implicit: the tool's exact
//!   distance (`BrepDistance`) becomes a leaf, subtracted from or joined to
//!   the expression. The result stays an implicit body: it is previewed on
//!   the result's own cell, a later Convert to Mesh meshes it with sharp
//!   creases at the bores, and a texture parameter change updates it.
//! - **on the mesh** when the result is a mesh (a conversion, an imported
//!   or baked mesh, or a feature already made on one): the tool is
//!   tessellated at the conversion's tolerance and combined by a mesh
//!   boolean (manifold-rust), then finished like a conversion
//!   (`kangal_mesh::finish`), so it stays a closed 2-manifold as written.
//!
//! Either way the user sees the same thing: the result with the tool
//! applied, one body named by the last feature of the chain.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::implicit::{self, Made};
use crate::update::Step;
use glam::DVec3;
use kangal_implicit::{Graph, NodeId, Tape};
use kangal_mesh::{MeshBody, MeshOp, Quality};
use std::sync::Arc;

/// Does a feature being created (`editing` `None`: at the end of the set
/// in work) or redefined act on a texture result?
pub fn acting(doc: &Document, editing: Option<FeatureId>) -> bool {
    match editing {
        Some(e) if doc.feature(e).is_some() => doc.on_texture(e),
        _ => doc
            .in_work_container()
            .and_then(|set| doc.texture_in(set))
            .is_some(),
    }
}

/// The meshes of `tools` as one preview mesh.
pub fn preview(tools: &[Tool]) -> kangal_kernel::geom::Mesh {
    let mut out = kangal_kernel::geom::Mesh::default();
    for (tool, _) in tools {
        let m = kangal_kernel::tess::tessellate(&tool.solid);
        out.tris.extend(m.tris);
        out.edges.extend(m.edges);
        out.edge_of.extend(m.edge_of);
    }
    out
}

/// One tool and whether it adds material.
pub type Tool = (Arc<Body>, bool);

/// The tools feature `feature` (`kind`) applies to a texture result: its
/// own B-rep tool, or for a pattern or mirror the tools of its listed
/// features at every copy but the original. `editing` is the feature's
/// place (`None` for one being created, at the end of the set in work).
pub fn tools(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    editing: Option<FeatureId>,
) -> Result<Vec<Tool>, Failure> {
    use crate::extrude::Kind;
    let geometry = |f: FeatureId| built.body(built.home(f));
    let one = |tool: Body, adds: bool| Ok(vec![(Arc::new(tool), adds)]);
    match kind {
        FeatureKind::Pad(x) => one(
            crate::extrude::tool(doc, built, x, Kind::Pad, feature, None, &geometry)?,
            true,
        ),
        FeatureKind::Pocket(x) => {
            let x = crate::texture_reach::pocket(doc, built, x, editing);
            let made = crate::extrude::tool(doc, built, &x, Kind::Pocket, feature, None, &geometry);
            one(made?, false)
        }
        FeatureKind::Shaft(x) => one(
            crate::revolution::tool(doc, built, x, feature, None, true, &geometry)?,
            true,
        ),
        FeatureKind::Groove(x) => one(
            crate::revolution::tool(doc, built, x, feature, None, false, &geometry)?,
            false,
        ),
        FeatureKind::Hole(x) => {
            let (plane, _) = crate::hole::placement(doc, built, x)?;
            let x = crate::texture_reach::hole(doc, built, x, &plane, editing);
            one(crate::hole::tool(doc, built, &x, feature, None)?, false)
        }
        k if k.is_pattern() => crate::pattern::texture_tools(doc, built, k, feature, editing),
        _ => Err("err_bool_input".into()),
    }
}

/// What a feature acts on: an implicit result (combined in the field) or
/// a mesh (combined by a mesh boolean, tools tessellated to `tolerance`).
#[derive(Clone)]
pub enum Target {
    Field(Arc<Made>),
    Mesh {
        mesh: Arc<MeshBody>,
        /// The result it came from (its readings carry on), if any.
        made: Option<Arc<Made>>,
        tolerance: f64,
    },
}

/// The tolerance a mesh result was made to: a conversion's, else half its
/// cell (an imported mesh: the export default).
fn tolerance_of(made: &Made) -> f64 {
    made.params
        .iter()
        .find(|p| p.name == "Tolerance")
        .map(|p| p.value)
        .unwrap_or(0.5 * made.cell)
        .max(1e-3)
}

/// The result `target` as this update made it.
pub fn target(doc: &Document, built: &Build, target: FeatureId) -> Result<Target, Failure> {
    let kind = doc.feature(target).map(|f| &f.kind);
    if let Some(FeatureKind::Mesh(m)) = kind {
        let w = crate::export::weld(&m.display());
        return Ok(Target::Mesh {
            mesh: Arc::new(MeshBody {
                positions: w.vertices,
                triangles: w.triangles,
            }),
            made: None,
            tolerance: crate::export::Tolerance::default().linear,
        });
    }
    let made = implicit::made_of(built, target).ok_or_else(|| Failure::from("err_tex_target"))?;
    let mesh = made.mesh_only || matches!(kind, Some(FeatureKind::MeshConversion(_)));
    Ok(if mesh {
        Target::Mesh {
            mesh: made.mesh.clone(),
            tolerance: tolerance_of(&made),
            made: Some(made),
        }
    } else {
        made.whole()?;
        Target::Field(made)
    })
}

/// `target` with `tools` applied, its preview made within `max_cells`
/// (made coarser at most `steps` times; a field result only). The second
/// value is a warning the result is kept with.
pub fn apply(
    target: &Target,
    tools: &[Tool],
    max_cells: usize,
    steps: usize,
) -> Result<(Made, Option<Failure>), Failure> {
    match target {
        Target::Field(made) => in_field(made, tools, max_cells, steps),
        Target::Mesh {
            mesh,
            made,
            tolerance,
        } => on_mesh(mesh, made.as_deref(), *tolerance, tools),
    }
}

type Cut = (Graph, NodeId, (DVec3, DVec3), Vec<implicit::LeafSource>);

/// The expression of `made` with `tools` applied, and its box.
fn cut(made: &Made, tools: &[Tool]) -> Result<Cut, Failure> {
    let mut g = made.graph.clone();
    let mut root = made.root;
    let mut bounds = made.bounds;
    let mut sources = made.sources.clone();
    for (i, (tool, adds)) in tools.iter().enumerate() {
        let leaf = Arc::new(
            kangal_implicit::BrepDistance::new(format!("tool{i}"), &tool.solid)
                .map_err(|e| implicit::raw("err_tex_tool", e.to_string()))?,
        );
        sources.push(implicit::LeafSource {
            leaf: implicit::leaf_key(&leaf),
            body: tool.clone(),
        });
        let n = g.leaf(leaf);
        let graph = |e: kangal_implicit::BuildError| implicit::raw("err_gt_graph", e.to_string());
        root = if *adds {
            if let Some((lo, hi)) = crate::body::room(&tool.solid) {
                bounds = (bounds.0.min(lo), bounds.1.max(hi));
            }
            g.union(root, n).map_err(graph)?
        } else {
            g.difference(root, n).map_err(graph)?
        };
    }
    Ok((g, root, bounds, sources))
}

/// The expression of `feature`, which acts on a texture that is a field;
/// `None` when one of them is a mesh.
pub(crate) fn expression(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
) -> Option<(Graph, NodeId, Vec<implicit::LeafSource>)> {
    let Target::Field(on) = target(doc, built, doc.texture_target(feature)?).ok()? else {
        return None;
    };
    let tools = tools(doc, built, kind, feature, Some(feature)).ok()?;
    let (graph, root, _, sources) = cut(&on, &tools).ok()?;
    Some((graph, root, sources))
}

fn in_field(
    made: &Made,
    tools: &[Tool],
    max_cells: usize,
    steps: usize,
) -> Result<(Made, Option<Failure>), Failure> {
    let (g, root, bounds, sources) = cut(made, tools)?;
    let tape = Tape::new(&g, root).map_err(|e| implicit::raw("err_gt_graph", e.to_string()))?;
    let (c, coarser) =
        implicit::mesh_within(&tape, bounds, made.cell, Quality::Preview, max_cells, steps)
            .map_err(implicit::mesh_failure)?;
    if c.mesh.triangles.is_empty() {
        return Err("err_gt_empty".into());
    }
    let mm = |v: f64| crate::command::number_text(v, 3);
    let note = match (made.coarse_for, coarser) {
        (Some(t), _) => Some(implicit::raw(
            "warn_gt_coarse_walls",
            format!("cell {} mm, thinnest wall {} mm", mm(c.cell), mm(t)),
        )),
        (None, 0) => None,
        (None, _) => Some(implicit::raw(
            "warn_gt_coarse",
            format!("cell {}", mm(c.cell)),
        )),
    };
    Ok((
        Made {
            graph: g,
            root,
            bounds,
            mesh: Arc::new(c.mesh),
            topology: c.topology,
            cell: c.cell,
            coarse_for: made.coarse_for,
            deviation: c.deviation,
            params: made.params.clone(),
            warnings: made.warnings.clone(),
            chained: true,
            mesh_only: false,
            sources,
            unbound: false,
        },
        note,
    ))
}

/// The mesh of a B-rep tool, welded, at `tolerance`.
fn tool_mesh(tool: &Body, tolerance: f64) -> MeshBody {
    let tol = crate::export::Tolerance {
        linear: tolerance,
        ..Default::default()
    };
    let w = crate::export::weld(&crate::export::mesh_of(&tool.solid, tol));
    MeshBody {
        positions: w.vertices,
        triangles: w.triangles,
    }
}

fn on_mesh(
    mesh: &MeshBody,
    made: Option<&Made>,
    tolerance: f64,
    tools: &[Tool],
) -> Result<(Made, Option<Failure>), Failure> {
    let mut out = mesh.clone();
    for (tool, adds) in tools {
        let t = tool_mesh(tool, tolerance);
        let op = if *adds {
            MeshOp::Union
        } else {
            MeshOp::Difference
        };
        out = kangal_mesh::boolean(&out, &t, op)
            .map_err(|e| implicit::raw("err_tex_mesh_boolean", e.to_string()))?;
    }
    kangal_mesh::make_manifold(&mut out);
    let eps = kangal_mesh::separation(&out, 2.0 * tolerance);
    kangal_mesh::finish(&mut out, eps);
    if out.triangles.is_empty() {
        return Err("err_gt_empty".into());
    }
    let topology = out.written().topology();
    let note = (!topology.is_manifold())
        .then(|| implicit::raw("warn_gt_not_manifold", topology.to_string()));
    let bounds = out.bounds().unwrap_or((DVec3::ZERO, DVec3::ZERO));
    let (graph, root, params, warnings, cell, deviation) = match made {
        Some(m) => (
            m.graph.clone(),
            m.root,
            m.params.clone(),
            m.warnings.clone(),
            m.cell,
            m.deviation,
        ),
        None => {
            let mut g = Graph::new();
            let root = g
                .constant(1.0)
                .map_err(|e| implicit::raw("err_gt_graph", e.to_string()))?;
            (g, root, Vec::new(), Vec::new(), 2.0 * tolerance, 0.0)
        }
    };
    Ok((
        Made {
            graph,
            root,
            bounds,
            mesh: Arc::new(out),
            topology,
            cell,
            coarse_for: None,
            deviation,
            params,
            warnings,
            chained: true,
            mesh_only: true,
            sources: Vec::new(),
            unbound: false,
        },
        note,
    ))
}

/// The update of feature `feature` acting on the texture result `on`.
pub fn step(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    on: FeatureId,
) -> Step {
    let tools = match tools(doc, built, kind, feature, Some(feature)) {
        Ok(t) => t,
        Err(e) => {
            return Step::Texture {
                tool: None,
                result: Err(e),
                note: None,
            }
        }
    };
    let tool = match (kind.is_pattern(), tools.as_slice()) {
        (false, [(t, _)]) => Some(t.clone()),
        _ => None,
    };
    let result = target(doc, built, on).and_then(|t| {
        apply(
            &t,
            &tools,
            implicit::PREVIEW_MAX_CELLS,
            implicit::COARSEN_STEPS,
        )
    });
    match result {
        Ok((made, note)) => Step::Texture {
            tool,
            result: Ok(Arc::new(made)),
            note,
        },
        Err(e) => Step::Texture {
            tool,
            result: Err(e),
            note: None,
        },
    }
}
