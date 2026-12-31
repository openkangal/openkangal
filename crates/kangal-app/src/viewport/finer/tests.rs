// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes that follow the zoom.

use super::*;
use eframe::egui::vec2;
use kangal_core::build::ShapeData;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::kernel::transform::Transform;
use kangal_core::sketch::SketchEntity;
use kangal_core::view_settings::Accuracy;
use kangal_core::DVec2;

/// A ring of 200 mm radius, 20 wide and 10 high.
pub(in crate::viewport) fn ring() -> Session {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    for radius in [180.0, 200.0] {
        s.cx.doc
            .sketch_mut(sketch)
            .unwrap()
            .add(SketchEntity::Circle {
                center: DVec2::ZERO,
                radius,
            });
    }
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    s.click_empty();
    assert_eq!(s.cx.build.shapes.len(), 1, "{:?}", s.cx.build.errors);
    s
}

/// `count` copies of the only body in rows, as a product places them.
pub(in crate::viewport) fn copies(s: &mut Session, count: usize) {
    let first = s.cx.build.shapes[0].clone();
    for k in 1..count {
        let to = DVec3::new((k % 15) as f64, (k / 15) as f64, 0.0) * 450.0;
        let t = Transform::translation(to);
        s.cx.build.shapes.push(Built::new(ShapeData {
            feature: FeatureId(90_000 + k as u64),
            solid: first.solid.transformed(&t),
            mesh: first.mesh.placed(&t),
            faces: first.faces.clone(),
            merged: Vec::new(),
            lone: Vec::new(),
            index: first.index.placed(&t),
            moved: Some(t),
            from: Some(first.moved_from(&t)),
        }));
    }
}

struct Look {
    cam: Camera,
    ctx: Context,
    moving: bool,
    now: f64,
}

impl Look {
    fn at(scale: f64) -> Look {
        let mut cam = super::super::Viewport::default().cam;
        cam.scale = scale;
        Look {
            cam,
            ctx: Context::default(),
            moving: false,
            now: 100.0,
        }
    }

    fn follow(&mut self, finers: &mut Finers, s: &Session) {
        self.now += 1.0;
        let eye = Eye {
            cam: &self.cam,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0)),
            pixels_per_point: 1.0,
            slot: 0,
            views: 1,
            moving: self.moving,
            now: self.now,
            ctx: &self.ctx,
        };
        finers.follow(s, &s.visible(), &eye);
    }
}

fn at_once() -> Finers {
    Finers {
        at_once: true,
        ..Default::default()
    }
}

#[test]
fn a_ring_is_as_smooth_as_it_is_looked_at() {
    let s = ring();
    let shape = s.cx.build.shapes[0].clone();
    let own = shape.mesh.tris.len();
    let mut finers = at_once();
    let mut last = own;
    for scale in [2.0, 20.0, 200.0] {
        // Beside its middle nothing would be in sight: look at the rim.
        let mut look = Look::at(scale);
        look.cam.target = DVec3::new(200.0, 0.0, 5.0);
        look.follow(&mut finers, &s);
        let finer = finers.of_shape(&shape).expect("a finer mesh");
        assert!(finer.sag * scale <= 1.0 / 3.0, "{} at {scale}", finer.sag);
        assert!(finer.mesh.tris.len() > last);
        last = finer.mesh.tris.len();
        // The rims are as fine as the faces: no gaps between them.
        let on_faces: std::collections::HashSet<[u64; 3]> = (finer.mesh.tris.iter())
            .flat_map(|t| t.p.map(|p| p.to_array().map(f64::to_bits)))
            .collect();
        for p in finer.mesh.edges.iter().flatten() {
            assert!(on_faces.contains(&p.to_array().map(f64::to_bits)));
        }
    }
    // Far away its own mesh is enough.
    Look::at(0.05).follow(&mut finers, &s);
    assert!(finers.of_shape(&shape).is_none());
}

