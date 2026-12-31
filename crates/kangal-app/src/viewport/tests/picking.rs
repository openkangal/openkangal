// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of picking faces, edges, vertices and open bodies.

use super::*;

#[test]
fn every_face_edge_and_vertex_of_a_reference_part_can_be_picked() {
    let s = l_part();
    let shape = &s.cx.build.shapes[0];
    assert_eq!(shape.solid.faces.len(), 8);
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    let views = [
        (DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0)),
        (DVec3::new(1.0, -1.0, 0.0), DVec3::new(1.0, 1.0, -2.0)),
        (y, z),
        (-y, z),
        (x, z),
        (-x, z),
        (x, y),
        (x, -y),
    ];
    let mut found: std::collections::HashSet<SubRef> = Default::default();
    for perspective in [false, true] {
        for (right, up) in views {
            let mut vp = Viewport {
                rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0)),
                ..Default::default()
            };
            vp.cam.rot = looking(right, up);
            vp.cam = vp.fit(&s, vp.rect);
            vp.cam.perspective = perspective;
            let center = vp.rect.center();
            let mut try_at = |p: DVec3, want: SubRef| {
                let at = vp.cam.project(center, p).0;
                if vp.pick(&s, center, at) == Some(Pick::Sub(shape.feature, want)) {
                    found.insert(want);
                }
            };
            for (v, p) in shape.solid.vertices.iter().enumerate() {
                try_at(*p, SubRef::Vertex(v));
            }
            for (i, [a, b]) in shape.mesh.edges.iter().enumerate() {
                try_at(
                    a.lerp(*b, 0.5),
                    SubRef::Edge(shape.mesh.edge_of[i] as usize),
                );
            }
            for t in &shape.mesh.tris {
                try_at(
                    (t.p[0] + t.p[1] + t.p[2]) / 3.0,
                    SubRef::Face(t.face as usize),
                );
            }
        }
    }
    let all = (0..shape.solid.faces.len())
        .map(SubRef::Face)
        .chain((0..shape.solid.edges.len()).map(SubRef::Edge))
        .chain((0..shape.solid.vertices.len()).map(SubRef::Vertex));
    let missing: Vec<SubRef> = all.filter(|sub| !found.contains(sub)).collect();
    assert!(missing.is_empty(), "never picked: {missing:?}");
}

/// A sketch behind a face is hidden there and not picked (the bottle's bottom
/// over the neck's sketch circle); seen from the side it lies on, it is.
#[test]
fn a_sketch_behind_a_face_is_not_picked() {
    let mut s = l_part();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.run("line");
    s.point(DVec2::new(5.0, 5.0), 0.0);
    s.point(DVec2::new(10.0, 5.0), 0.0);
    s.run("exit_sketch");
    s.click_empty();
    let sketch = s.cx.doc.state.features.last().unwrap().id;
    let body = feature_named(&s, "PartBody");
    let middle = DVec3::new(7.5, 5.0, 0.0);
    let pick = |vp: &Viewport| {
        let center = vp.rect.center();
        vp.pick(&s, center, vp.cam.project(center, middle).0)
    };
    // From above the pad's top face (z = 15) is in front of the line.
    let above = view_from(&s, DVec3::X, DVec3::Y);
    assert!(
        matches!(pick(&above), Some(Pick::Sub(f, SubRef::Face(_))) if f == body),
        "{:?}",
        pick(&above)
    );
    // From below the line lies on the bottom face: the line wins.
    let below = view_from(&s, DVec3::X, -DVec3::Y);
    assert_eq!(pick(&below), Some(Pick::Feature(sketch)));
}

/// While Edge Fillet waits for edges, a click on an edge that a sheet and a
/// wire share with the solid gives the solid's edge (the open bodies' edges are
/// not what a fillet takes).
#[test]
fn a_fillet_takes_the_solid_edge_under_open_bodies() {
    let mut s = open_bodies_part();
    let wire = feature_named(&s, "Extract.2");
    let body = feature_named(&s, "PartBody");
    assert!(s.run("edge_fillet"));
    let above = view_from(&s, DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0));
    let center = above.rect.center();
    for p in edge_middles(&s, wire) {
        let got = above.pick(&s, center, above.cam.project(center, p).0);
        assert!(
            matches!(got, Some(Pick::Sub(f, SubRef::Edge(_))) if f == body),
            "{got:?}"
        );
    }
}

