// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who acts now: the person at the window, an agent through a tool, or the
//! script of a macro or a plugin (docs/design/mcp.md, "Security"). What only a
//! person may decide asks here, so that every way to it is closed at once: a
//! tool, a dialog, a file of settings, a journal.
//!
//! It is noted for the thread, as the session does its work on one at a time.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    /// `beside`: a person sits at the window the agent works in.
    Agent {
        beside: bool,
    },
    Script,
}

thread_local! {
    static WHO: Cell<Option<Who>> = const { Cell::new(None) };
}

/// Until it is dropped somebody else acts; then who acted before.
#[must_use]
pub struct Acting(Option<Who>);

impl Drop for Acting {
    fn drop(&mut self) {
        WHO.set(self.0);
    }
}

/// An agent acts from now on, `beside` a person at a window or alone.
pub fn agent(beside: bool) -> Acting {
    Acting(WHO.replace(Some(Who::Agent { beside })))
}

/// Steps act that somebody else may have written; those an agent runs are the
/// agent's.
pub fn script() -> Acting {
    let before = WHO.get();
    WHO.set(before.or(Some(Who::Script)));
    Acting(before)
}

/// Is it somebody else than the person?
pub fn is_other() -> bool {
    WHO.get().is_some()
}

/// Is it somebody else while a person sits at the window?
pub fn is_other_beside_person() -> bool {
    !matches!(WHO.get(), None | Some(Who::Agent { beside: false }))
}

/// Is it an agent in the window of a person?
pub fn is_agent_beside_person() -> bool {
    WHO.get() == Some(Who::Agent { beside: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_acted_before_acts_again() {
        assert!(!is_other() && !is_other_beside_person());
        {
            let _agent = agent(false);
            let _script = script();
            assert!(is_other() && !is_other_beside_person(), "nobody is there");
        }
        {
            let _agent = agent(true);
            {
                let _script = script();
                assert!(is_agent_beside_person(), "the agent runs it");
            }
            assert!(is_agent_beside_person());
        }
        {
            let _script = script();
            assert!(is_other_beside_person() && !is_agent_beside_person());
        }
        assert!(!is_other());
    }
}