#[test]
fn a_small_change_of_the_zoom_draws_the_same_picture() {
    let s = ring();
    let mut finers = at_once();
    Look::at(3.0).follow(&mut finers, &s);
    let stamp = finers.stamp();
    for scale in [2.9, 2.0, 1.5] {
        Look::at(scale).follow(&mut finers, &s);
        assert_eq!(finers.stamp(), stamp, "{scale}");
    }
}

#[test]
fn the_parts_of_a_product_share_one_mesh() {
    let mut s = ring();
    copies(&mut s, 150);
    let mut finers = at_once();
    Look::at(3.0).follow(&mut finers, &s);
    assert_eq!(finers.entries.len(), 1);
    let shapes = &s.cx.build.shapes;
    let of = |k: usize| finers.of_shape(&shapes[k]).expect("a finer mesh");
    assert!(Arc::ptr_eq(&of(0), &of(149)));
    // In its place each stands where it was put.
    let (_, at) = shapes[149].base();
    let placed = Placement::new(&of(149), at);
    let (lo, hi) = placed.mesh().bounds().unwrap();
    let (own_lo, own_hi) = shapes[149].mesh.bounds().unwrap();
    assert!(lo.distance(own_lo) < 1.0 && hi.distance(own_hi) < 1.0);
}

/// Many bodies, each heavy by itself, do not have twice as many triangles
/// made as all of them may.
#[test]
fn the_finer_meshes_of_a_heavy_product_keep_to_their_share() {
    let s = ring();
    let own = s.cx.build.shapes[0].mesh.tris.len();
    let mut finers = at_once();
    let mut look = Look::at(200.0);
    look.cam.target = DVec3::new(200.0, 0.0, 5.0);
    look.follow(&mut finers, &s);
    let free = finers.triangles();
    let mut finers = at_once();
    look.follow(&mut finers, &s);
    // As if it stood in so many places that its own meshes are the budget.
    let e = finers.entries.values_mut().next().unwrap();
    (e.made, e.now) = (Vec::new(), None);
    e.places = BUDGET / own + 1;
    let eye = Eye {
        cam: &look.cam,
        rect: Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0)),
        pixels_per_point: 1.0,
        slot: 0,
        views: 1,
        moving: false,
        now: 200.0,
        ctx: &look.ctx,
    };
    finers.want(&s.cx.view, &eye);
    // Less fine, and round nevertheless.
    let short = finers.of_shape(&s.cx.build.shapes[0]).unwrap();
    assert!(short.sag * 200.0 <= 1.0, "{} mm", short.sag);
    assert!(
        finers.triangles() < free,
        "{} of {free}",
        finers.triangles()
    );
}

/// The greatest distance on the screen between the drawn rims and the true
/// circles, at the finest accuracy with no triangles left for the scene: in
/// full view and close up it is below a quarter of a pixel.
#[test]
fn rims_are_round_on_the_screen_when_the_budget_is_spent() {
    let mut s = ring();
    s.cx.view.accuracy = Accuracy::Finest;
    let shape = s.cx.build.shapes[0].clone();
    for (scale, target) in [(2.0, DVec3::ZERO), (200.0, DVec3::new(200.0, 0.0, 5.0))] {
        let mut finers = at_once();
        let mut look = Look::at(scale);
        look.cam.target = target;
        look.follow(&mut finers, &s);
        let e = finers.entries.values_mut().next().unwrap();
        (e.made, e.now) = (Vec::new(), None);
        e.places = 100 * BUDGET / e.triangles;
        let eye = Eye {
            cam: &look.cam,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0)),
            pixels_per_point: 1.0,
            slot: 0,
            views: 1,
            moving: false,
            now: 200.0,
            ctx: &look.ctx,
        };
        finers.want(&s.cx.view, &eye);
        let finer = finers.of_shape(&shape).expect("a mesh for the screen");
        let off = (finer.mesh.edges.iter()).map(|[a, b]| {
            let r = (0.5 * (*a + *b)).truncate().length();
            (r - 180.0).abs().min((r - 200.0).abs())
        });
        let most = scale * off.fold(0.0, f64::max);
        assert!(most <= 0.25 + 1e-6, "{most} pixels at {scale}");
    }
}

