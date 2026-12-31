// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the cells of a TPMS, Lattice or Voronoi Fill stand (docs/design/
//! implicit-core.md, "Fills by a rule"): the share asked for in place of a
//! wall, one side of the sheet solid, cells round an axis, loose and flat
//! struts. Each is a parameter of the feature, there once it was set.

use super::infill::{within, Is};
use super::leaves::Input;
use super::{derived, input, json, leaf_name, p, raw, Generator, ImplicitBody, Param, Value};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::transformation::Geometry;
use glam::DVec3;
use kangal_implicit::lattice::{keep, Place, Rule, Slope, Struts};
pub use kangal_implicit::lattice::{Ends, Kept};
use kangal_implicit::round::{Round, Turn};
use kangal_implicit::{DistanceLeaf, Graph, LatticeKind, Tape, TpmsKind};
use std::sync::{Arc, Mutex};

/// The share of the room under the skins that is solid, percent; 0: `Wall` or
/// `Radius` says it.
pub const SHARE: &str = "Share";
/// Over 0: all on one side of the sheet is solid, and the wall beside it.
pub const ONE_SIDE: &str = "OneSide";
/// The cells that make a turn round the axis; 0: they stand straight.
pub const ROUND: &str = "Round";
/// Over 0: outwards the cells grow as they do round the axis.
pub const ROUND_EVEN: &str = "RoundEven";
/// What becomes of loose ends: 0 they stay, 1 they go, 2 a net joins them.
pub const ENDS: &str = "Ends";
/// Struts flatter than this to the build direction's plate, radians, are left
/// out if they reach over `Bridge`, mm; 0: all stay.
pub const FLAT: &str = "Flat";
pub const BRIDGE: &str = "Bridge";

const RULES: [&str; 5] = [SHARE, ONE_SIDE, ROUND, ENDS, FLAT];
/// What the name of the leaf of such cells begins with; their pattern follows.
pub(super) const CELLS_LEAF: &str = "cells:";
/// The fewest cells round an axis.
pub const LEAST_ROUND: f64 = 3.0;

/// The pattern of a leaf.
enum Cells {
    Wave(TpmsKind),
    Struts(LatticeKind),
}

impl ImplicitBody {
    pub(super) fn is_fill(&self) -> bool {
        matches!(
            self.generator,
            Generator::TpmsFill(_) | Generator::LatticeFill(_) | Generator::VoronoiFill
        )
    }

    /// Is one of the rules here set?
    pub fn is_ruled(&self) -> bool {
        self.is_fill() && RULES.iter().any(|name| self.rule(name) > 0.0)
    }

    /// The value of a rule, 0 when it was never set.
    pub fn rule(&self, name: &str) -> f64 {
        self.param(name).unwrap_or(0.0)
    }

    /// Sets a rule and writes the expression again.
    pub fn set_rule(&mut self, name: &str, value: f64) {
        if !self.set_param(name, value) {
            if value == 0.0 {
                return;
            }
            self.params.push(Param {
                name: name.to_string(),
                value,
            });
        }
        self.regenerate();
    }

    /// Do the cells run round an axis?
    pub fn is_round(&self) -> bool {
        self.rule(ROUND) > 0.0 && !matches!(self.generator, Generator::VoronoiFill)
    }

    /// What becomes of loose ends: with a skin they end in it.
    pub fn ends(&self) -> Ends {
        match self.rule(ENDS) {
            _ if self.rule("Skin") > 0.0 => Ends::Stay,
            v if v >= 2.0 => Ends::Net,
            v if v >= 1.0 => Ends::Drop,
            _ => Ends::Stay,
        }
    }

    /// How far from the axis the cells are as wide as asked.
    pub fn true_radius(&self) -> Option<f64> {
        self.is_round()
            .then(|| self.rule(ROUND).round() * self.rule("Cell") / std::f64::consts::TAU)
    }

