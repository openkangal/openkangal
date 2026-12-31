// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the blocks of the open graph show in the 3D view: asked of the
//! session again only when the graph, its results, the selection or (by
//! steps) the zoom of the view change
//! (docs/design/artisan-core.md §16).

use super::*;
use kangal_core::command::Overlay;

#[derive(Debug, Default)]
pub(super) struct Preview {
    /// What it was made of.
    of: Option<(Arc<GraphDoc>, Arc<Results>, BTreeSet<NodeId>)>,
    /// How closely its curves were followed: a power of four, mm.
    step: i32,
    shown: Arc<Overlay>,
}

impl ArtisanCanvas {
    pub(super) fn refresh_preview(
        &mut self,
        session: &Session,
        id: FeatureId,
        graph: &Arc<GraphDoc>,
        results: &Arc<Results>,
    ) {
        // Four times finer than before, or coarser: worth asking again.
        let sag = session.cx.view.curve_sag(self.zoom_of_view);
        let step = (0.5 * sag.log2()).floor() as i32;
        let same = self.preview.step == step
            && self.preview.of.as_ref().is_some_and(|(g, r, selected)| {
                Arc::ptr_eq(g, graph) && Arc::ptr_eq(r, results) && *selected == self.selected
            });
        if same || self.update_asked {
            return;
        }
        self.preview = Preview {
            of: Some((graph.clone(), results.clone(), self.selected.clone())),
            step,
            shown: Arc::new(kangal_core::artisan::at_once(|| {
                session.artisan_preview(id, &self.inside, &self.selected, 4f64.powi(step))
            })),
        };
    }

    /// The pixels a millimetre of the part has in the 3D view.
    pub(crate) fn seen_at(&mut self, px_per_mm: f64) {
        self.zoom_of_view = px_per_mm;
    }

    /// What the 3D view draws over the part for the open graph.
    pub(crate) fn shown_in_view(&self) -> Option<Arc<Overlay>> {
        self.is_open().then(|| self.preview.shown.clone())
    }
}
