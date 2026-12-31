// SPDX-License-Identifier: AGPL-3.0-or-later
//! A file another program wrote is read (docs/format/kgeom.md):
//! `crates/kangal-core/tests/samples/geometry.kgeom`, with edges that have a gap
//! and the bought items of a graph.

use super::tests::results;
use super::*;
use crate::artisan::Results as Published;
use crate::item::Bought;
use crate::update::Step;
use std::path::PathBuf;

/// How far the edges of the bored plate lie off its faces.
const GAP: f64 = 4e-3;

/// The results of the other tests, the bored plate with gaps at its edges and
/// made by a graph that uses two screws.
fn example() -> Results {
    let mut all = results();
    let kept = &mut all.steps[1];
    let Step::Solid {
        result: Ok(body), ..
    } = &mut kept.step
    else {
        panic!("the bored plate");
    };
    let mut apart = Body::clone(body);
    apart.solid.edges.iter_mut().for_each(|e| e.gap = GAP);
    *body = Arc::new(apart);
    let screws = Bought {
        name: "ISO 4762 M4 x 12".into(),
        kind: "Screws".into(),
        count: 2.0,
        mass: Some(0.0016),
        ..Bought::default()
    };
    let published = Published {
        bought: vec![screws],
        ..Published::default()
    };
    kept.step = Step::Graph {
        results: Arc::new(published),
        given: Box::new(kept.step.clone()),
    };
    all.shapes.clear();
    all
}

fn assert_holds_both(back: &Results) {
    let Step::Graph { results, given } = &back.steps[1].step else {
        panic!("{:?}", back.steps[1].step);
    };
    assert_eq!(results.bought.len(), 1);
    assert_eq!(results.bought[0].count, 2.0);
    assert_eq!(results.bought[0].mass, Some(0.0016));
    let Step::Solid { result: Ok(b), .. } = &**given else {
        panic!("{given:?}");
    };
    assert!(b.solid.edges.iter().all(|e| e.gap == GAP));
    // The plate it was made of has none.
    let Step::Solid { result: Ok(b), .. } = &back.steps[0].step else {
        panic!("the plate");
    };
    assert!(b.solid.edges.iter().all(|e| e.gap == 0.0));
}

fn sample() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kangal-core/tests/samples/geometry.kgeom")
}

#[test]
fn gaps_and_bought_items_go_into_one_file() {
    assert_holds_both(&decode(&encode(&example()).unwrap()).unwrap());
}

/// The sample is written anew with a new version of the format: delete it,
/// then `WRITE_SAMPLES=1`.
#[test]
fn the_sample_of_another_kernel_is_read() {
    let path = sample();
    if std::env::var_os("WRITE_SAMPLES").is_some() && !path.exists() {
        let bytes = encode_as(&example(), "another kernel").unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    let bytes = std::fs::read(&path).unwrap_or_else(|e| {
        let path = path.display();
        panic!(
            "{path}: {e}; write it once: WRITE_SAMPLES=1 cargo test -p kangal-model sample_tests"
        )
    });
    let back = decode(&bytes).unwrap();
    assert!(back.steps.iter().all(|s| s.earlier));
    assert_holds_both(&back);
}
