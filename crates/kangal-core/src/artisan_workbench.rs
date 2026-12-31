// SPDX-License-Identifier: AGPL-3.0-or-later
//! Artisan as a workbench (docs/design/artisan-core.md §16): a ribbon tab
//! of its own whose commands put blocks into the open graph, the way in and
//! back out, and turning things of the part (parameters, features, faces,
//! edges) into blocks.

use crate::artisan::{ArtisanEdit, Fragment, DIMENSION};
use crate::artisan_cluster::inside;
use crate::artisan_part::{stored, REFERENCE};
use crate::command::FileRequest;
use crate::command::SelItem;
use crate::doc::{FeatureId, FeatureKind};
use crate::params::{expr, ParamRef};
use crate::session::Session;
use kangal_artisan::graph::Group;
use kangal_artisan::place::{nearest, REACH};
use kangal_artisan::{Node, NodeId, Value};

/// The ribbon tab of the workbench.
pub const TAB: &str = "tab_artisan";
/// Fit Graph: the canvas shows every block.
const FIT: &str = "fit_graph";
/// The text id of why neither it nor Leave Graph can run.
pub(crate) const NO_GRAPH: &str = "search_why_no_graph";
/// The spacing of blocks placed in rows and columns by the program.
const COLUMN: f32 = 230.0;
const ROW: f32 = 80.0;
/// The room a new block keeps to those already there, and how many go under
/// one another before a new column.
const WIDTH: f32 = 190.0;
const HEIGHT: f32 = 100.0;
const IN_COLUMN: usize = 4;

/// What the workbench remembers between commands (window state, never
/// stored).
#[derive(Clone, Debug, Default)]
pub(crate) struct Desk {
    /// Where the canvas wants the next block (the middle of what it shows).
    place: Option<[f32; 2]>,
    /// The clusters whose inside it shows, each within the one before.
    inside: Vec<NodeId>,
    /// The tab to go back to.
    back_to: Option<&'static str>,
    /// Leave Graph ran: the canvas closes.
    left: bool,
    /// Fit Graph ran: the canvas shows the whole graph.
    fit: bool,
    /// Blocks from File asked for a file and none came yet.
    pub(crate) awaits_file: bool,
    /// The block whose catalogue the next table read goes into.
    pub(crate) catalogue: Option<crate::session_catalogue::Block>,
    /// A block that goes to the library once its folder is read again.
    pub(crate) for_library: Option<crate::block_library::NewBlock>,
}

/// Something of the part that becomes a block.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A parameter: a dimension block.
    Parameter(ParamRef),
    /// A feature, face, edge, vertex, sketch element: a part geometry block.
    Item(SelItem),
    /// Every parameter of a feature.
    Dimensions(FeatureId),
}

impl Session {
    /// Whether the ribbon shows the Artisan workbench.
    pub fn in_artisan(&self) -> bool {
        self.ribbon_tab() == Some(TAB)
    }

    /// Notes the tab the workbench returns to (`Session::set_ribbon_tab`).
    pub(crate) fn note_tab_change(&mut self, to: &'static str) {
        if to == TAB && !self.in_artisan() {
            self.artisan_desk.back_to = self.ribbon_tab();
        }
    }

    /// The canvas shows this place in its middle: the next block goes there.
    pub fn set_graph_place(&mut self, at: [f32; 2]) {
        self.artisan_desk.place = Some(at);
    }

    /// The canvas shows the blocks inside these clusters: new ones go there.
    pub fn set_graph_inside(&mut self, path: &[NodeId]) {
        if self.artisan_desk.inside != path {
            self.artisan_desk.inside = path.to_vec();
        }
    }

    /// The clusters whose inside is shown of the graph `feature`.
    fn shown_inside(&self, feature: FeatureId) -> &[NodeId] {
        let path = self.artisan_desk.inside.as_slice();
        let own = self.artisan(feature).ok();
        match own.is_some_and(|a| inside(&a.graph, path).is_some()) {
            true => path,
            false => &[],
        }
    }

    /// Applies `change` to what the canvas shows of the graph `feature`.
    fn edit_shown(
        &mut self,
        feature: FeatureId,
        change: ArtisanEdit,
    ) -> Result<Option<u32>, String> {
        let change = change.within(self.shown_inside(feature));
        self.artisan_edit(feature, &change)
    }

    /// Whether Leave Graph ran since the last call: the canvas closes.
    pub fn take_graph_left(&mut self) -> bool {
        std::mem::take(&mut self.artisan_desk.left)
    }

    /// Whether Fit Graph ran since the last call: the canvas shows the whole
    /// graph, a design graph too.
    pub fn take_graph_fit(&mut self) -> bool {
        std::mem::take(&mut self.artisan_desk.fit)
    }