/// Of edges or vertices drawn on the same pixels (one behind the other in the
/// view's direction) the front one is picked; a clearly nearer one on screen
/// still wins over a closer one in depth.
#[test]
fn coincident_candidates_give_the_front_one() {
    let (back, front, aside) = (FeatureId(1), FeatureId(2), FeatureId(3));
    let same_pixels = [(2.0, 90.0, back, 4), (2.3, 10.0, front, 7)];
    assert_eq!(frontmost(&same_pixels), Some((front, 7)));
    let apart = [(1.0, 90.0, back, 4), (5.0, 10.0, aside, 0)];
    assert_eq!(frontmost(&apart), Some((back, 4)));
    assert_eq!(frontmost(&[]), None);
}

fn view_from(s: &Session, right: DVec3, up: DVec3) -> Viewport {
    let mut vp = Viewport {
        rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0)),
        ..Default::default()
    };
    vp.cam.rot = looking(right, up);
    vp.cam = vp.fit(s, vp.rect);
    vp
}

/// The middle of every curve of `f`'s result.
fn edge_middles(s: &Session, f: FeatureId) -> Vec<DVec3> {
    let solid = &s.cx.build.shape(f).unwrap().solid;
    solid
        .edges
        .iter()
        .map(|e| e.eval(0.5 * (e.t0 + e.t1)))
        .collect()
}

/// G3: a sheet of a face, a wire of edges and points at corners are
/// picked before the solid they lie on (the thinnest first), only where
/// they are seen, through the User Selection Filter, and not when hidden.
#[test]
fn open_bodies_are_picked_before_the_solid_they_lie_on() {
    let mut s = open_bodies_part();
    let (sheet, wire, points) = (
        feature_named(&s, "Extract.1"),
        feature_named(&s, "Extract.2"),
        feature_named(&s, "Extract.3"),
    );
    let body = feature_named(&s, "PartBody");
    let above = view_from(&s, DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0));
    let below = view_from(&s, DVec3::new(-1.0, 1.0, 0.0), DVec3::new(1.0, 1.0, -2.0));
    let pick = |s: &Session, vp: &Viewport, p: DVec3| {
        let center = vp.rect.center();
        vp.pick(s, center, vp.cam.project(center, p).0)
    };
    let on_top = DVec3::new(45.0, 30.0, 10.0);
    assert_eq!(
        pick(&s, &above, on_top),
        Some(Pick::Sub(sheet, SubRef::Face(0)))
    );
    for (e, p) in edge_middles(&s, wire).into_iter().enumerate() {
        assert_eq!(pick(&s, &above, p), Some(Pick::Sub(wire, SubRef::Edge(e))));
    }
    let corners = s.cx.build.shape(points).unwrap().solid.vertices.clone();
    for (v, p) in corners.iter().enumerate() {
        assert_eq!(
            pick(&s, &above, *p),
            Some(Pick::Sub(points, SubRef::Vertex(v)))
        );
    }
    // The sheet is seen from below only through the solid: its face there
    // is the solid's bottom.
    let seen = pick(&s, &below, on_top);
    assert!(
        matches!(seen, Some(Pick::Sub(f, SubRef::Face(_))) if f == body),
        "{seen:?} {body:?} {:?}",
        below.view_direction()
    );
    // A free edge of the sheet not on the wire: the sheet's.
    let bore_side = DVec3::new(20.0, 12.0, 10.0);
    assert!(matches!(
        pick(&s, &above, bore_side),
        Some(Pick::Sub(f, SubRef::Edge(_))) if f == sheet
    ));

    // Geometrical Element Filter off: a click takes the feature.
    let wire_middle = edge_middles(&s, wire)[0];
    s.run("filter_geometry");
    assert_eq!(pick(&s, &above, wire_middle), Some(Pick::Feature(wire)));
    assert_eq!(pick(&s, &above, corners[0]), Some(Pick::Feature(points)));
    assert_eq!(pick(&s, &above, on_top), Some(Pick::Feature(sheet)));
    s.run("filter_geometry");
    // Curve Filter off: no wire, no edge; the sheet's face beside it.
    s.run("filter_curve");
    assert_eq!(
        pick(&s, &above, wire_middle.lerp(on_top, 0.02)),
        Some(Pick::Sub(sheet, SubRef::Face(0)))
    );
    s.run("filter_curve");

    // Hidden, the wire is not picked: the sheet's edge under it is.
    s.click(wire, false);
    assert!(s.run("hide_show"));
    s.click_empty();
    assert!(matches!(
        pick(&s, &above, wire_middle),
        Some(Pick::Sub(f, SubRef::Edge(_))) if f == sheet
    ));
}

