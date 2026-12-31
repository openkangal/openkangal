// SPDX-License-Identifier: AGPL-3.0-or-later
//! Replay of a journal in the workspace (docs/design/journal.md): in a
//! product, what one step changed is in the view before the next one picks
//! in it, as between the events of a user.

use super::{DocumentId, Workspace};
use crate::journal::{Journal, JournalError, Settings, Step};
use crate::journal_trust::{is_closed, Whose};
use crate::outlets::Outlets;
use crate::session_journal::ReplayResult;

impl Workspace {
    /// `Session::run_macro` on the active document; a product's view
    /// follows every step.
    pub fn run_macro(&mut self, text: &str) -> Result<ReplayResult, JournalError> {
        self.run_journal(text, Whose::Own)
    }

    pub(crate) fn run_journal(
        &mut self,
        text: &str,
        whose: Whose,
    ) -> Result<ReplayResult, JournalError> {
        // Steps of others do not fill the dialog the user has open.
        let open = self.holder().active_id();
        if whose == Whose::Others && open.is_some_and(is_closed) {
            self.holder_mut().cancel();
        }
        if !self.holder().is_product() {
            return self.holder_mut().run_journal(text, whose);
        }
        let journal = Journal::parse(text).inspect_err(|e| {
            let message = e.text(self.holder().lang);
            self.holder_mut().set_status_message(message, false);
        })?;
        let total = journal.steps.len();
        let mut result = ReplayResult {
            total,
            done: 0,
            failure: None,
            exports: 0,
        };
        let grouped = self.holder().in_group();
        let waiting = self.take_outlets();
        // One by one, the steps would each give the settings back.
        let mut own = self.holder_mut().borrow_settings(&journal);
        for (i, step) in journal.steps.into_iter().enumerate() {
            if let Step::Settings { settings } = &step {
                settings.lend(self.holder_mut());
                own.1 = Settings::of(self.holder());
                result.done = i + 1;
                continue;
            }
            let steps = vec![step];
            let one = Journal { start: None, steps };
            let one = self.holder_mut().replay_of(&one, whose);
            self.sync_products();
            result.exports += one.exports + reached_out(self.take_outlets());
            if let Some(mut failure) = one.failure {
                failure.step = i + 1;
                result.failure = Some(failure);
                break;
            }
            result.done = i + 1;
        }
        self.holder_mut().give_settings_back(own);
        self.give_outlets_back(waiting);
        if !grouped {
            self.holder_mut().group_end();
        }
        let text = result.text(self.holder().lang);
        let ok = result.failure.is_none();
        self.holder_mut().set_status_message(text, ok);
        Ok(result)
    }

    /// Empties the outlets of every document: a step in a product reaches
    /// others too.
    fn take_outlets(&mut self) -> Vec<(DocumentId, Outlets)> {
        let docs = self.docs.iter_mut();
        docs.map(|d| (d.id, Outlets::take(&mut d.session.cx)))
            .collect()
    }

    fn give_outlets_back(&mut self, waiting: Vec<(DocumentId, Outlets)>) {
        for (id, outlets) in waiting {
            if let Some(d) = self.docs.iter_mut().find(|d| d.id == id) {
                outlets.give_back(&mut d.session.cx);
            }
        }
    }

    fn run_user_text(&mut self, id: &str, text: &str) -> bool {
        let journal = crate::format::without_bom(text)
            .trim_start()
            .starts_with('{');
        let hooks = crate::registry::registry().macros().filter(|_| !journal);
        let Some(hooks) = hooks else {
            return self.run_macro(text).is_ok_and(|r| r.is_ok());
        };
        let interface = &self.holder().interface;
        let name = interface.macro_of(id).map(|m| m.name.clone());
        let done = (hooks.run)(self, &name.unwrap_or_default(), text);
        done.unwrap_or_else(|| {
            // It asks for values: the front end shows the questions.
            let command = crate::workbench::command_info(id).map(|c| c.id);
            self.holder_mut().interface.macro_call = command;
            true
        })
    }

    /// Carries out one step of a macro or a plugin on the active document, as
    /// [`Self::run_journal_of_others`] does; the error says why it was
    /// refused. Settings stay as the step
    /// sets them: whoever takes the steps one by one gives them back.
    pub fn step(&mut self, step: &Step) -> Result<(), String> {
        if let Step::Settings { settings } = step {
            settings.lend(self.holder_mut());
            return Ok(());
        }
        let steps = vec![step.clone()];
        let waiting = self.take_outlets();
        let one = Journal { start: None, steps };
        let done = self.holder_mut().replay_of(&one, Whose::Others);
        if self.holder().is_product() {
            self.sync_products();
            self.take_outlets();
        }
        self.give_outlets_back(waiting);
        match done.failure {
            Some(f) => Err(f.reason),
            None => Ok(()),
        }
    }

    /// Runs macro slot `id` of the user, whose steps are `text`
    /// (docs/design/interface-customize.md, "Macros").
    pub(crate) fn run_user_macro(&mut self, id: &str, text: &str) -> bool {
        self.holder_mut().interface.macro_runs = true;
        let done = self.run_user_text(id, text);
        let interface = &mut self.holder_mut().interface;
        interface.macro_runs = false;
        interface.note_used(id);
        done
    }
}

/// How many of `outlets` had something about files in them.
fn reached_out(outlets: Vec<(DocumentId, Outlets)>) -> usize {
    outlets.iter().filter(|(_, o)| o.reached_out()).count()
}