/// In a crowded scene a heavy body is not drawn with its own mesh while the
/// one for the screen is made; when none comes, it is.
#[test]
fn a_heavy_body_of_a_crowded_scene_is_a_box_until_its_mesh_is_there() {
    let s = ring();
    let shape = s.cx.build.shapes[0].clone();
    let mut finers = at_once();
    let look = Look::at(2.0);
    let eye = Eye {
        cam: &look.cam,
        rect: Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0)),
        pixels_per_point: 1.0,
        slot: 0,
        views: 1,
        moving: false,
        now: 1.0,
        ctx: &look.ctx,
    };
    finers.follow(&s, &s.visible(), &eye);
    assert!(!finers.awaits(&shape), "nothing is crowded");
    let (&key, e) = finers.entries.iter_mut().next().unwrap();
    (e.triangles, e.places) = (HEAVY + 1, CROWD / HEAVY + 1);
    let how = e.now.expect("a mesh of its own");
    finers.want(&s.cx.view, &eye);
    assert!(
        finers.crowded && !finers.awaits(&shape),
        "its mesh is there"
    );
    let e = finers.entries.get_mut(&key).unwrap();
    (e.made, e.now) = (Vec::new(), None);
    assert!(finers.awaits(&shape));
    finers.waiting = false;
    finers.keep(vec![Done {
        key,
        how,
        made: What::Own,
    }]);
    assert!(!finers.awaits(&shape) && finers.waiting, "drawn anew");
}

#[test]
fn fast_draws_what_the_update_made() {
    let mut s = ring();
    let mut finers = at_once();
    Look::at(20.0).follow(&mut finers, &s);
    assert!(finers.triangles() > 0);
    s.cx.view.accuracy = Accuracy::Standard;
    let stamp = finers.stamp();
    Look::at(20.0).follow(&mut finers, &s);
    assert!(finers.of_shape(&s.cx.build.shapes[0]).is_none());
    assert_ne!(finers.stamp(), stamp, "the picture is drawn anew");
}

/// A heavy body is not drawn with its own triangles, whatever is set, and
/// what is shown stays until another mesh is there.
#[test]
fn a_switch_of_the_accuracy_takes_nothing_from_sight() {
    let mut s = ring();
    let shape = s.cx.build.shapes[0].clone();
    let mut finers = at_once();
    let mut look = Look::at(5.0);
    look.follow(&mut finers, &s);
    let first = finers.of_shape(&shape).expect("a mesh for the screen");
    finers.at_once = false;
    s.cx.view.accuracy = Accuracy::Finest;
    look.follow(&mut finers, &s);
    assert!(finers.busy() && !finers.awaits(&shape));
    assert_eq!(finers.word(), Some("view_smoothing"));
    assert!(Arc::ptr_eq(&first, &finers.of_shape(&shape).unwrap()));
    let (settings, own) = fast::rule(
        &ViewSettings {
            accuracy: Accuracy::Standard,
            ..Default::default()
        },
        [15_000_000, 300].into_iter(),
    );
    assert_eq!((settings.accuracy, own), (Accuracy::Automatic, Some(300)));
}

