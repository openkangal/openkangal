// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whose steps a replay carries out, and what it refuses of them
//! (docs/design/journal.md, "What a replay does not reach"): somebody else's
//! are held to the commands open to macros, a person's own are not, and for a
//! file that holds more than that the person is asked whose it is.

use crate::i18n::{tr, Lang};
use crate::journal::{Journal, JournalError, Step};
use crate::session::{Answer, Session};
use crate::session_journal::{closed_to_journals, runs_in_macro, ReplayResult};
use crate::workbench::command_info;
use crate::workspace::{changed_file, same_document, Workspace};

/// Whose steps are replayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whose {
    /// The user's own, of a moment ago: work that is recovered.
    Recovered,
    /// The user's own, repeated: all that a recording holds.
    Own,
    /// Those of a file, an agent, a macro or a plugin, which others may have
    /// written.
    Others,
}

/// The pending question of [`Session::confirm`]: whose is this journal?
pub(crate) const QUESTION: &str = "journal_run";

impl Whose {
    /// What of `step` is refused: the key of the reason and the command or
    /// step it is about.
    fn refuses(self, step: &Step) -> Option<(&'static str, &str)> {
        let closed = |id: &str| match self {
            Whose::Recovered => false,
            Whose::Own => closed_to_journals(id),
            Whose::Others => !runs_in_macro(id),
        };
        match step {
            Step::Run { command, .. } | Step::SwitchMode { command } => {
                closed(command).then_some(("journal_why_closed", command))
            }
            Step::KeepMacro { name, .. } if self == Whose::Others => {
                Some(("journal_why_keeps_macro", name))
            }
            _ => None,
        }
    }
}

/// Is the running command `id` closed to others? One that is not in the list
/// of commands is a dialog of an open one.
pub(crate) fn is_closed(id: &str) -> bool {
    command_info(id).is_some() && !runs_in_macro(id)
}

/// A journal that waits for the answer to whose it is.
pub(crate) struct Waiting {
    text: String,
    /// What it holds that is closed to others, in words.
    holds: String,
}

/// So many of them are named in the question.
const NAMED: usize = 5;

/// What only its own author may repeat of `journal`, in words; empty:
/// nothing.
fn only_for_its_author(journal: &Journal, lang: Lang) -> String {
    let mut names: Vec<&str> = Vec::new();
    for step in &journal.steps {
        let refused = Whose::Others.refuses(step);
        let Some((_, what)) = refused.filter(|_| Whose::Own.refuses(step).is_none()) else {
            continue;
        };
        let name = match step {
            Step::KeepMacro { .. } => tr(lang, "journal_keeps_macro"),
            _ => tr(lang, what),
        };
        if names.len() < NAMED && !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}

impl Session {
    /// Err: why a step of `whose` is not carried out.
    pub(crate) fn may_replay(&self, step: &Step, whose: Whose) -> Result<(), String> {
        match whose.refuses(step) {
            Some((key, what)) => Err(tr(self.lang, key).replace("{}", what)),
            None => Ok(()),
        }
    }

    /// After a step of others: a double click, a mode or a command that
    /// starts another one may have opened what is closed to them; `before` is
    /// what ran until then. The dialog of an object that is there may open.
    pub(crate) fn close_the_closed(
        &mut self,
        step: &Step,
        before: Option<&'static str>,
    ) -> Result<(), String> {
        let now = self.active_id().filter(|now| Some(*now) != before);
        match now.filter(|id| is_closed(id)) {
            Some(id) if !matches!(step, Step::Activate { .. }) => {
                self.cancel();
                Err(tr(self.lang, "journal_why_closed").replace("{}", id))
            }
            _ => Ok(()),
        }
    }

    /// The title and the text of the question that waits for an answer.
    pub fn question(&self) -> Option<(&'static str, String)> {
        let say = |key: &'static str| tr(self.lang, key);
        Some(match self.confirm? {
            QUESTION => {
                let holds = self.journal_waits.as_ref().map_or("", |w| w.holds.as_str());
                let text = say("journal_whose").replace("{}", holds);
                (say("journal_whose_title"), text)
            }
            changed_file::QUESTION | changed_file::OF_ANOTHER_VERSION => self.changed_question(),
            same_document::QUESTION => self.two_states_question(),
            // Close names the document it asks about.
            "close" => {
                let text = say("confirm_close").replace("{}", &self.cx.doc.state.name);
                (say("confirm_title"), text)
            }
            _ => (say("confirm_title"), say("confirm_discard").to_owned()),
        })
    }

    /// The answers the question takes, each with the text id of its button.
    pub fn answers(&self) -> &'static [(Answer, &'static str)] {
        match self.confirm {
            None => &[],
            Some(changed_file::QUESTION) => changed_file::ANSWERS,
            Some(changed_file::OF_ANOTHER_VERSION) => changed_file::ANSWERS_OF_ANOTHER_VERSION,
            Some(same_document::QUESTION) => same_document::ANSWERS,
            Some(_) => &[
                (Answer::Yes, "yes"),
                (Answer::No, "no"),
                (Answer::Cancel, "cancel"),
            ],
        }
    }

    /// Is the question one that only the person at the window can answer?
    pub fn asks_the_person(&self) -> bool {
        self.confirm == Some(QUESTION)
    }
}

impl Workspace {
    /// Replays the journal `text` of somebody else: a step that is closed to
    /// macros stops it.
    pub fn run_journal_of_others(&mut self, text: &str) -> Result<ReplayResult, JournalError> {
        self.run_journal(text, Whose::Others)
    }

    /// The user chose the journal `text` as a file. With nothing in it that
    /// is closed to others it runs at once; else the user is asked first
    /// whether it is their own.
    pub fn run_journal_file(&mut self, text: &str) {
        let journal = Journal::parse(text);
        let holds = journal.map_or(String::new(), |j| only_for_its_author(&j, self.lang));
        if holds.is_empty() {
            // How it went, an error too, is told in the status bar.
            let _ = self.run_journal_of_others(text);
            return;
        }
        self.confirm = Some(QUESTION);
        let text = text.to_owned();
        self.journal_waits = Some(Waiting { text, holds });
    }

    /// The answer to whose the journal is; false: another question waits.
    pub(crate) fn answer_whose(&mut self, answer: Answer) -> bool {
        if !self.asks_the_person() {
            return false;
        }
        self.confirm = None;
        let waiting = self.journal_waits.take();
        if let Some(own) = waiting.filter(|_| answer == Answer::Yes) {
            let _ = self.run_macro(&own.text);
        }
        true
    }
}
