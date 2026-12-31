// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who reads the numbers written now: the person, or a program.
//!
//! Decision: a program always gets a point and is understood as writing one,
//! whatever sign the person chose for the window. An agent, a script or a
//! table made of its answers then works the same on every computer, and
//! `1,5` cannot be taken for two numbers. It is noted here, at the one place
//! where a sign is written, and not at each answer: an answer added later has
//! the point without anybody thinking of it.
//!
//! It is noted for the thread, as the session does its work on one at a time.

use std::cell::Cell;

thread_local! {
    static PROGRAM: Cell<bool> = const { Cell::new(false) };
}

/// Until it is dropped a program reads; then who read before.
#[must_use]
pub struct Reading(bool);

impl Drop for Reading {
    fn drop(&mut self) {
        PROGRAM.set(self.0);
    }
}

/// A program reads and writes numbers from now on.
pub fn program_reads() -> Reading {
    Reading(PROGRAM.replace(true))
}

/// Is it a program that reads now?
pub fn is_program() -> bool {
    PROGRAM.get()
}

#[cfg(test)]
mod tests {
    use super::super::{NumberFormat, Quantity};
    use super::*;

    #[test]
    fn a_program_gets_a_point_and_then_the_person_the_comma_again() {
        let mut f = NumberFormat::default();
        f.style.comma = true;
        let texts = || {
            [
                f.text(Quantity::Length, 1.5),
                f.list(Quantity::Length, &[1.5, 2.0]),
                f.style.said("a load of 1.5 kN").into_owned(),
                f.style.plain_number("1,234").into_owned(),
            ]
        };
        let person = ["1,5 mm", "1,5; 2", "a load of 1,5 kN", "1.234"];
        assert_eq!(texts(), person);
        {
            let _outer = program_reads();
            {
                let _inner = program_reads();
            }
            assert!(is_program());
            let program = ["1.5 mm", "1.5, 2", "a load of 1.5 kN", "1234"];
            assert_eq!(texts(), program);
        }
        assert_eq!(texts(), person);
    }
}