    /// The node that gives the distance to the middle of the walls or struts;
    /// none for a fill that is written with its wall.
    fn middle(&self) -> Option<Value> {
        let leaf = |name: &str| json!({"op": "leaf@1", "name": format!("{CELLS_LEAF}{name}")});
        match self.generator {
            Generator::TpmsFill(t) if self.is_round() => Some(leaf(t.name())),
            Generator::TpmsFill(t) if self.rule(ONE_SIDE) > 0.0 => {
                Some(json!({"op": "tpms_side@1", "type": t.name(), "cell": p("Cell")}))
            }
            Generator::LatticeFill(l)
                if self.is_round() || self.ends() != Ends::Stay || self.rule(FLAT) > 0.0 =>
            {
                Some(leaf(l.kind().name()))
            }
            _ => None,
        }
    }

    /// The cells of a fill by such a node: their distance less half the wall,
    /// or less the radius.
    pub(super) fn ruled_cells(&self) -> Option<Vec<Value>> {
        let middle = self.middle()?;
        let mut nodes = vec![json!({"op": "leaf@1", "name": leaf_name(0)})];
        let size = self.graded(&mut nodes, self.first_name());
        let part = match self.generator {
            Generator::LatticeFill(_) => -1.0,
            _ => -0.5,
        };
        nodes.push(json!({"op": "const@1", "value": part}));
        nodes.push(json!({"op": "mul@1", "a": size, "b": nodes.len() - 1}));
        let less = nodes.len() - 1;
        let stands = middle["op"] == "tpms_side@1";
        nodes.push(middle);
        // A leaf stands in the part's axes already.
        if stands {
            self.place(&mut nodes);
        }
        nodes.push(json!({"op": "add@1", "a": nodes.len() - 1, "b": less}));
        Some(nodes)
    }

    fn strut_rule(&self, up: DVec3) -> Rule {
        let angle = self.rule(FLAT);
        Rule {
            ends: self.ends(),
            held: self.rule("Skin") > 0.0,
            flat: (angle > 0.0).then_some(Slope {
                up,
                angle,
                bridge: self.rule(BRIDGE),
            }),
        }
    }
}

/// The leaf of the cells `data` names; none if it names none.
pub(super) fn cells_leaf(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    input: Option<&Input>,
    up: DVec3,
) -> Result<Option<Arc<dyn DistanceLeaf>>, Failure> {
    let begin = format!("\"name\":\"{CELLS_LEAF}");
    let Some((_, rest)) = data.graph.split_once(&begin) else {
        return Ok(None);
    };
    let name = rest.split('"').next().unwrap_or_default();
    let cells = TpmsKind::from_name(name)
        .map(Cells::Wave)
        .or_else(|| LatticeKind::from_name(name).map(Cells::Struts))
        .ok_or_else(|| raw("err_gt_graph", format!("unknown cells \"{name}\"")))?;
    let cell = data.rule("Cell");
    if !(cell.is_finite() && cell > 0.0) {
        return Err("err_gt_rule_values".into());
    }
    let leaf = format!("{CELLS_LEAF}{name}");
    if data.rule(ROUND) > 0.0 {
        return round(doc, out, data, input, cells, leaf).map(Some);
    }
    match cells {
        Cells::Struts(kind) => {
            let kept = kept_struts(data, input, kind, up)?;
            Ok(Some(Arc::new(Struts::new(leaf, kept.lines.clone(), cell))))
        }
        Cells::Wave(_) => Err("err_gt_rule_values".into()),
    }
}