    /// The Artisan features of the part, in tree order, with their names.
    pub fn graphs(&self) -> Vec<(FeatureId, String)> {
        self.cx
            .doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Artisan(_)))
            .map(|f| (f.id, f.name.clone()))
            .collect()
    }

    /// The graph a block goes into: the one in the canvas, else the
    /// selected one, else the only one.
    pub fn graph_for_blocks(&self) -> Option<FeatureId> {
        let is_graph = |id: &FeatureId| self.artisan(*id).is_ok();
        self.graph_in_edit()
            .filter(is_graph)
            .or_else(|| self.cx.selected_features().find(is_graph))
            .or_else(|| match self.graphs().as_slice() {
                [(id, _)] => Some(*id),
                _ => None,
            })
    }

    /// As [`Session::graph_for_blocks`], making a new graph when there is
    /// none.
    fn graph_or_new(&mut self) -> Option<FeatureId> {
        if let Some(id) = self.graph_for_blocks() {
            return Some(id);
        }
        self.run("artisan_create");
        self.graphs().last().map(|g| g.0)
    }

    /// Runs `id` when it is a command of the workbench: a block, Leave
    /// Graph, Fit Graph, Parameters to Blocks. None: another command.
    pub(crate) fn run_artisan(&mut self, id: &str) -> Option<bool> {
        self.artisan_enabled(id)?;
        if !self.enabled(id) {
            return Some(false);
        }
        if id == "artisan_leave" {
            self.leave_graph();
            return Some(true);
        }
        if id == FIT {
            self.artisan_desk.fit = true;
            return Some(true);
        }
        if id == "artisan_insert_file" {
            self.artisan_desk.awaits_file = true;
            self.cx.file_request = Some(FileRequest::Import);
            return Some(true);
        }
        let feature = self.graph_or_new()?;
        let done = match crate::artisan_blocks::of_command(id) {
            Some(b) => self.place_block(feature, b.node).map(|_| ()),
            None => self
                .artisan_parameter_blocks(feature, None)
                .and_then(|f| self.place_fragment(feature, f)),
        };
        self.status_text = None;
        if let Err(why) = &done {
            self.tell_refusal(why.clone());
        }
        Some(done.is_ok())
    }

    /// Whether a command of the workbench can run now (`Session::enabled`);
    /// None for another command.
    pub(crate) fn artisan_enabled(&self, id: &str) -> Option<bool> {
        if id == "artisan_leave" {
            return Some(self.in_artisan() || self.graph_in_edit().is_some());
        }
        if id == FIT {
            return Some(self.graph_in_edit().is_some() || self.is_design_graph());
        }
        (matches!(id, "artisan_parameters" | "artisan_insert_file")
            || crate::artisan_blocks::of_command(id).is_some())
        .then_some(self.cx.active_sketch.is_none())
    }

    fn leave_graph(&mut self) {
        self.artisan_desk.left = true;
        if self.in_artisan() {
            let first = self.ribbon_tabs().first().copied();
            if let Some(tab) = self.artisan_desk.back_to.take().or(first) {
                self.set_ribbon_tab(tab);
            }
        }
    }

    /// Adds a block of type `ty` where the canvas looks, off the blocks
    /// already there.
    pub fn place_block(&mut self, feature: FeatureId, ty: &str) -> Result<u32, String> {
        let at = self.free_place(feature)?;
        self.edit_shown(
            feature,
            ArtisanEdit::AddNode {
                ty: ty.to_owned(),
                at: Some(at),
            },
        )?
        .ok_or_else(|| "no block was made".to_owned())
    }

    /// Puts `blocks` into the graph being edited, or a new one.
    pub(crate) fn place_blocks(&mut self, blocks: Fragment) -> Result<(), String> {
        let feature = self.graph_or_new().ok_or("there is no graph")?;
        self.place_fragment(feature, blocks)
    }

    fn place_fragment(&mut self, feature: FeatureId, fragment: Fragment) -> Result<(), String> {
        let [x, y] = fragment.corner().unwrap_or_default();
        let at = self.free_place(feature)?;
        let offset = [at[0] - x, at[1] - y];
        self.edit_shown(feature, ArtisanEdit::Paste { fragment, offset })
            .map(|_| ())
    }

    /// Where the next block goes: the canvas's place, or right of the last
    /// block without a canvas, or the first free place under or beside it.
    fn free_place(&self, feature: FeatureId) -> Result<[f32; 2], String> {
        let shown = inside(&self.artisan(feature)?.graph, self.shown_inside(feature));
        let shown = shown.ok_or("the cluster is not there")?;
        let taken = &shown.layout.positions;
        let at = self.artisan_desk.place.unwrap_or_else(|| {
            taken
                .values()
                .last()
                .map_or([0.0, 0.0], |p| [p[0] + COLUMN, p[1]])
        });
        let taken: Vec<[f32; 2]> = taken.values().copied().collect();
        Ok(first_free(at, &taken))
    }

    /// The dimension blocks of the part's parameters (of `only`, or of the
    /// whole part), a column and a group for each feature. What graphs
    /// publish, and what is updated after the graph, is left out.
    pub fn artisan_parameter_blocks(
        &self,
        feature: FeatureId,
        only: Option<FeatureId>,
    ) -> Result<Fragment, String> {
        self.artisan(feature)?;
        let doc = &self.cx.doc;
        let mut f = Fragment::default();
        for row in doc.param_rows() {
            let owner = row.target.feature_id();
            let left_out =
                owner.is_some_and(|o| self.artisan(o).is_ok() || doc.is_downstream(o, feature));
            let is_other = only.is_some() && only != owner;
            // A block holds a number; what a measure reads is not known yet
            // while the shapes are made.
            let fits = row.kind.is_number() && !doc.read_only_param(&row.target);
            if left_out || is_other || !fits {
                continue;
            }
            let title = owner
                .and_then(|o| doc.feature(o))
                .map_or_else(|| "Parameters".to_owned(), |x| x.name.clone());
            if f.groups.last().is_none_or(|g| g.name != title) {
                f.groups.push(Group {
                    name: title,
                    nodes: Vec::new(),
                    colour: None,
                });
            }
            let id = NodeId(f.nodes.len() as u32 + 1);
            f.nodes.push(dimension_block(id, &row.target));
            let column = f.groups.len() - 1;
            let nodes = &mut f.groups[column].nodes;
            let at = [column as f32 * COLUMN, nodes.len() as f32 * ROW];
            nodes.push(id);
            f.positions.insert(id, at);
        }
        if f.is_empty() {
            return Err("there is no parameter a graph can read".into());
        }
        Ok(f)
    }

    /// The blocks `source` becomes in the graph of `feature`, the first at
    /// the origin: what the canvas pastes when something is dropped on it.
    pub fn artisan_source_fragment(
        &self,
        feature: FeatureId,
        source: &Source,
    ) -> Result<Fragment, String> {
        let node = match source {
            Source::Dimensions(f) => return self.artisan_parameter_blocks(feature, Some(*f)),
            Source::Parameter(p) => dimension_block(NodeId(1), p),
            Source::Item(item) => {
                let r = crate::transformation::reference_of(item).ok_or(
                    "only features, faces, edges, vertices and sketch elements become blocks",
                )?;
                let mut n = Node::new(NodeId(1), REFERENCE);
                n.options.insert("reference".into(), stored(&r));
                n
            }
        };
        Ok(Fragment {
            positions: [(node.id, [0.0, 0.0])].into(),
            nodes: vec![node],
            ..Fragment::default()
        })
    }
}

