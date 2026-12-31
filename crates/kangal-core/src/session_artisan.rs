// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of Artisan (docs/design/artisan-core.md §6): making
//! an Artisan feature and editing its graph, each change one undo step and
//! one journal step, as every front end (the canvas, MCP) reports them.

use crate::artisan::{Artisan, ArtisanEdit, Fragment, Results};
use crate::doc::{FeatureId, FeatureKind};
use crate::journal::Step;
use crate::session::Session;

/// The edits of one opening of a graph's canvas: the undo depth before the
/// first of them, and after the last.
#[derive(Clone, Copy, Debug)]
pub struct EditGroup {
    feature: FeatureId,
    /// (depth before the group's first step, depth after its last step).
    steps: Option<(usize, usize)>,
}

impl Session {
    /// The canvas of the graph of `feature` opened: the edits made to it
    /// until [`Session::end_artisan_edits`] are one undo step, as long as
    /// nothing else makes a step between them (then the edits after it
    /// start a new step). Each edit stays one journal step.
    pub fn begin_artisan_edits(&mut self, feature: FeatureId) {
        self.artisan_edits = Some(EditGroup {
            feature,
            steps: None,
        });
    }

    /// The canvas closed: the next edit is a step of its own again.
    pub fn end_artisan_edits(&mut self) {
        self.artisan_edits = None;
    }

    /// Several edits of the graph of `feature` in one go, one undo step, that
    /// are not made in the canvas (an agent's). The canvas that may be open
    /// stays so: give what this returns to [`Session::end_artisan_batch`].
    #[must_use]
    pub fn begin_artisan_batch(&mut self, feature: FeatureId) -> Option<EditGroup> {
        let canvas = self.artisan_edits;
        self.begin_artisan_edits(feature);
        canvas
    }

    /// The edits in one go are done; `canvas` goes on.
    pub fn end_artisan_batch(&mut self, canvas: Option<EditGroup>) {
        self.artisan_edits = canvas;
    }

    /// Adds an empty graph, `Artisan.N`, where geometry goes (the
    /// geometrical set in work, or the last one, or a new one). One undo
    /// step.
    pub fn create_artisan(&mut self) -> FeatureId {
        self.cx.doc.checkpoint();
        let id = self
            .cx
            .doc
            .add("Artisan", FeatureKind::Artisan(Artisan::default()));
        self.cx.select_only(id);
        self.refresh();
        self.graph_to_open = Some(id);
        id
    }

    /// The graph the front end should show in its canvas now (one made or
    /// double-clicked since the last call), taken once.
    pub fn take_graph_to_open(&mut self) -> Option<FeatureId> {
        self.graph_to_open
            .take()
            .filter(|id| self.artisan(*id).is_ok())
    }

    /// Asks the front end to show the graph of `id` in its canvas (the
    /// tree's Edit Graph entry).
    pub fn open_graph(&mut self, id: FeatureId) {
        if self.artisan(id).is_ok() {
            self.cx.select_only(id);
            self.graph_to_open = Some(id);
        }
    }

    /// The Artisan feature whose graph a canvas edits now, if any.
    pub fn graph_in_edit(&self) -> Option<FeatureId> {
        self.artisan_edits.map(|g| g.feature)
    }

    /// The graph of the Artisan feature `id`, or why there is none.
    pub fn artisan(&self, id: FeatureId) -> Result<&Artisan, String> {
        match self.cx.doc.feature(id).map(|f| (&f.name, &f.kind)) {
            Some((_, FeatureKind::Artisan(a))) => Ok(a),
            Some((name, _)) => Err(format!("{name} is not an Artisan feature")),
            None => Err(format!("there is no feature {}", id.0)),
        }
    }

