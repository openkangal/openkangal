// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows and twins with known answers (docs/design/product-features.md).

use super::settle::{settle, Settled};
use super::*;
use crate::asm_constraint::State;
use crate::asm_flexible::AsBuilt;
use crate::product::{Link, LinkKind, Placement};
use std::f64::consts::{FRAC_PI_6, TAU};

fn link(id: &str) -> Link {
    Link {
        id: id.into(),
        kind: LinkKind::Part,
        name: id.into(),
        part_number: None,
        path: None,
        revision: None,
        extra: Default::default(),
    }
}

/// [`settle`] with nothing in the view.
fn settled(p: &mut Product, known: &Followed) -> Settled {
    let placed = p.clone();
    let (paths, inner, data) = Default::default();
    let built = AsBuilt {
        placed: &placed,
        shapes: &[],
        paths: &paths,
        inner: &inner,
        data: &data,
        changed: &[],
        threads: &Vec::new(),
    };
    settle(p, known, &built)
}

/// A pattern of `n` holes about z.
fn ring(id: RowId, n: u32) -> Followed {
    let turn = |k| Transform::rotation(DVec3::ZERO, DVec3::Z, TAU * k as f64 / n as f64).unwrap();
    let places = (0..n).map(|k| (k + 1, turn(k))).collect();
    let inside = Transform::identity();
    Followed {
        patterns: vec![(id, Ok(PatternPlaces { inside, places }))],
        own_planes: Vec::new(),
    }
}

/// A plate and a bolt in its hole at (50, 0, 10), followed by a row.
fn flange() -> (Product, ComponentId, RowId) {
    let mut p = Product::new();
    let plate = p.insert_document(None, link("Plate"), Placement::IDENTITY);
    let at = Placement::translation(DVec3::new(50.0, 0.0, 10.0));
    let bolt = p.insert_document(None, link("Bolt"), at).unwrap();
    let id = p.add_feature("Pattern", |id, name| {
        ProductFeature::Row(Row {
            id,
            name,
            of: vec![bolt],
            motion: RowMotion::Pattern(OnPattern {
                component: plate.unwrap(),
                path: Vec::new(),
                pattern: FeatureId(9),
                base: 1,
            }),
            copies: Vec::new(),
            left_out: Vec::new(),
        })
    });
    (p, bolt, id)
}

fn bolts(p: &Product) -> usize {
    let of = |c: &&crate::product::Component| c.document() == Some("Bolt");
    p.all().iter().filter(|c| of(c)).count()
}

fn at(p: &Product, c: ComponentId) -> DVec3 {
    p.world(c).unwrap().translation
}

#[test]
fn bolts_follow_the_holes() {
    let (mut p, _, row) = flange();
    let first = settled(&mut p, &ring(row, 6));
    assert_eq!(first.states, [(row, State::NotSatisfied)]);
    assert!(first.restructured);
    assert_eq!(bolts(&p), 6);
    assert!(settled(&mut p, &ring(row, 6)).is_still());
    let old: Vec<_> = p.row(row).unwrap().copies.clone();

    // Six holes become eight: two more bolts, the others stay the same ones.
    settled(&mut p, &ring(row, 8));
    assert_eq!(bolts(&p), 8);
    let now = &p.row(row).unwrap().copies;
    assert_eq!(
        &now[..5].iter().map(|k| &k.components).collect::<Vec<_>>(),
        &old.iter().map(|k| &k.components).collect::<Vec<_>>()
    );
    let second = at(&p, now[0].components[0]);
    let want = DVec3::new(35.355339, 35.355339, 10.0);
    assert!(second.distance(want) < 1e-6, "{second}");

    // One hole stays empty, also when others go and come back.
    let third = now[1].components[0];
    p.remove(third);
    assert_eq!(p.row(row).unwrap().left_out, [[3, 0]]);
    assert_eq!(bolts(&p), 7);
    settled(&mut p, &ring(row, 5));
    assert_eq!(bolts(&p), 4);
    settled(&mut p, &ring(row, 8));
    assert_eq!(bolts(&p), 7);
    p.check().unwrap();
}

#[test]
fn a_row_whose_hole_is_gone_leaves_all_where_it_is() {
    let (mut p, _, row) = flange();
    settled(&mut p, &ring(row, 6));
    let mut known = ring(row, 6);
    if let Ok(found) = &mut known.patterns[0].1 {
        found.places.remove(0);
    }
    let before = p.clone();
    let done = settled(&mut p, &known);
    assert_eq!(done.states, [(row, State::Broken("err_row_original_gone"))]);
    assert_eq!(p, before);
    // Not looked at yet: nothing is said and nothing moves.
    assert!(settled(&mut p, &Followed::default()).is_still());
    assert_eq!(p, before);
}

