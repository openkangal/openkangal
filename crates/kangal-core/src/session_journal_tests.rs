// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bound of the journal (docs/design/journal.md, "Limits").

use super::*;

/// A session whose journal has `n` steps, none of them saved.
fn with_steps(n: usize) -> Session {
    let s = Session::new();
    write(&s.journal.0).journal.steps = vec![Step::ClickEmpty; n];
    s
}

#[test]
fn a_long_journal_starts_again_at_a_save_and_never_before() {
    let mut s = with_steps(KEPT + 1);
    assert_eq!(s.journal().steps.len(), KEPT + 1);
    s.journal_rebase();
    let steps = s.journal().steps;
    assert_eq!(steps.len(), 1);
    assert!(matches!(&steps[0], Step::Note { text } if text.contains("not kept")));
    assert_eq!(s.recovery_step_count(), 0);

    let mut short = with_steps(KEPT);
    short.journal_rebase();
    assert_eq!(short.journal().steps.len(), KEPT);
}