/// The cells round the axis the direction box names (the part's Z axis when
/// it is empty).
fn round(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    input: Option<&Input>,
    cells: Cells,
    name: String,
) -> Result<Arc<dyn DistanceLeaf>, Failure> {
    let number = data.rule(ROUND).round();
    if !(LEAST_ROUND..=1e6).contains(&number) {
        return Err("err_gt_round".into());
    }
    let body = match input {
        Some(Input::Leaf(_, b)) => Some(b.as_ref()),
        _ => None,
    };
    let (origin, axis) = match &data.grading.direction {
        None => (DVec3::ZERO, DVec3::Z),
        Some(r) => {
            let at = crate::transformation::resolve(doc, out, body, None, r)?;
            match &at {
                Geometry::Plane(plane) => (plane.origin, plane.normal()),
                g => g
                    .axis()
                    .or_else(|| g.direction().map(|d| (DVec3::ZERO, d)))
                    .ok_or("err_gt_direction")?,
            }
        }
    };
    let turn = Turn {
        origin,
        axis: axis.try_normalize().ok_or("err_gt_direction")?,
        cells: number as u32,
        cell: data.rule("Cell"),
        even: data.rule(ROUND_EVEN) > 0.0,
    };
    let mut g = Graph::new();
    let made = match cells {
        Cells::Wave(kind) => g.tpms_side(kind, turn.cell).and_then(|side| {
            if data.rule(ONE_SIDE) > 0.0 {
                Ok(side)
            } else {
                g.distance_to(side)
            }
        }),
        Cells::Struts(kind) => g
            .constant(1e-9 * turn.cell)
            .and_then(|thin| g.lattice(kind, turn.cell, thin, data.rule("Blend"))),
    };
    let tape = made
        .map_err(|e| raw("err_gt_graph", e.to_string()))
        .and_then(|n| Tape::new(&g, n).map_err(|e| raw("err_gt_graph", e.to_string())))?;
    Ok(Arc::new(Round::new(name, tape, turn)))
}

/// What the struts of a body were found for.
struct Last {
    is: Is,
    kind: LatticeKind,
    cell: f64,
    place: Place,
    rule: Rule,
    kept: Arc<Kept>,
}

/// The dialog, its OK and the update ask for the same.
static LAST: Mutex<Vec<Last>> = Mutex::new(Vec::new());

pub(super) fn forget() {
    super::last::take(&LAST);
}

const REMEMBERED: usize = 4;

fn kept_struts(
    data: &ImplicitBody,
    input: Option<&Input>,
    kind: LatticeKind,
    up: DVec3,
) -> Result<Arc<Kept>, Failure> {
    let (cell, place, rule) = (data.rule("Cell"), data.stands(), data.strut_rule(up));
    if rule.ends == Ends::Net && kind != LatticeKind::Cubic {
        return Err("err_gt_net".into());
    }
    if rule
        .flat
        .is_some_and(|f| !(f.angle < 1.57 && f.bridge >= 0.0))
    {
        return Err("err_gt_rule_values".into());
    }
    let mut own = Graph::new();
    let within = within(input, &mut own)?;
    let same = |l: &&Last| {
        l.is.same(&within.is) && (l.kind, l.cell, l.place, l.rule) == (kind, cell, place, rule)
    };
    if let Ok(last) = LAST.lock() {
        if let Some(l) = last.iter().find(same) {
            return Ok(l.kept.clone());
        }
    }
    let body =
        Tape::new(within.graph, within.root).map_err(|e| raw("err_gt_graph", e.to_string()))?;
    let distance = (within.graph.kind(within.root)).is_some_and(|k| k.is_distance());
    let stop = || kangal_kernel::interrupt::stopped();
    let kept = keep(
        kind,
        cell,
        place,
        &body,
        distance,
        within.bounds,
        &rule,
        &stop,
    )
    .map_err(super::mesh_failure)?
    .ok_or_else(|| raw("err_gt_mesh", "stopped"))?;
    if kept.lines.is_empty() {
        return Err("err_gt_no_struts".into());
    }
    let kept = Arc::new(kept);
    if let Ok(mut last) = LAST.lock() {
        last.truncate(REMEMBERED - 1);
        last.insert(
            0,
            Last {
                is: within.is,
                kind,
                cell,
                place,
                rule,
                kept: kept.clone(),
            },
        );
    }
    Ok(kept)
}

/// What became of the struts of a Lattice Fill with a rule for them.
pub fn strut_counts(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Option<Arc<Kept>> {
    let Generator::LatticeFill(kind) = data.generator else {
        return None;
    };
    if data.is_round() || data.middle().is_none() {
        return None;
    }
    let own = input(doc, out, body, 0, *data.inputs.first()?, false).ok()?;
    let [x, y, z, ..] = derived(doc, out, data, Some(&own)).ok()?;
    kept_struts(data, Some(&own), kind.kind(), DVec3::new(x, y, z)).ok()
}
