// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many motions by parts: a net of springs of 30 by 22 places over a unit
//! square, against the same found with full matrices.

use crate::assert_near;
use kangal_condensed::{by_parts, swings, ByParts, Full, Part};
use kangal_linsolve::{never, Coo, Csr};

const NET: [usize; 2] = [30, 22];

/// Its mass ties neighbours too, a tenth of the own one, so that this way is
/// looked at as well.
fn net() -> Part {
    let [p, q] = NET;
    let stiff = [p, q].map(|n| ((n + 1) * (n + 1)) as f64);
    let size = p * q;
    let (mut k, mut m) = (Coo::new(size, size), Coo::new(size, size));
    for i in 0..p {
        for j in 0..q {
            let own = i * q + j;
            k.push(own, own, 2.0 * (stiff[0] + stiff[1]));
            m.push(own, own, 1.0);
            let next = [
                (i + 1 < p, own + q, stiff[0]),
                (j + 1 < q, own + 1, stiff[1]),
            ];
            for (_, other, s) in next.into_iter().filter(|n| n.0) {
                for (r, c) in [(own, other), (other, own)] {
                    k.push(r, c, -s);
                    m.push(r, c, 0.1);
                }
            }
        }
    }
    let mut kept = Coo::new(1, size);
    kept.push(0, 0, 1.0);
    Part {
        stiffness: k.to_csr(),
        mass: m.to_csr(),
        kept: kept.to_csr(),
    }
}

#[test]
fn forty_motions_by_parts_are_those_of_the_whole() {
    let part = net();
    let full = |a: &Csr| Full {
        size: a.nrows,
        values: a.to_dense(),
    };
    let (whole, _) = swings(&full(&part.stiffness), &full(&part.mass)).unwrap();
    let highest = (0.5 * (whole[39] + whole[40])).sqrt();
    // Cut once, and again and again; one trial of each with own numbers gave
    // 4.4e-5, 2e-6, 3.0e-4 and 9.2e-6.
    for (piece, cut, within) in [
        (400, 5.0, 1e-4),
        (400, 10.0, 1e-5),
        (60, 5.0, 1e-3),
        (60, 10.0, 3e-5),
    ] {
        let how = ByParts {
            highest,
            cut,
            piece,
            memory: usize::MAX,
            stopped: &never,
        };
        let found = by_parts(&part, &how).unwrap();
        assert_eq!(found.len(), 40, "{piece} {cut}");
        for ((square, vector), want) in found.iter().zip(&whole) {
            assert!(*square > want * (1.0 - 1e-9), "never too low");
            assert_near(*square, *want, within * want);
            assert_eq!(vector.len(), part.size());
        }
    }
}