/// The first place off those `taken`: down a short column from `at`, then
/// the next one. It leaves room for the columns before the canvas ends.
fn first_free(at: [f32; 2], taken: &[[f32; 2]]) -> [f32; 2] {
    let at = nearest(at, REACH as f32 / 2.0);
    let covers =
        |a: [f32; 2], b: &[f32; 2]| (a[0] - b[0]).abs() < WIDTH && (a[1] - b[1]).abs() < HEIGHT;
    let place = |k: usize| {
        let (column, row) = (k / IN_COLUMN, k % IN_COLUMN);
        [at[0] + column as f32 * COLUMN, at[1] + row as f32 * HEIGHT]
    };
    let free = |p: &[f32; 2]| !taken.iter().any(|b| covers(*p, b));
    // A block covers fewer than nine of these.
    let enough = 9 * taken.len() + 1;
    (0..enough).map(place).find(free).unwrap_or(at)
}

/// A dimension block of the parameter `r`.
fn dimension_block(id: NodeId, r: &ParamRef) -> Node {
    let mut n = Node::new(id, DIMENSION);
    n.options
        .insert("parameter".into(), Value::Text(expr::stored_ref(r)));
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_place_is_found_however_far_the_canvas_looks() {
        assert_eq!(first_free([10.0, 20.0], &[]), [10.0, 20.0]);
        let taken = [[10.0, 20.0], [10.0, 120.0]];
        assert_eq!(first_free([10.0, 20.0], &taken), [10.0, 220.0]);
        for v in [1.0e9, f32::MAX, f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            let mut taken = Vec::new();
            for _ in 0..50 {
                let at = first_free([v, v], &taken);
                assert!(at.iter().all(|x| f64::from(x.abs()) <= REACH), "{at:?}");
                assert!(!taken.contains(&at), "{at:?}");
                taken.push(at);
            }
        }
    }
}
