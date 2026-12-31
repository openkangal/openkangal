// SPDX-License-Identifier: AGPL-3.0-or-later
//! Damages a small valid file at random and hands it to its reader (tests
//! only; `kangal-commands` takes this file by its path). A fixed seed: a file
//! that ends a reader can be made again from the name and the round.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

/// Longer than this for a file of a few kilobytes is a hang.
const LONGEST: Duration = Duration::from_secs(20);

/// Numbers that ask for much, or for nothing that can be counted.
const ODD: [&str; 14] = [
    "0",
    "-1",
    "1",
    "255",
    "65536",
    "4294967295",
    "9223372036854775807",
    "-9223372036854775808",
    "1e308",
    "-1e308",
    "1e999",
    "1e-320",
    "NaN",
    "2000000000",
];

/// xorshift64*: the same numbers on every machine.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed | 1)
    }

    /// A number below `n` (0 for 0).
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let v = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16;
        (v as usize).checked_rem(n).unwrap_or(0)
    }

    /// A piece of `len` bytes, most often a short one.
    fn piece(&mut self, len: usize) -> std::ops::Range<usize> {
        let from = self.below(len);
        let longest = [4, 40, len][self.below(3)];
        from..(from + 1 + self.below(longest)).min(len)
    }
}

/// One change to `file`.
fn hurt(file: &mut Vec<u8>, dice: &mut Dice) {
    if file.is_empty() {
        return;
    }
    let len = file.len();
    match dice.below(9) {
        0 => {
            let at = dice.below(len);
            file[at] ^= 1 << dice.below(8);
        }
        1 => {
            let at = dice.below(len);
            file[at] = [0, 0xff, 0x7f, 0x80][dice.below(4)];
        }
        2 => drop(file.drain(dice.piece(len))),
        3 => {
            let again = file[dice.piece(len)].to_vec();
            let at = dice.below(len);
            file.splice(at..at, again);
        }
        4 => file.truncate(dice.below(len)),
        5 => {
            // One sign many times: brackets, quotes, commas.
            let at = dice.below(len);
            let many = 1 + dice.below(5000);
            file.splice(
                at..at,
                std::iter::repeat_n(file[at], many).collect::<Vec<_>>(),
            );
        }
        6 => {
            let (a, b) = (dice.below(len), dice.below(len));
            file.swap(a, b);
        }
        // A number for another; twice as often, files are made of them.
        _ => {
            let from = dice.below(len);
            let digit = |b: &u8| b.is_ascii_digit();
            let Some(at) = file[from..].iter().position(digit).map(|k| from + k) else {
                return;
            };
            let part = |b: &u8| b.is_ascii_digit() || b".+-eE".contains(b);
            let start = file[..at]
                .iter()
                .rposition(|b| !part(b))
                .map_or(0, |k| k + 1);
            let end = file[at..]
                .iter()
                .position(|b| !part(b))
                .map_or(len, |k| at + k);
            let new = match dice.below(3) {
                0 => dice.below(200).to_string(),
                _ => ODD[dice.below(ODD.len())].to_owned(),
            };
            file.splice(start..end, new.into_bytes());
        }
    }
}

/// Reads `rounds` damaged states of the file `name` with `read`. Panics with
/// the rounds in which it panicked or took too long.
pub fn read_damaged(name: &str, file: &[u8], rounds: u64, mut read: impl FnMut(&[u8])) {
    let mut faults = Vec::new();
    // The rounds one is in: an abort leaves the last on the screen.
    let begin = Instant::now();
    for round in 0..rounds {
        let mut dice = Dice::new((round + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut bad = file.to_vec();
        for _ in 0..=dice.below(4) {
            hurt(&mut bad, &mut dice);
        }
        if round % 1000 == 0 {
            eprintln!("{name}: round {round} after {:?}", begin.elapsed());
        }
        let started = Instant::now();
        let done = catch_unwind(AssertUnwindSafe(|| read(&bad)));
        let took = started.elapsed();
        if done.is_err() || took > LONGEST {
            let what = if done.is_err() { "a panic" } else { "too long" };
            faults.push(format!(
                "round {round}: {what}, {took:?}, {} bytes",
                bad.len()
            ));
        }
    }
    assert!(faults.is_empty(), "{name}:\n{}", faults.join("\n"));
}

/// How many rounds a run does: `DAMAGED_ROUNDS`, else `usual`.
pub fn rounds(usual: u64) -> u64 {
    let asked = std::env::var("DAMAGED_ROUNDS").ok();
    asked.and_then(|n| n.parse().ok()).unwrap_or(usual)
}