/// A bolt and its washer 40 apart, then 50; the original is taken along.
#[test]
fn a_row_takes_its_pitch_and_goes_with_its_originals() {
    let mut p = Product::new();
    let washer = p.insert_document(None, link("Washer"), Placement::IDENTITY);
    let up = Placement::translation(DVec3::Z * 2.0);
    let bolt = p.insert_document(None, link("Bolt"), up);
    let of = vec![washer.unwrap(), bolt.unwrap()];
    let settings = MultiSettings {
        count: 3,
        spacing: 40.0,
        ..Default::default()
    };
    let id = p.add_feature("Pattern", |id, name| {
        ProductFeature::Row(Row {
            id,
            name,
            of: of.clone(),
            motion: RowMotion::Spaced(Spaced {
                settings,
                line: None,
            }),
            copies: Vec::new(),
            left_out: Vec::new(),
        })
    });
    settled(&mut p, &Followed::default());
    assert_eq!(p.all().len(), 8);
    assert!(p.row_mut(id).unwrap().set_param("Spacing", 50.0));
    settled(&mut p, &Followed::default());
    let x = |p: &Product, i: usize| -> Vec<f64> {
        let copies = &p.row(id).unwrap().copies;
        copies.iter().map(|k| at(p, k.components[i]).x).collect()
    };
    for i in [0, 1] {
        assert_eq!(x(&p, i), [50.0, 100.0, 150.0]);
    }
    let to = Transform::translation(DVec3::new(5.0, 7.0, 0.0));
    let along = p.with_copies(vec![(of[0], to)]);
    assert_eq!(along.len(), 4);
    assert!(along[1].1.translation.distance(DVec3::new(55.0, 7.0, 0.0)) < 1e-12);
    // A place set free stays free, its component stays there.
    let free = p.row(id).unwrap().copies[1].components[1];
    assert!(p.set_free(free));
    assert!(settled(&mut p, &Followed::default()).is_still());
    assert_eq!(at(&p, free), DVec3::new(100.0, 0.0, 2.0));
    assert_eq!(p.leader(free), free);
}

#[test]
fn places_are_written_as_a_person_counts_them() {
    let (p, _, row) = flange();
    let mut r = p.row(row).unwrap().clone();
    assert_eq!(r.places_of("2, 5"), Some(vec![[2, 0], [5, 0]]));
    assert_eq!(r.place_text([5, 0]), "5");
    let grid = MultiSettings {
        layout: Layout::Grid,
        ..Default::default()
    };
    r.motion = RowMotion::Spaced(Spaced {
        settings: grid,
        line: None,
    });
    assert_eq!(r.places_of("3/2 1/4"), Some(vec![[2, 1], [0, 3]]));
    assert_eq!(r.place_text([2, 1]), "3/2");
    assert_eq!(r.places_of("0"), None);
    assert_eq!(r.places_of("third"), None);
}

/// A part at (70, 20, 5) turned by 30 degrees, mirrored about x = 0.
#[test]
fn a_twin_goes_where_its_original_is_mirrored() {
    let mut p = Product::new();
    let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, FRAC_PI_6).unwrap();
    let start = turn.then(&Transform::translation(DVec3::new(70.0, 20.0, 5.0)));
    let of = p.insert_document(None, link("Bracket"), Placement::from_transform(&start));
    let image = p.insert_document(None, link("Mirrored"), Placement::IDENTITY);
    let (of, image) = (of.unwrap(), image.unwrap());
    let id = p.add_feature("Symmetry", |id, name| {
        ProductFeature::Twin(Twin {
            id,
            name,
            of,
            image,
            way: TwinWay::Mirrored,
            origin: DVec3::ZERO,
            normal: DVec3::X,
            on: None,
        })
    });
    for step in [DVec3::ZERO, DVec3::new(3.0, -8.0, 1.0)] {
        let world = start.then(&Transform::translation(step));
        p.set_world(of, &world);
        let done = settled(&mut p, &Followed::default());
        assert_eq!(done.states, [(id, State::NotSatisfied)]);
        let to = p.world(image).unwrap();
        assert!(!to.is_mirror());
        let wanted = DVec3::new(-70.0 - step.x, 20.0 + step.y, 5.0 + step.z);
        assert!(to.translation.distance(wanted) < 1e-12);
        for q in [DVec3::X * 10.0, DVec3::new(1.0, 2.0, 3.0)] {
            // The twin's own part is the original mirrored about its yz.
            let own = DVec3::new(-q.x, q.y, q.z);
            let there = world.point(q);
            let there = DVec3::new(-there.x, there.y, there.z);
            assert!(to.point(own).distance(there) < 1e-9);
        }
    }
    p.remove(of);
    assert!(p.features.is_empty(), "nothing left to follow");
    assert!(p.component(image).is_some());
}
