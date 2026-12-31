// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long the card and the processor take, for `docs/design/card.md`. Run
//! by hand on a computer that does nothing else:
//! `cargo test --release -p kangal-card --test times -- --ignored --nocapture`
//! `CELLS=30` gives the number of cells along the short sides.

mod common;

use common::{bar, difference, iterate};
use kangal_limits::{set_place, Place};
use kangal_linsolve::place::log;
use std::time::Instant;

#[test]
#[ignore = "measures time"]
fn the_times_of_both_places() {
    kangal_card::install();
    let cells: usize = (std::env::var("CELLS").ok()).map_or(12, |c| c.parse().unwrap());
    let thin = std::env::var("THIN").is_ok();
    let (mesh, p) = match thin {
        true => bar([200.0, 100.0, 2.0], [8 * cells, 4 * cells, 2], 0.3),
        false => bar([60.0, 30.0, 30.0], [2 * cells, cells, cells], 0.3),
    };
    println!("{} unknowns", 3 * mesh.nodes.len());
    let mut all = Vec::new();
    for place in [Place::Card, Place::Processor] {
        set_place(place);
        log::take();
        let start = Instant::now();
        let found = kangal_fe::solve_with(&mesh, &p, &iterate()).unwrap();
        println!("{place:?}: {:.2} s in all", start.elapsed().as_secs_f64());
        log::told(&log::take())
            .iter()
            .for_each(|l| println!("  {l}"));
        all.push(found.displacement);
    }
    println!("apart by {:.1e}", difference(&all[0], &all[1]));
}
