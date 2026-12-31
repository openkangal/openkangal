// SPDX-License-Identifier: AGPL-3.0-or-later
//! Selecting geometry, the selection filter, view modes and the tree.

use super::*;

#[test]
fn faces_edges_and_vertices_are_selected_by_name() {
    use crate::naming::{Role, SubName};
    let mut s = padded();
    let pad = id_of(&s, "Pad.1");
    let shape = s.cx.build.shape(pad).unwrap();
    let top = (0..shape.faces.len())
        .find(|&f| shape.faces[f].role == Role::EndCap)
        .unwrap();
    let some_edge = 0;

    s.click_sub(pad, SubRef::Face(top), false);
    assert!(
        !s.cx.is_selected(pad),
        "a face is selected, not the whole pad"
    );
    assert!(
        s.cx.involves(pad),
        "but the pad is involved (tree highlight)"
    );
    assert_eq!(s.cx.selected_features().collect::<Vec<_>>(), vec![pad]);
    let SubName::Face(name) = s.cx.selected_subs(pad)[0].clone() else {
        panic!("expected a face")
    };
    assert_eq!(name.role, Role::EndCap);

    // Ctrl adds an edge; the pad is still listed once.
    s.click_sub(pad, SubRef::Edge(some_edge), true);
    assert_eq!(s.cx.selected_subs(pad).len(), 2);
    assert_eq!(s.cx.selected_features().count(), 1);

    // Hide/Show and Delete act on the pad behind the selected faces.
    assert!(s.enabled("delete"));
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.build.shapes.is_empty());
    assert!(s.cx.selection.is_empty());
}

#[test]
fn a_selected_face_that_disappears_is_dropped() {
    let mut s = padded();
    let pad = id_of(&s, "Pad.1");
    let sketch = id_of(&s, "Sketch.1");
    let right = {
        let shape = s.cx.build.shape(pad).unwrap();
        let element = s.cx.doc.sketch(sketch).unwrap().elements[1].id;
        (0..shape.faces.len())
            .find(|&f| {
                shape.faces[f].element == element
                    && shape.faces[f].role == crate::naming::Role::Side
            })
            .unwrap()
    };
    s.click_sub(pad, SubRef::Face(right), false);
    // Delete the element that swept the face, inside the sketch.
    s.activate(sketch);
    let element = s.cx.doc.sketch(sketch).unwrap().elements[1].id;
    s.click_element(element, false);
    s.run("delete");
    s.run("exit_sketch");
    assert!(s.cx.selected_subs(pad).is_empty());
}

#[test]
fn the_user_selection_filter_limits_what_can_be_picked() {
    let mut s = padded();
    let pad = id_of(&s, "Pad.1");
    let shape = s.cx.build.shape(pad).unwrap();
    let (face, edge, vertex) = (
        SelItem::Sub {
            feature: pad,
            name: shape.name_of(SubRef::Face(0)),
        },
        SelItem::Sub {
            feature: pad,
            name: shape.name_of(SubRef::Edge(0)),
        },
        SelItem::Sub {
            feature: pad,
            name: shape.name_of(SubRef::Vertex(0)),
        },
    );
    let (xy, sketch) = (
        SelItem::Feature(id_of(&s, "xy plane")),
        SelItem::Feature(id_of(&s, "Sketch.1")),
    );
    let solid = SelItem::Feature(pad);
    for item in [&face, &edge, &vertex, &xy, &sketch, &solid] {
        assert!(s.pickable(item), "everything is pickable by default");
    }
    for id in [
        "filter_point",
        "filter_curve",
        "filter_surface",
        "filter_volume",
    ] {
        assert_eq!(s.checked(id), Some(true));
    }
    assert_eq!(s.checked("pad"), None, "not a toggle");

    assert!(s.run("filter_surface"));
    assert_eq!(s.checked("filter_surface"), Some(false));
    assert!(!s.pickable(&face) && !s.pickable(&xy));
    assert!(s.pickable(&edge) && s.pickable(&solid));

    s.run("filter_curve");
    s.run("filter_point");
    assert!(!s.pickable(&edge) && !s.pickable(&sketch) && !s.pickable(&vertex));
    s.run("filter_volume");
    assert!(!s.pickable(&solid));

    // Toggling a filter does not end the running command, and filters
    // apply on top of what the command accepts.
    for id in ["filter_point", "filter_curve", "filter_volume"] {
        s.run(id);
    }
    s.click_empty();
    s.run("sketch");
    s.run("filter_surface");
    assert_eq!(s.active_id(), Some("sketch"));
    assert!(s.pickable(&xy) && s.pickable(&face));
    assert!(!s.pickable(&edge), "Sketch takes no edges");
    s.run("filter_surface");
    assert!(!s.pickable(&xy));
    s.run("filter_surface");
    s.click_empty();
    s.cancel();

    // Feature Element Filter: whole features; Geometrical Element
    // Filter: faces, edges and vertices.
    for id in ["filter_feature", "filter_geometry"] {
        assert_eq!(s.checked(id), Some(true));
    }
    s.run("filter_feature");
    assert!(!s.pickable(&solid) && !s.pickable(&sketch) && !s.pickable(&xy));
    assert!(s.pickable(&face) && s.pickable(&edge) && s.pickable(&vertex));
    s.run("filter_feature");
    s.run("filter_geometry");
    assert!(!s.pickable(&face) && !s.pickable(&edge) && !s.pickable(&vertex));
    assert!(s.pickable(&solid) && s.pickable(&sketch) && s.pickable(&xy));
}