/// G3: a sheet's faces go to the two-sided buffer (a transparent one
/// with both windings), its free edges in their own colour; a wire's
/// curves to the buffer drawn in every mode; a point body draws no
/// mesh (its crosses are painted).
#[test]
fn open_bodies_go_to_their_own_scene_buffers() {
    let s = open_bodies_part();
    let buffers = |name: &str, opacity: u8| {
        let shape = s.cx.build.shape(feature_named(&s, name)).unwrap();
        let looks = vec![
            FaceLook {
                opacity,
                ..FaceLook::DEFAULT
            };
            shape.solid.faces.len()
        ];
        let mut b = SceneBuffers::default();
        let paint = edge_paint(&s, shape, &kangal_core::graphics::LineLook::DEFAULT, false);
        b.push(
            &shape.mesh,
            shape.solid.kind(),
            SOLID,
            &paint,
            &[],
            &looks,
            None,
        );
        (b, shape.mesh.tris.len() * 3)
    };
    let colours = |lines: &[gpu::LineVertex]| {
        let mut c: Vec<[f32; 4]> = lines.iter().map(|v| v.color).collect();
        c.dedup();
        c
    };
    let (solid, n) = buffers("PartBody", 100);
    assert_eq!((solid.faces.len(), solid.sheets.len()), (n, 0));
    assert!(solid.curves.is_empty());
    assert_eq!(colours(&solid.edges), vec![rgba(EDGE)]);

    let (sheet, n) = buffers("Extract.1", 100);
    assert_eq!((sheet.faces.len(), sheet.sheets.len()), (0, n));
    assert!(sheet.curves.is_empty() && !sheet.edges.is_empty());
    assert_eq!(colours(&sheet.edges), vec![rgba(FREE_EDGE)]);
    let (clear, n) = buffers("Extract.1", 40);
    assert_eq!((clear.sheets.len(), clear.clear.len()), (0, 2 * n));

    let (wire, _) = buffers("Extract.2", 100);
    assert!(wire.edges.is_empty() && wire.faces.is_empty() && wire.sheets.is_empty());
    assert_eq!(colours(&wire.curves), vec![rgba(WIRE)]);

    let (points, _) = buffers("Extract.3", 100);
    assert!(points.edges.is_empty() && points.curves.is_empty() && points.faces.is_empty());
}

/// A section through a part: the cut hides what is behind it and is none to
/// pick; what is cut away is not in the way; the inside can be picked.
#[test]
fn a_section_opens_the_part_for_the_cursor() {
    use kangal_core::view_settings::Cut;
    let mut s = l_part();
    let feature = s.cx.build.shapes[0].feature;
    let mut vp = Viewport {
        rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0)),
        ..Default::default()
    };
    // From the front (+X): the end of the long leg is nearest.
    vp.cam.rot = looking(DVec3::Y, DVec3::Z);
    vp.cam = vp.fit(&s, vp.rect);
    let center = vp.rect.center();
    let at = |vp: &Viewport, y: f64| vp.cam.project(center, DVec3::new(0.0, y, 7.0)).0;
    let face = |s: &Session, vp: &Viewport, y: f64| match vp.pick(s, center, at(vp, y)) {
        Some(Pick::Sub(f, SubRef::Face(i))) if f == feature => {
            let shape = &s.cx.build.shapes[0];
            Some(shape.solid.faces[i].plane().unwrap().origin.x)
        }
        None => None,
        other => panic!("{other:?}"),
    };
    assert_eq!(face(&s, &vp, 5.0), Some(40.0));
    assert_eq!(face(&s, &vp, 20.0), Some(15.0));
    // Cut at x = 25, the end taken away: the leg shows the cut, the other
    // wall behind it is still there.
    let section = &mut s.cx.view.section;
    section.on = true;
    section.cuts[0] = Cut::new(DVec3::new(25.0, 0.0, 0.0), DVec3::X).unwrap();
    assert_eq!(face(&s, &vp, 5.0), None);
    assert_eq!(face(&s, &vp, 20.0), Some(15.0));
    // Not filled, the far wall is seen through the opening.
    s.cx.view.section.caps = false;
    assert_eq!(face(&s, &vp, 5.0), Some(0.0));
    let inside = DVec3::new(10.0, 5.0, 7.0);
    assert!(!vp.is_hidden(&s, inside));
    s.cx.view.section.caps = true;
    assert!(vp.is_hidden(&s, inside));
}

