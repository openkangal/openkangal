// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Options: one window with the user's global preferences and the
//! defaults of new sessions (docs/design/options.md). Its rows are the
//! settings the modules declared (`kangal_core::options::row`): this command
//! knows none of them. It edits a draft; OK hands it to `Cx::options` (the
//! session applies it and the front end stores it), Cancel drops it.
//! Settings of a tool stay in the tool's own window or palette.

use crate::command::{
    Command, Cx, DialogPages, Field, FieldValue, FileRequest, Flow, Request, RowNote,
};
use crate::i18n::Lang;
use crate::options::{table, Options, Page, Row, RowKind, RowValue};
use std::sync::OnceLock;

const SEARCH: &str = "o_search";
const PAGE: &str = "o_page";
const ADVANCED: &str = "o_advanced";
/// The text a settings file is handed over with (`Session::set_field_text`).
const FILE: &str = "o_settings_file";

/// The pages that have rows, in order, with what the list of pages shows.
struct Pages {
    pages: Vec<&'static Page>,
    names: &'static [&'static str],
    sections: Vec<&'static str>,
}

fn pages() -> &'static Pages {
    static PAGES: OnceLock<Pages> = OnceLock::new();
    PAGES.get_or_init(|| {
        let mut pages: Vec<&'static Page> = table::all().iter().map(|r| r.page).collect();
        pages.dedup();
        let names: Vec<&'static str> = pages.iter().map(|p| p.key).collect();
        Pages {
            names: Box::leak(names.into_boxed_slice()),
            sections: pages.iter().map(|p| p.section).collect(),
            pages,
        }
    })
}

pub struct OptionsCommand {
    /// The command it was opened by.
    id: &'static str,
    draft: Options,
    /// The page shown, an index into [`pages`].
    page: usize,
    /// What is searched for; empty: the page is shown.
    search: String,
    /// The advanced rows are unfolded.
    advanced: bool,
    /// Rows given a value they do not take, with it: OK is refused.
    wrong: Vec<(&'static Row, FieldValue)>,
    lang: Lang,
}

impl OptionsCommand {
    pub fn new(cx: &Cx) -> Self {
        OptionsCommand {
            id: "options",
            draft: cx.options.clone(),
            page: 0,
            search: String::new(),
            advanced: false,
            wrong: Vec::new(),
            lang: cx.options.language,
        }
    }

    /// The window opened by the command `id` on the page `page`.
    pub fn at(id: &'static str, page: &'static Page, cx: &Cx) -> Self {
        let mut own = OptionsCommand::new(cx);
        own.id = id;
        let pages = &pages().pages;
        own.page = pages.iter().position(|p| *p == page).unwrap_or(0);
        own
    }

    fn page(&self) -> &'static Page {
        pages().pages[self.page.min(pages().pages.len() - 1)]
    }

    fn is_changed(&self, row: &Row) -> bool {
        self.draft.value(row) != self.draft.default_of(row)
    }

    /// The row as it stands in the draft.
    fn field_of(&self, row: &'static Row) -> Field {
        let wrong = self.wrong.iter().find(|(r, _)| r.key == row.key);
        let value = match wrong {
            Some((_, v)) => *v,
            None => row.field(&self.draft.value(row)),
        };
        Field {
            key: row.key,
            value,
        }
    }

    /// The rows shown now, each under its heading: those the search finds,
    /// else those of the page.
    fn shown(&self) -> Vec<(&'static str, &'static Row)> {
        let all = table::all();
        if !self.search.trim().is_empty() {
            return all
                .into_iter()
                .filter(|r| table::matches(r, &self.search, self.lang))
                .map(|r| (r.page.key, r))
                .collect();
        }
        let page = self.page();
        all.into_iter()
            .filter(|r| r.page.key == page.key && (r.shown)(&self.draft))
            .filter(|r| !r.advanced || self.advanced || self.is_changed(r))
            .map(|r| (r.group, r))
            .collect()
    }

    fn take(&mut self, row: &'static Row, value: FieldValue) {
        self.wrong.retain(|(r, _)| r.key != row.key);
        let taken = row
            .from_field(&value)
            .is_some_and(|v| self.draft.set(row, &v).is_ok());
        if !taken && !self.draft.is_locked(row) && !row.is_closed() {
            self.wrong.push((row, value));
        }
    }