#[test]
fn view_modes_and_render_style_are_choices() {
    use crate::command::ViewMode;
    let mut s = padded();
    let modes = [
        "view_shading",
        "view_shading_edges",
        "view_hidden_edges",
        "view_wireframe",
    ];
    let on = |s: &Session| -> Vec<&str> {
        modes
            .into_iter()
            .chain(["view_perspective", "view_parallel"])
            .filter(|id| s.checked(id) == Some(true))
            .collect()
    };
    assert_eq!(on(&s), vec!["view_shading_edges", "view_parallel"]);

    let state = s.cx.doc.state.clone();
    s.click_empty();
    s.run("pad");
    assert!(s.run("view_hidden_edges"));
    assert!(s.run("view_perspective"));
    assert_eq!(s.active_id(), Some("pad"), "the command keeps running");
    assert_eq!(on(&s), vec!["view_hidden_edges", "view_perspective"]);
    assert_eq!(s.cx.display.mode, ViewMode::HiddenEdges);
    assert!(s.cx.display.perspective);
    assert_eq!(s.cx.doc.state, state, "not part of the document");

    s.run("view_wireframe");
    s.run("view_parallel");
    assert_eq!(on(&s), vec!["view_wireframe", "view_parallel"]);
}

#[test]
fn tree_commands_specifications_center_graph_reframe_on() {
    let mut s = padded();
    assert_eq!(s.checked("view_specifications"), Some(true));
    assert!(s.run("view_specifications"));
    assert!(!s.cx.display.tree);
    s.run("view_specifications");
    assert!(s.cx.display.tree);

    s.click_empty();
    assert!(!s.enabled("center_graph") && !s.enabled("reframe_on"));
    let pad = id_of(&s, "Pad.1");
    s.click(pad, false);
    assert!(s.run("center_graph"));
    assert_eq!(s.cx.tree_focus, Some(pad));
    assert!(s.run("reframe_on"));
    assert_eq!(s.cx.last_view_request(), Some(ViewRequest::ReframeOn(pad)));
}

#[test]
fn trapped_items_replace_or_extend_the_selection() {
    let mut s = padded();
    let (pad, xy, sketch) = (
        id_of(&s, "Pad.1"),
        id_of(&s, "xy plane"),
        id_of(&s, "Sketch.1"),
    );
    assert_eq!(s.checked("trap_rectangle"), Some(true));
    assert!(s.run("trap_intersecting"));
    assert_eq!(s.checked("trap_rectangle"), Some(false));
    assert_eq!(s.cx.trap, crate::command::TrapMode::Intersecting);

    s.select_trapped(vec![SelItem::Feature(pad)], false);
    assert_eq!(selected(&s), vec![pad]);
    s.select_trapped(vec![SelItem::Feature(xy), SelItem::Feature(pad)], true);
    assert_eq!(selected(&s), vec![pad, xy], "added once each");
    s.select_trapped(vec![SelItem::Feature(sketch)], false);
    assert_eq!(selected(&s), vec![sketch]);

    // The User Selection Filter applies to traps too.
    s.run("filter_volume");
    s.select_trapped(vec![SelItem::Feature(pad), SelItem::Feature(xy)], false);
    assert_eq!(selected(&s), vec![xy]);

    // A running command ignores traps.
    s.run("pad");
    s.select_trapped(vec![SelItem::Feature(xy)], false);
    assert_eq!(s.active_id(), Some("pad"));
}
