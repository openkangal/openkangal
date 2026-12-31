// SPDX-License-Identifier: AGPL-3.0-or-later
//! The levels with the arithmetic of a card, run on the processor, against
//! the factorisation: needs no card. Design: `docs/design/card.md`.

mod common;

use common::{bar, difference, iterate, Imitated};
use kangal_linsolve::place::{install, log};

/// Rounds of single precision each case may take in all: a change that makes
/// the levels worse is seen here.
#[test]
fn the_levels_give_the_solution_of_the_factor() {
    install(Box::new(Imitated));
    let cases = [
        ("compact", [60.0, 30.0, 30.0], [16, 8, 8], 0.3, 200),
        ("thin", [100.0, 20.0, 1.0], [30, 6, 1], 0.3, 600),
        ("thinner", [200.0, 20.0, 1.0], [60, 6, 1], 0.3, 900),
        (
            "nearly incompressible",
            [60.0, 30.0, 30.0],
            [12, 6, 6],
            0.49,
            600,
        ),
    ];
    for (name, size, cells, nu, most) in cases {
        println!("{name}");
        let (mesh, p) = bar(size, cells, nu);
        let direct = kangal_fe::solve(&mesh, &p).unwrap();
        log::take();
        let found = kangal_fe::solve_with(&mesh, &p, &iterate()).unwrap();
        let told = log::take();
        let off = difference(&found.displacement, &direct.displacement);
        println!("  off by {off:.1e}; {told:?}");
        assert!(off < 1e-6, "{name}: {off}");
        assert_eq!(told[0].card.as_deref(), Some("imitated"), "{name}");
        assert!(told[0].rounds <= most, "{name}: {}", told[0].rounds);
    }
}