/// Turning about an axis keeps the axis where it is on the screen, and the
/// view angle leaves what is at the target at its size.
#[test]
fn turning_about_an_axis_keeps_it_in_place() {
    let s = l_part();
    let mut vp = Viewport {
        rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0)),
        ..Default::default()
    };
    vp.cam = vp.fit(&s, vp.rect);
    let rect = vp.rect;
    let (origin, axis) = (DVec3::new(40.0, 10.0, 0.0), DVec3::Z);
    let before = [0.0, 15.0].map(|z| vp.screen_of(origin + axis * z));
    let request = ViewRequest::TurnAbout {
        origin,
        axis,
        angle: 1.1,
    };
    vp.apply_one(&s, request, rect);
    vp.cam = vp.goal.take().unwrap();
    let after = [0.0, 15.0].map(|z| vp.screen_of(origin + axis * z));
    for (a, b) in before.iter().zip(&after) {
        assert!(a.distance(*b) < 1e-2, "{a:?} {b:?}");
    }
    // A view read back by its state is the same view.
    let state = vp.camera_state(rect);
    let cam = vp.cam;
    vp.apply_one(&s, ViewRequest::Camera(state), rect);
    let back = vp.goal.take().unwrap();
    assert!((back.scale / cam.scale - 1.0).abs() < 1e-9);
    assert_eq!(back.target, cam.target);
}

/// Zoomed in on a large rim, the pieces of the mesh lie far beside the
/// exact edge: the edge is picked where it is.
#[test]
fn a_round_edge_is_picked_where_it_is_however_far_one_zooms_in() {
    let s = finer::tests::ring();
    let mut vp = view_from(&s, DVec3::X, DVec3::Y);
    vp.cam.scale = 400.0;
    // Half way between two corners of the mesh, which has 64 round it.
    let angle = std::f64::consts::PI / 64.0;
    let at = |radius: f64| DVec3::new(radius * angle.cos(), radius * angle.sin(), 10.0);
    let rim = at(200.0);
    vp.cam.target = rim;
    let center = vp.rect.center();
    let pick = |p: DVec3| vp.pick(&s, center, vp.cam.project(center, p).0);
    let got = pick(rim);
    assert!(
        matches!(got, Some(Pick::Sub(_, SubRef::Edge(_)))),
        "{got:?}"
    );
    // Where the piece of the mesh lies there is no edge: a face.
    let chord = at(200.0 * angle.cos() - 0.01);
    let got = pick(chord);
    assert!(
        matches!(got, Some(Pick::Sub(_, SubRef::Face(_)))),
        "{got:?}"
    );
}

/// The same for the curves of the sketch being edited: a small arc and a
/// spline, zoomed in.
#[test]
fn a_sketch_curve_is_drawn_and_picked_as_it_is() {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(id).unwrap();
    let arc = SketchEntity::Arc {
        center: DVec2::ZERO,
        start: DVec2::new(0.5, 0.0),
        end: DVec2::new(0.0, 0.5),
    };
    let spline = SketchEntity::Spline {
        points: vec![
            DVec2::new(5.0, 0.0),
            DVec2::new(9.0, 4.0),
            DVec2::new(14.0, -3.0),
        ],
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let sketch = s.cx.doc.sketch_mut(id).unwrap();
    let ids = [sketch.add(arc.clone()), sketch.add(spline.clone())];
    let mut vp = view_from(&s, DVec3::X, DVec3::Y);
    let exact = spline.exact_curve().unwrap();
    let [t0, t1] = exact.domain();
    let on = [
        (ids[0], DVec2::from_angle(0.7) * 0.5, &arc),
        (ids[1], exact.eval(t0 + 0.37 * (t1 - t0)), &spline),
    ];
    for (id, p, curve) in on {
        vp.cam.scale = 20_000.0;
        vp.cam.target = plane.point(p, 0.0);
        let center = vp.rect.center();
        assert_eq!(vp.pick_element(&s, center, center), Some(id));
        // What is drawn goes through the same place, within a pixel.
        let nearest = (vp.curve_segments(&s, center, &plane, curve).iter())
            .map(|[a, b]| {
                let [a, b] = [a, b].map(|q| vp.cam.project(center, plane.point(*q, 0.0)).0);
                dist_to_segment(center, a, b)
            })
            .fold(f32::INFINITY, f32::min);
        assert!(nearest <= 0.5, "{nearest}");
    }
}
