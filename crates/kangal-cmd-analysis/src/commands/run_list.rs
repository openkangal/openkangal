// SPDX-License-Identifier: AGPL-3.0-or-later
//! Run List (docs/design/run-list.md): the window of the computations that go
//! on beside the work. What it changes counts at once; closing it stops
//! nothing.

use crate::analysis::ItemId;
use crate::apart::{computers, put_into_list};
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, Flow, ListRow, Request, Sheet, SheetRow,
};
use crate::i18n::{tr, Lang};
use crate::options::computing::MEMORY;
use crate::runs::{Rules, Run, State, MOST_AT_ONCE};

const RUNS: &str = "f_run_list";
const ADD: &str = "f_run_list_add";
const UP: &str = "f_run_list_up";
const DOWN: &str = "f_run_list_down";
const HOLD: &str = "f_run_list_hold";
const LET_GO: &str = "f_run_list_let_go";
const STOP: &str = "f_run_list_stop";
const AGAIN: &str = "f_run_list_again";
const REMOVE: &str = "f_run_list_remove";
/// Where the chosen one is computed.
const ON: &str = "f_run_list_on";
const HELD: &str = "f_run_list_held";
const AT_ONCE: &str = "f_run_list_at_once";
const TOGETHER: &str = "f_run_list_memory";
const LONGEST: &str = "f_run_list_longest";
const FORGET: &str = "f_run_list_forget";
const GOES_ON: &str = "f_run_list_goes_on";
const CLOSES: &str = "f_run_list_closes";
/// GB that can be asked for.
const MOST_MEMORY: i64 = 1024;
/// Minutes: a week.
const MOST_MINUTES: i64 = 7 * 24 * 60;

/// What the window shows of the chosen run.
#[derive(Clone, Copy, PartialEq)]
struct Chosen {
    id: u64,
    is_open: bool,
    waits: bool,
    is_held: bool,
    /// Its place among the other computers; 0: this one.
    on: usize,
}

#[derive(Default)]
pub struct RunList {
    rows: Vec<SheetRow>,
    ids: Vec<u64>,
    chosen: Option<Chosen>,
    rules: Rules,
    held: bool,
    memory: usize,
    lang: Lang,
    /// Studies of this analysis that could be added.
    can_add: bool,
    /// It is known what earlier studies took.
    has_past: bool,
    /// The other computers that compute for us.
    computers: Vec<String>,
}

fn row(run: &Run, lang: Lang) -> SheetRow {
    let cells = [
        run.name.clone(),
        run.of.clone(),
        run.text(lang),
        run.time(lang),
    ];
    SheetRow::of(cells.into_iter().map(Cell::text).collect())
}

impl RunList {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.can_add = cx.doc.analysis().is_some_and(|a| !a.studies.is_empty());
        self.computers = computers::names();
        let list = cx.runs.list();
        self.rows = list.runs.iter().map(|r| row(r, self.lang)).collect();
        self.ids = list.runs.iter().map(|r| r.id).collect();
        let chosen = self.chosen.map(|c| c.id);
        let run = list.runs.iter().find(|r| Some(r.id) == chosen);
        self.chosen = run.map(|r| Chosen {
            id: r.id,
            is_open: r.state.is_open(),
            waits: r.state == State::Waiting,
            is_held: r.held,
            on: (r.on.as_ref())
                .and_then(|on| self.computers.iter().position(|c| c == on))
                .map_or(0, |i| i + 1),
        });
        self.rules = list.rules;
        self.held = list.held;
        self.has_past = !list.past.is_empty();
        let usual = cx.options.whole(&MEMORY).max(1) as usize;
        self.memory = list.rules.memory.unwrap_or(usual);
    }

    fn at(&self) -> Option<usize> {
        let id = self.chosen?.id;
        self.ids.iter().position(|i| *i == id)
    }
}

