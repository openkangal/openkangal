// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the card does against the same arithmetic on the processor, and what
//! happens when it goes away or is stopped. Without a card there is nothing
//! to test: these say so and pass.

use super::*;
use crate::levels::Cycle;
use kangal_linsolve::place::outer;
use kangal_linsolve::{never, Coo, Csr, Operator};
use std::ops::Deref;
use std::sync::MutexGuard;

/// Some of these fill the card: one after the other.
static ALONE: Mutex<()> = Mutex::new(());

struct Own {
    cards: Cards,
    _alone: MutexGuard<'static, ()>,
}

impl Deref for Own {
    type Target = Cards;

    fn deref(&self) -> &Cards {
        &self.cards
    }
}

/// Heat through a block of `n` cubed points, one face held, the upper half of
/// a material that leads 2,000 times better.
fn block(n: usize) -> Csr {
    let at = |i: usize, j: usize, k: usize| i + n * (j + n * k);
    let mut a = Coo::new(n * n * n, n * n * n);
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let c = if k < n / 2 { 1.0 } else { 2000.0 };
                let own = at(i, j, k);
                if i == 0 {
                    a.push(own, own, c);
                }
                let next = [(i + 1, j, k), (i, j + 1, k), (i, j, k + 1)];
                for (i, j, k) in next.into_iter().filter(|t| t.0.max(t.1).max(t.2) < n) {
                    let other = at(i, j, k);
                    a.push(own, own, c);
                    a.push(other, other, c);
                    a.push(own, other, -c);
                    a.push(other, own, -c);
                }
            }
        }
    }
    a.to_csr()
}

fn cards() -> Option<Own> {
    let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let cards = Cards::default();
    match cards.card() {
        Ok(card) => {
            println!("{}", card.name);
            Some(Own {
                cards,
                _alone: alone,
            })
        }
        Err(why) => {
            println!("not tested: {why}");
            None
        }
    }
}

fn right(n: usize) -> Vec<f64> {
    (0..n).map(|i| ((i * 7919) % 101) as f64 - 40.0).collect()
}

#[test]
fn the_card_computes_what_the_processor_does() {
    let Some(cards) = cards() else { return };
    let a = block(40);
    let system = System::Single(&a);
    let levels = Levels::of(&system, &never).unwrap();
    let r = right(a.nrows);
    let single = levels.right(&r, 1.0);
    let mut z = vec![0.0; single.len()];
    let (energy, rounds) = Cycle(&levels).solve(&single, &mut z, 1e-4, 400);
    let mut here = vec![0.0; r.len()];
    levels.solution(&z, 1.0, &mut here);
    let there = cards.prepare(&system, &never).unwrap();
    let mut out = vec![0.0; r.len()];
    let aim = Aim {
        part: 1e-4,
        enough: 0.0,
    };
    let near = there.near(&r, &mut out, aim, &never).unwrap();
    println!(
        "{rounds} rounds here, {near:?} there; {:?}",
        cards.card().unwrap().trouble()
    );
    let energy = levels.energy(energy, 1.0);
    assert!((near.energy / energy - 1.0).abs() < 1e-4);
    assert!(near.rounds.abs_diff(rounds) <= 1);
    let size = here.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    for (a, b) in here.iter().zip(&out) {
        assert!((a - b).abs() < 1e-3 * size, "{a} {b}");
    }
}

/// The remainder computed anew in double precision is what counts.
#[test]
fn the_solution_is_exact_in_double_precision() {
    let Some(cards) = cards() else { return };
    let a = block(30);
    let there = cards.prepare(&System::Single(&a), &never).unwrap();
    let b = right(a.nrows);
    let found = outer(&a, &*there, &b, 1e-11, &never).unwrap();
    let mut y = vec![0.0; b.len()];
    a.apply(&found.x, &mut y);
    let left: f64 = b.iter().zip(&y).map(|(b, y)| (b - y).powi(2)).sum();
    let size: f64 = b.iter().map(|b| b * b).sum();
    println!(
        "{} rounds, {:.1e} left",
        found.iterations,
        (left / size).sqrt()
    );
    assert!((left / size).sqrt() < 1e-9);
}