    /// What the status bar says of the Artisan feature `id` when it is opened:
    /// empty, failed, or what it holds and publishes.
    pub fn artisan_status(&self, id: FeatureId) -> Option<String> {
        let name = &self.cx.doc.feature(id)?.name;
        let a = self.artisan(id).ok()?;
        let t = |key| crate::i18n::tr(self.lang, key);
        let fill = |text: &str, values: &[String]| {
            values
                .iter()
                .fold(text.to_owned(), |t, v| t.replacen("{}", v, 1))
        };
        Some(if a.graph.graph.nodes.is_empty() {
            fill(t("artisan_status_empty"), &[name.clone()])
        } else if let Some(e) = &a.results.error {
            fill(t("artisan_status_failed"), &[name.clone(), e.clone()])
        } else {
            fill(
                t("artisan_status"),
                &[
                    name.clone(),
                    a.graph.graph.nodes.len().to_string(),
                    a.results.numbers.len().to_string(),
                    a.results.all_points().len().to_string(),
                ],
            )
        })
    }

    /// What the last update of `id` published and how each node went.
    pub fn artisan_results(&self, id: FeatureId) -> Result<&Results, String> {
        self.artisan(id).map(|a| a.results.as_ref())
    }

    /// Changes the graph of the Artisan feature `feature`. Returns the id
    /// of the node or output it made. One undo step; a refused edit
    /// changes nothing and says why.
    pub fn artisan_edit(
        &mut self,
        feature: FeatureId,
        edit: &ArtisanEdit,
    ) -> Result<Option<u32>, String> {
        let rec = self.rec(|_| {
            Some(Step::Artisan {
                feature,
                edit: edit.clone(),
            })
        });
        let out = self.artisan_change(feature, edit, true);
        if out.is_err() {
            rec.discard();
        }
        out
    }

    /// As [`Session::artisan_edit`], without updating the part: the graph
    /// changes (one undo and journal step, as always), and the update waits for
    /// [`Session::artisan_update`]. The canvas edits so and runs the update as
    /// a long operation, on a worker thread behind the progress dialog
    /// (docs/design/long-operations.md): a graph that takes long never freezes
    /// the window.
    pub fn artisan_edit_deferred(
        &mut self,
        feature: FeatureId,
        edit: &ArtisanEdit,
    ) -> Result<Option<u32>, String> {
        let rec = self.rec(|_| {
            Some(Step::Artisan {
                feature,
                edit: edit.clone(),
            })
        });
        let out = self.artisan_change(feature, edit, false);
        if out.is_err() {
            rec.discard();
        }
        out
    }

    /// Updates the part after [`Session::artisan_edit_deferred`] edits.
    /// The blocks of a graph that came with its results from a file run too:
    /// the open canvas shows what each holds.
    pub fn artisan_update(&mut self) {
        self.refresh();
        let doc = &self.cx.doc;
        let open = self.graph_in_edit().and_then(|id| doc.feature(id));
        if let Some((id, FeatureKind::Artisan(a))) = open.map(|f| (f.id, &f.kind)) {
            if a.results.from_file {
                crate::artisan::evaluate(doc, id, a);
            }
        }
    }

    fn artisan_change(
        &mut self,
        feature: FeatureId,
        edit: &ArtisanEdit,
        update: bool,
    ) -> Result<Option<u32>, String> {
        if let Some(why) = self.cx.read_only {
            return Err(crate::i18n::tr(self.lang, why).to_owned());
        }
        let mut graph = self.artisan(feature)?.graph.clone();
        let made = edit.apply(&self.cx.doc, feature, &mut graph)?;
        self.refuse_new_cycle(feature, &graph.graph)?;
        if self.artisan(feature)?.graph != graph {
            let before = self.cx.doc.undo_depth();
            self.cx.doc.checkpoint();
            // Within an open canvas, an edit right after the group's last one
            // joins its undo step.
            if let Some(g) = self.artisan_edits.as_mut().filter(|g| g.feature == feature) {
                let base = match g.steps {
                    Some((base, last)) if last == before => {
                        self.cx.doc.fold_undo_since(base);
                        base
                    }
                    _ => before,
                };
                g.steps = Some((base, self.cx.doc.undo_depth()));
            }
            if let Some(FeatureKind::Artisan(a)) =
                self.cx.doc.feature_mut(feature).map(|f| &mut f.kind)
            {
                a.graph = graph;
            }
        }
        if update {
            self.refresh();
        }
        Ok(made)
    }