impl Command for RunList {
    fn id(&self) -> &'static str {
        "ana_run_list"
    }

    fn prompt(&self) -> &'static str {
        "prompt_run_list"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let button = |key, enabled| Field {
            key,
            value: FieldValue::Button { enabled },
        };
        let switch = |key, on| Field {
            key,
            value: FieldValue::Bool(on),
        };
        let whole = |key, value: usize, max| Field {
            key,
            value: FieldValue::Integer {
                value: value as i64,
                min: 1,
                max,
            },
        };
        let at = self.at();
        let is = |f: fn(&Chosen) -> bool| self.chosen.as_ref().is_some_and(f);
        let hold = match is(|c| c.is_held) {
            true => LET_GO,
            false => HOLD,
        };
        let mut out = vec![
            Field {
                key: RUNS,
                value: FieldValue::Table {
                    rows: self.rows.len(),
                    selected: at,
                },
            },
            button(ADD, self.can_add),
            button(UP, at.is_some_and(|i| i > 0)),
            button(DOWN, at.is_some_and(|i| i + 1 < self.ids.len())),
            button(hold, is(|c| c.waits)),
            button(STOP, is(|c| c.is_open)),
            button(AGAIN, is(|c| !c.is_open)),
            button(REMOVE, at.is_some()),
            switch(HELD, self.held),
            whole(AT_ONCE, self.rules.at_once, MOST_AT_ONCE as i64),
            whole(TOGETHER, self.memory, MOST_MEMORY),
            Field {
                key: LONGEST,
                value: FieldValue::Integer {
                    value: self.rules.longest.unwrap_or(0) as i64,
                    min: 0,
                    max: MOST_MINUTES,
                },
            },
            switch(GOES_ON, self.rules.goes_on),
            switch(CLOSES, self.rules.closes),
            button(FORGET, self.has_past),
        ];
        if let Some(chosen) = self.chosen.filter(|_| !self.computers.is_empty()) {
            let on = Field {
                key: ON,
                value: FieldValue::List {
                    rows: self.computers.len() + 1,
                    selected: Some(chosen.on),
                },
            };
            let after = out.iter().position(|f| f.key == HELD);
            out.insert(after.unwrap_or(out.len()), on);
        }
        out
    }

    fn sheet(&self, _key: &str) -> Sheet {
        let columns = ["run_study", "run_document", "run_state", "run_time"];
        Sheet {
            columns: columns.map(|c| tr(self.lang, c).to_owned()).to_vec(),
            rows: self.rows.clone(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != ON {
            return Vec::new();
        }
        let here = ListRow::plain(tr(self.lang, "run_this_computer"));
        let there = self.computers.iter().map(ListRow::plain);
        std::iter::once(here).chain(there).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == ON {
            let on = row.and_then(|i| i.checked_sub(1));
            let on = on.and_then(|i| self.computers.get(i).cloned());
            if let Some(at) = self.at() {
                cx.runs.list().send_to(at, on);
            }
            return self.read(cx);
        }
        if key != RUNS {
            return;
        }
        let id = row.and_then(|i| self.ids.get(i));
        self.chosen = id.map(|id| Chosen {
            id: *id,
            is_open: false,
            waits: false,
            is_held: false,
            on: 0,
        });
        self.read(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        {
            let mut list = cx.runs.list();
            let count = |v: i64, most: i64| v.clamp(1, most) as usize;
            match (key, value) {
                (HELD, FieldValue::Bool(on)) => list.held = on,
                (GOES_ON, FieldValue::Bool(on)) => list.rules.goes_on = on,
                (CLOSES, FieldValue::Bool(on)) => list.rules.closes = on,
                (AT_ONCE, FieldValue::Integer { value, .. }) => {
                    list.rules.at_once = count(value, MOST_AT_ONCE as i64);
                }
                (TOGETHER, FieldValue::Integer { value, .. }) => {
                    list.rules.memory = Some(count(value, MOST_MEMORY));
                }
                (LONGEST, FieldValue::Integer { value, .. }) => {
                    let longest = value.clamp(0, MOST_MINUTES) as usize;
                    list.rules.longest = (longest > 0).then_some(longest);
                }
                _ => {}
            }
        }
        self.read(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == FORGET {
            cx.runs.list().past.wipe();
        } else if key == ADD {
            let a = cx.doc.analysis().ok_or("err_ana_only")?;
            let all: Vec<ItemId> = a.studies.iter().map(|s| s.id).collect();
            if put_into_list(cx, &all) == 0 {
                return Err("err_run_list_none");
            }
        } else if let Some(at) = self.at() {
            let mut list = cx.runs.list();
            match key {
                UP | DOWN => {
                    list.shift(at, key == UP);
                }
                HOLD | LET_GO => list.runs[at].held = key == HOLD,
                STOP => list.stop(at),
                AGAIN => list.again(at),
                REMOVE => list.remove(at),
                _ => {}
            }
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }
}