#[test]
fn a_card_that_goes_away_is_said_and_opened_anew() {
    let Some(cards) = cards() else { return };
    let a = block(20);
    let system = System::Single(&a);
    let there = cards.prepare(&system, &never).unwrap();
    cards.card().unwrap().device.destroy();
    let b = right(a.nrows);
    let lost = outer(&a, &*there, &b, 1e-10, &never);
    assert_eq!(lost.unwrap_err(), Declined::Lost);
    let again = cards.prepare(&system, &never).unwrap();
    assert!(outer(&a, &*again, &b, 1e-10, &never).is_ok());
}

#[test]
fn too_much_is_refused_before_anything_is_made() {
    let Some(cards) = cards() else { return };
    let card = cards.card().unwrap();
    // No card has so much.
    let most = 1 << 40;
    assert_eq!(card.has_room(most), Err(Declined::Memory(most)));
    assert_eq!(card.has_room(1 << 20), Ok(()));
}

/// A card that other work has filled refuses and does not end the program;
/// with its memory back it computes.
#[test]
fn a_full_card_is_an_answer() {
    let Some(cards) = cards() else { return };
    let card = cards.card().unwrap();
    let mut all = Vec::new();
    for part in [128 << 20, 8 << 20, 1 << 16] {
        while all.len() < 5000 {
            match card.with_memory(part, || card.empty(part / 4)) {
                Ok(buffer) => all.push(buffer),
                Err(why) => {
                    assert_eq!(why, Declined::Memory(part));
                    break;
                }
            }
        }
    }
    let params = crate::card::Params::default();
    let small = card.with_memory(32, || (0..5000).map(|_| card.uniform(&params)).count());
    let a = block(40);
    let system = System::Single(&a);
    let full = cards.prepare(&system, &never).map(|_| ());
    println!(
        "{} buffers; small ones: {small:?}, a system: {full:?}",
        all.len()
    );
    for refused in [small.err(), full.err()].into_iter().flatten() {
        assert!(matches!(refused, Declined::Memory(_)), "{refused}");
    }
    all.iter().for_each(wgpu::Buffer::destroy);
    drop(all);
    let _ = card.settle(None);
    let there = cards.prepare(&system, &never).unwrap();
    assert!(outer(&a, &*there, &right(a.nrows), 1e-10, &never).is_ok());
}

#[test]
fn it_can_be_stopped() {
    let Some(cards) = cards() else { return };
    let a = block(30);
    let there = cards.prepare(&System::Single(&a), &never).unwrap();
    let b = right(a.nrows);
    let stopped = outer(&a, &*there, &b, 1e-10, &|| true);
    assert_eq!(stopped.unwrap_err(), Declined::Stopped);
}

/// The matrix of the next round of a flow is nearly that of the one before.
#[test]
fn new_numbers_are_taken_over() {
    let Some(cards) = cards() else { return };
    let mut a = block(30);
    let there = cards.prepare(&System::Cells(&a), &never).unwrap();
    // Three times as stiff, and somewhat stiffer still at one end.
    for r in 0..a.nrows {
        for k in a.indptr[r]..a.indptr[r + 1] {
            let c = a.indices[k] as usize;
            let both = (r + c) as f64 / (2 * a.nrows) as f64;
            a.vals[k] *= 3.0 + 0.2 * both;
        }
    }
    // The rows no longer sum to what they did: more on the diagonal.
    for r in 0..a.nrows {
        let k = a.position(r, r).unwrap();
        a.vals[k] *= 1.01;
    }
    assert!(there.renew(&System::Cells(&a)));
    let b = right(a.nrows);
    let found = outer(&a, &*there, &b, 1e-9, &never).unwrap();
    let mut y = vec![0.0; b.len()];
    a.apply(&found.x, &mut y);
    let off = b
        .iter()
        .zip(&y)
        .map(|(b, y)| (b - y).abs())
        .fold(0.0, f64::max);
    println!("{} rounds, off by {off:.1e}", found.iterations);
    assert!(off < 1e-6);
    // Another matrix is another matter.
    assert!(!there.renew(&System::Cells(&block(29))));
}