    fn reset(&mut self, which: impl Fn(&Row) -> bool) {
        self.wrong.retain(|(r, _)| !which(r));
        for row in table::all().into_iter().filter(|r| which(r)) {
            self.draft.reset_row(row);
        }
    }
}

fn button(key: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Button { enabled: true },
    }
}

impl Command for OptionsCommand {
    fn id(&self) -> &'static str {
        self.id
    }

    fn prompt(&self) -> &'static str {
        "prompt_options"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn pages(&self) -> Option<DialogPages> {
        Some(DialogPages {
            search: SEARCH,
            list: PAGE,
            sections: &pages().sections,
        })
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: SEARCH,
                value: FieldValue::Edit,
            },
            Field {
                key: PAGE,
                value: FieldValue::Choice {
                    options: pages().names,
                    selected: self.page,
                },
            },
        ];
        let mut head = "";
        let shown = self.shown();
        if shown.is_empty() {
            rows.push(Field {
                key: "o_found",
                value: FieldValue::Info("opt_found_none"),
            });
        }
        for (group, row) in shown {
            if group != head {
                head = group;
                rows.push(Field {
                    key: group,
                    value: FieldValue::Heading,
                });
            }
            rows.push(self.field_of(row));
        }
        if self.search.trim().is_empty() {
            let page = self.page().key;
            if table::all()
                .iter()
                .any(|r| r.page.key == page && r.advanced)
            {
                rows.push(Field {
                    key: ADVANCED,
                    value: FieldValue::Bool(self.advanced),
                });
            }
            rows.push(button("o_reset_page"));
        }
        rows.extend([button("o_reset"), button("o_export"), button("o_import")]);
        rows
    }

    /// Every setting, on the page shown or not.
    fn folded_field(&self, key: &str) -> Option<Field> {
        table::row(key).map(|r| self.field_of(r))
    }

    fn field_enabled(&self, key: &str) -> bool {
        table::row(key)
            .is_none_or(|r| !self.draft.is_locked(r) && !r.is_closed() && (r.shown)(&self.draft))
    }

    fn row_note(&self, key: &str) -> RowNote {
        table::row(key).map_or_else(RowNote::default, |r| RowNote {
            changed: self.is_changed(r),
            locked: self.draft.is_locked(r),
        })
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        table::row(key).map_or_else(String::new, |r| table::help_text(r, lang))
    }

    fn live_text(&self, key: &str) -> bool {
        key == SEARCH
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PAGE, FieldValue::Choice { selected, .. }) if selected < pages().pages.len() => {
                self.page = selected;
                self.search.clear();
            }
            (ADVANCED, FieldValue::Bool(on)) => self.advanced = on,
            _ => {
                if let Some(row) = table::row(key) {
                    self.take(row, value);
                }
            }
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        if key == SEARCH {
            return self.search.clone();
        }
        table::row(key).map_or_else(String::new, |r| self.draft.text(r))
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            SEARCH => self.search = text.to_owned(),
            FILE => {
                self.draft = self.draft.import(text).ok_or("err_opt_file")?;
                self.wrong.clear();
            }
            _ => {
                if let Some(row) = table::row(key).filter(|r| r.kind == RowKind::Text) {
                    let value = RowValue::Text(text.trim().to_owned());
                    self.draft.set(row, &value).map_err(|why| why.key())?;
                }
            }
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "o_reset" => {
                self.reset(|_| true);
                self.draft.reset();
            }
            "o_reset_page" => {
                let page = self.page().key;
                self.reset(|r| r.page.key == page);
            }
            "o_export" => {
                cx.file_request = Some(FileRequest::Export {
                    name: concat!(kangal_core::name::word!(), "-settings").into(),
                    extension: "json",
                    bytes: self.draft.export().into_bytes(),
                });
            }
            "o_import" => {
                cx.file_request = Some(FileRequest::Text {
                    field: FILE,
                    extensions: &["json"],
                })
            }
            // A row's own reset.
            _ => {
                if let Some(row) = table::row(key) {
                    self.reset(|r| r.key == row.key);
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some((row, _)) = self.wrong.first() {
            return Err(match row.stored {
                "grid_primary" => "err_grid",
                _ => crate::options::Refused::Value.key(),
            });
        }
        self.draft.enforce();
        cx.options = self.draft.clone();
        Ok(Flow::Finish)
    }
}