/// The old mesh stays until the new one is there, and nothing is started
/// for a view that moves unless it looks bad.
#[test]
fn a_finer_mesh_comes_from_beside_the_window() {
    let s = ring();
    let shape = s.cx.build.shapes[0].clone();
    let mut finers = Finers::default();
    let mut look = Look::at(5.0);
    look.follow(&mut finers, &s);
    let wait = |finers: &mut Finers, look: &mut Look| {
        for _ in 0..2_000 {
            if !finers.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            look.follow(finers, &s);
        }
        panic!("the mesh never came");
    };
    wait(&mut finers, &mut look);
    let first = finers.of_shape(&shape).expect("a finer mesh");
    // A little further in while the hand moves: nothing new.
    look.moving = true;
    look.cam.scale = 12.0;
    look.follow(&mut finers, &s);
    assert!(!finers.busy());
    assert!(Arc::ptr_eq(&first, &finers.of_shape(&shape).unwrap()));
    // At rest it is made, and until then the first is drawn.
    look.moving = false;
    look.follow(&mut finers, &s);
    assert!(finers.of_shape(&shape).is_some());
    wait(&mut finers, &mut look);
    let second = finers.of_shape(&shape).unwrap();
    assert!(second.mesh.tris.len() > first.mesh.tris.len());
}

/// The preview of a command that keeps its solid follows the same rule.
#[test]
fn a_preview_is_as_smooth_as_a_body() {
    let mut s = ring();
    let solid = s.cx.build.shapes[0].solid.clone();
    let preview = kangal_core::kernel::tess::preview_mesh(&solid);
    s.cx.build.shapes.clear();
    let mut shown = s.visible();
    shown.preview = Some(&preview);
    let mut finers = at_once();
    let look = Look::at(20.0);
    let eye = Eye {
        cam: &look.cam,
        rect: Rect::from_min_size(Pos2::ZERO, vec2(16_000.0, 10_000.0)),
        pixels_per_point: 1.0,
        slot: 0,
        views: 1,
        moving: false,
        now: 1.0,
        ctx: &look.ctx,
    };
    finers.follow(&s, &shown, &eye);
    let mut finer = Vec::new();
    assert!(finers.of_preview(&preview, &mut |m, _| finer.push(m.tris.len())));
    assert_eq!(finer.len(), 1);
    assert!(finer[0] > preview.tris.len());
    // A mesh a command moved away from its solid is drawn as it is.
    let moved = Mesh {
        exact: preview.exact.clone(),
        ..preview.moved(&Transform::translation(DVec3::X * 500.0))
    };
    assert!(!preview::fits(&moved));
}

/// Parts about to be placed: one mesh for all places, each where it goes.
#[test]
fn the_places_of_a_preview_share_one_mesh() {
    let mut s = ring();
    let one = kangal_core::kernel::tess::preview_mesh(&s.cx.build.shapes[0].solid);
    s.cx.build.shapes.clear();
    let quarter = std::f64::consts::FRAC_PI_2;
    let upright = Transform::rotation(DVec3::ZERO, DVec3::X, quarter).unwrap();
    let mut preview = Mesh::default();
    for k in 0..100 {
        let to = Transform::translation(DVec3::Y * 450.0 * k as f64);
        preview.join(one.moved(&upright.then(&to)));
    }
    assert_eq!(preview.exact.len(), 100);
    assert!(preview::fits(&preview));
    let mut shown = s.visible();
    shown.preview = Some(&preview);
    let mut finers = at_once();
    let look = Look::at(2.0);
    let eye = Eye {
        cam: &look.cam,
        rect: Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0)),
        pixels_per_point: 1.0,
        slot: 0,
        views: 1,
        moving: false,
        now: 1.0,
        ctx: &look.ctx,
    };
    finers.follow(&s, &shown, &eye);
    assert_eq!(finers.entries.len(), 1);
    let (mut count, mut all) = (0, Mesh::default());
    let handed = finers.of_preview(&preview, &mut |m, normals| {
        assert_eq!(m.tris.len(), normals.len());
        assert!(m.tris.len() > one.tris.len());
        count += 1;
        all.join(m.clone());
    });
    assert!(handed);
    assert_eq!(count, 100);
    let ((lo, hi), (own_lo, own_hi)) = (all.bounds().unwrap(), preview.bounds().unwrap());
    assert!(lo.distance(own_lo) < 1.0 && hi.distance(own_hi) < 1.0);
}
