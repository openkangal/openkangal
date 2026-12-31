// SPDX-License-Identifier: AGPL-3.0-or-later
//! Showing the whole graph (docs/design/artisan-core.md §11). A large graph
//! then shows names only: asked for once more, its beginning is shown large
//! enough to read and to use.

use super::*;

/// Over a block the words of what it is of, and under it its course or its
/// time: they belong to it, for wires and for the view.
pub(super) const WORDS: f32 = 17.0;
/// Round a group, and the strip with its title over it (`labels.rs`).
const FRAME: f32 = 12.0;
const TITLE: f32 = 18.0;

/// `block` with the words over and under it.
pub(super) fn with_words(block: Rect, report: Option<&NodeReport>) -> Rect {
    let Some(report) = report else {
        return block;
    };
    let mut out = block;
    if report.caption.is_some() {
        out.min.y -= WORDS;
    }
    if report.course.is_some() {
        out.max.y += WORDS;
    }
    out
}

impl ArtisanCanvas {
    /// The whole graph is asked for by hand; again while it is shown, so
    /// large that it can be read.
    pub(super) fn ask_fit(&mut self) {
        self.fit_asked = true;
        self.fit_by_hand = true;
    }

    /// All there is to see: blocks with their words, designs between them,
    /// titles of groups, notes.
    fn whole(&self, graph: &GraphDoc) -> Option<Rect> {
        let report = self.report.as_ref().map(|c| &c.report);
        let of = |id: NodeId| report.and_then(|r| r.node(id));
        let places = view::places(graph);
        let hubs = self.way_round();
        let hubs = hubs.map_or_else(Vec::new, |way| design_way::hubs(way, &places));
        let blocks = places.iter().map(|(id, r)| with_words(*r, of(*id)));
        let groups = graph.layout.groups.iter().filter_map(|g| {
            let own = g.nodes.iter().filter_map(|id| places.get(id)).copied();
            let mut frame = own.reduce(|a, b| a.union(b))?.expand(FRAME);
            frame.min.y -= TITLE;
            Some(frame)
        });
        let notes = graph.layout.notes.iter();
        let notes = notes.map(|n| Rect::from_min_size(egui::pos2(n.at[0], n.at[1]), Vec2::ZERO));
        blocks
            .chain(groups)
            .chain(notes)
            .chain(hubs.into_iter().map(|h| h.rect))
            .reduce(|a, b| a.union(b))
    }

    pub(super) fn fit(&mut self, graph: &GraphDoc, rect: Rect) {
        let by_hand = std::mem::take(&mut self.fit_by_hand);
        let before = self.cam;
        let whole = self.whole(graph);
        self.cam.fit(whole, rect);
        let is_same = (self.cam.zoom - before.zoom).abs() < 1e-3
            && (self.cam.pan - before.pan).length() < 1.0;
        if let Some(whole) = whole.filter(|_| by_hand && is_same && self.cam.zoom < view::NEAR) {
            self.cam.begin(whole, view::NEAR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(count: u32) -> GraphDoc {
        let mut graph = GraphDoc::default();
        let registry = kangal_core::artisan::registry();
        for n in 0..count {
            let id = graph.graph.add_node(registry, "math.add@1").unwrap();
            graph.layout.positions.insert(id, [250.0 * n as f32, 0.0]);
        }
        graph
    }

    #[test]
    fn asked_once_more_a_large_graph_is_shown_to_be_read() {
        let (mut canvas, graph) = (ArtisanCanvas::default(), chain(20));
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 600.0));
        canvas.fit(&graph, rect);
        let all = canvas.cam.zoom;
        assert!(all < view::NEAR, "names only: {all}");
        // The window fits it by itself: it stays.
        canvas.fit(&graph, rect);
        assert_eq!(canvas.cam.zoom, all);
        canvas.ask_fit();
        canvas.fit(&graph, rect);
        assert_eq!(canvas.cam.zoom, view::NEAR);
        let first = canvas.cam.to_screen(Pos2::ZERO);
        assert!(rect.contains(first), "it begins with the first: {first:?}");
        // And back to all of it.
        canvas.ask_fit();
        canvas.fit(&graph, rect);
        assert_eq!(canvas.cam.zoom, all);
    }

    #[test]
    fn a_small_graph_is_as_large_as_ever() {
        let (mut canvas, graph) = (ArtisanCanvas::default(), chain(2));
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 600.0));
        for _ in 0..2 {
            canvas.ask_fit();
            canvas.fit(&graph, rect);
            assert!(canvas.cam.zoom > 1.0);
        }
    }

    #[test]
    fn the_words_belong_to_the_block() {
        let block = Rect::from_min_size(Pos2::ZERO, egui::vec2(170.0, 60.0));
        assert_eq!(with_words(block, None), block);
        let report = |caption: Option<&str>, course: Option<&str>| NodeReport {
            node: NodeId(1),
            state: kangal_core::artisan::engine::NodeState::Ok,
            outputs: Vec::new(),
            cached: false,
            millis: None,
            took: None,
            listing: Vec::new(),
            label: None,
            caption: caption.map(str::to_owned),
            course: course.map(str::to_owned),
            typed: Vec::new(),
            hints: Vec::new(),
        };
        let over = with_words(block, Some(&report(Some("Analysis1"), None)));
        assert_eq!((over.top(), over.bottom()), (-WORDS, 60.0));
        let both = with_words(block, Some(&report(Some("Analysis1"), Some("5 > 7"))));
        assert_eq!((both.top(), both.bottom()), (-WORDS, 60.0 + WORDS));
    }
}
