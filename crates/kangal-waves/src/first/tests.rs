// SPDX-License-Identifier: AGPL-3.0-or-later
//! First sizes against numbers worked out beside the program.

use super::*;

#[track_caller]
fn close(value: f64, wanted: f64, part: f64) {
    let off = (value - wanted).abs();
    assert!(off <= part * wanted.abs(), "{value} is not {wanted}");
}

/// The patch for 10 GHz of a book on a board of 2.2 and 1.588 mm.
#[test]
fn a_patch_has_the_sizes_of_the_book() {
    let kind = |resistance| Kind::Patch {
        permittivity: 2.2,
        height: 1.588,
        resistance,
    };
    let Some(First::Patch {
        width,
        length,
        feed,
        resistance,
        ..
    }) = kind(50.0).first(1e10)
    else {
        panic!("no patch");
    };
    close(width, 11.8503, 1e-5);
    close(length, 9.02351, 1e-5);
    close(resistance, 318.02, 3e-4);
    close(feed, 3.3407, 1e-4);
    assert_eq!(kind(400.0).first(1e10), None);
}

#[test]
fn a_horn_of_20_db() {
    let kind = Kind::Horn {
        gain: 100.0,
        guide: [22.86, 10.16],
    };
    let Some(First::Horn { opening, depth, .. }) = kind.first(1e10) else {
        panic!("no horn");
    };
    close(opening[0], 133.877, 1e-5);
    close(opening[1], 104.750, 1e-5);
    close(depth, 165.254, 1e-5);
    // No wave goes through the guide.
    assert_eq!(kind.first(5e9), None);
}

#[test]
fn the_others_scale_with_the_wave() {
    let wave = LIGHT / 3e8;
    let Some(First::Loop { resistance, .. }) = (Kind::Loop { around: 0.1 }).first(3e8) else {
        panic!("no loop");
    };
    close(resistance, 0.0197392, 1e-5);
    let Some(First::Row { rods, gain, .. }) = Kind::Row(RowLength::Twelve).first(3e8) else {
        panic!("no row");
    };
    assert_eq!(rods.len(), 12);
    // 2.2 waves from the first to the last.
    close(rods[11][0] - rods[0][0], 2.2 * wave, 1e-9);
    close(gain, 14.4, 1e-9);
}

/// Every outline is closed and the pieces of an antenna touch or stand apart,
/// but do not reach into each other.
#[test]
fn what_is_drawn_is_closed() {
    let patch = Kind::Patch {
        permittivity: 4.4,
        height: 1.6,
        resistance: 50.0,
    };
    let ring = Kind::Loop { around: 0.1 };
    let kinds = [Kind::Dipole, patch, Kind::Row(RowLength::Three), ring];
    for (kind, bodies) in kinds.into_iter().zip([3, 4, 5, 2]) {
        let drawn = kind.first(2.4e9).unwrap().drawn();
        assert_eq!(drawn.len(), bodies, "{kind:?}");
        for d in &drawn {
            assert!(d.thick > 0.0);
            for l in &d.loops {
                // Each end is shared by two pieces.
                let ends = l.iter().flat_map(|p| match p {
                    Piece::Line(e) => *e,
                    Piece::Arc { ends, .. } => *ends,
                });
                let ends: Vec<_> = ends.collect();
                for e in &ends {
                    let near = |o: &&[f64; 2]| (o[0] - e[0]).hypot(o[1] - e[1]) < 1e-9;
                    assert_eq!(ends.iter().filter(near).count(), 2, "{kind:?}");
                }
            }
        }
    }
}