    /// Refuses the graph an edit would give when a block then drives a
    /// parameter it may not. A graph that was refused before the edit (a
    /// formula added since closed the cycle) can still be edited.
    fn refuse_new_cycle(
        &self,
        feature: FeatureId,
        graph: &kangal_artisan::Graph,
    ) -> Result<(), String> {
        let check = |g| crate::artisan_dimension::check(&self.cx.doc, feature, g);
        check(graph).or_else(|e| match check(&self.artisan(feature)?.graph.graph) {
            Ok(()) => Err(e),
            Err(_) => Ok(()),
        })
    }

    /// The part geometry nodes the selection in the view stands for (Reference
    /// from Part): one `part.reference@1` per selected feature, face, edge,
    /// vertex, sketch element or axis system part, in the order they were
    /// picked, stacked one under the other. The graph itself and what is no
    /// reference (a sketch point, a constraint) are left out; with nothing
    /// left the reason says what to pick.
    pub fn artisan_selection_fragment(&self, feature: FeatureId) -> Result<Fragment, String> {
        self.artisan(feature)?;
        let mut fragment = Fragment::default();
        let mut seen = Vec::new();
        for item in &self.cx.selection {
            if *item == crate::command::SelItem::Feature(feature) {
                continue;
            }
            let Some(r) = crate::transformation::reference_of(item) else {
                continue;
            };
            if seen.contains(&r) {
                continue;
            }
            let id = kangal_artisan::NodeId(fragment.nodes.len() as u32 + 1);
            let mut node = kangal_artisan::Node::new(id, crate::artisan_part::REFERENCE);
            node.options
                .insert("reference".into(), crate::artisan_part::stored(&r));
            fragment.nodes.push(node);
            fragment
                .positions
                .insert(id, [0.0, 110.0 * (fragment.nodes.len() - 1) as f32]);
            seen.push(r);
        }
        if fragment.is_empty() {
            return Err(crate::i18n::tr(self.lang, "ac_from_selection_empty").to_owned());
        }
        Ok(fragment)
    }

    /// Adds the part geometry nodes of the selection to the graph of
    /// `feature`, the first at `at` (`artisan_selection_fragment`), as one
    /// edit: one undo step, refused as a whole when one reference would
    /// make a cycle. Returns the first new node's id; the others follow.
    pub fn artisan_reference_selection(
        &mut self,
        feature: FeatureId,
        at: [f32; 2],
    ) -> Result<u32, String> {
        let fragment = self.artisan_selection_fragment(feature)?;
        let made = self.artisan_edit(
            feature,
            &ArtisanEdit::Paste {
                fragment,
                offset: at,
            },
        )?;
        made.ok_or_else(|| "no node was made".to_owned())
    }

    /// Evaluates the Artisan features and lets formulas read what they
    /// published (part of the change that made them, no undo step). A
    /// formula that drives a parameter a graph reads runs before the graph;
    /// a graph's output that a formula reads, before the formula. A few
    /// rounds settle chains of graphs and formulas; a cycle stops there.
    pub(crate) fn apply_artisan(&mut self) {
        const ROUNDS: usize = 8;
        // While a window computes what lacks beside it, a click is answered at
        // once: a graph too long for that is run with the rest.
        let at_once = self.holds_update() && crate::progress::current().is_none();
        for _ in 0..ROUNDS {
            let doc = &mut self.cx.doc;
            let changed = match at_once {
                true => crate::artisan::at_once(|| doc.apply_artisan()),
                false => doc.apply_artisan(),
            };
            if !changed {
                return;
            }
            // A changed number reaches the graphs that read it in the next
            // round even without formulas (it returned here).
            if !self.cx.doc.state.parameters.relations.is_empty() {
                self.cx.doc.apply_relations();
            }
        }
    }
}
