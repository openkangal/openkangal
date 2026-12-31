// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other Computers (docs/design/other-computers.md): the window in which a
//! person makes computers friends and lets this one compute for others. What
//! it does counts at once. Only the person at the window may do it: an agent,
//! a macro or a plugin can look, no more.

use crate::acting;
use crate::apart::computers::{self as own, Offer};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use kangal_remote::{Friend, Pairing, Step};

const FRIENDS: &str = "f_computers";
const FORGET: &str = "f_computers_forget";
const ADDRESS: &str = "f_computers_address";
const CODE: &str = "f_computers_code";
const BEFRIEND: &str = "f_computers_befriend";
/// How far making friends is, and the way to stop it.
const WAITS: &str = "f_computers_waits_for";
const LEAVE: &str = "f_computers_leave";
const NAME: &str = "f_computers_name";
const PORT: &str = "f_computers_port";
const AT_ONCE: &str = "f_computers_at_once";
const THREADS: &str = "f_computers_threads";
const MEMORY: &str = "f_computers_memory";
const HOURS: &str = "f_computers_hours";
const OPEN: &str = "f_computers_open";
const CLOSE: &str = "f_computers_close";
const SHOW: &str = "f_computers_show_code";
const SHOWN: &str = "f_computers_shown";
const WORK: &str = "f_computers_work";
const END: &str = "f_computers_end";
const SAID: &str = "f_computers_said";
/// What can be asked for.
const MOST_AT_ONCE: i64 = 16;
const MOST_THREADS: i64 = 256;
const MOST_MEMORY: i64 = 1024;
const MOST_HOURS: i64 = 24 * 30;
const ONLY_A_PERSON: &str = "err_computers_person";

#[derive(Default)]
pub struct Computers {
    chosen: Option<usize>,
    address: String,
    code: String,
    /// What the last button came to.
    said: String,
    /// Friends are being made, beside the window. Closing it ends that.
    pairing: Option<Pairing>,
    lang: Lang,
}

fn may() -> Result<(), &'static str> {
    match acting::is_other() {
        true => Err(ONLY_A_PERSON),
        false => Ok(()),
    }
}

fn row(f: &Friend, lang: Lang) -> String {
    let mut all = vec![f.name.clone()];
    if let Some(address) = &f.address {
        let does = tr(lang, "computers_computes");
        all.push(does.replacen("{}", address, 1));
    }
    if f.may_send {
        all.push(tr(lang, "computers_sends").into());
    }
    if f.is_other_kind() {
        all.push(tr(lang, "computers_other_kind").into());
    }
    all.join(", ")
}

impl Computers {
    fn says(&mut self, done: Result<String, String>) {
        self.said = done.unwrap_or_else(|why| why);
    }

    /// Takes what came of making friends, once it is over.
    fn hears(&mut self) {
        let Some(outcome) = self.pairing.as_ref().and_then(Pairing::take) else {
            return;
        };
        self.pairing = None;
        if outcome.is_ok() {
            self.code.clear();
        }
        let made = tr(self.lang, "computers_made");
        let said = outcome.map(|name| made.replacen("{}", &name, 1));
        self.says(said.map_err(|e| e.to_string()));
    }

    fn text_of(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }
}

impl Command for Computers {
    fn id(&self) -> &'static str {
        "ana_computers"
    }

    fn prompt(&self) -> &'static str {
        "prompt_computers"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.lang = cx.options.language;
        match own::is_there() {
            true => Ok(Flow::Continue),
            false => Err("err_computers_none"),
        }
    }

    fn fields(&self) -> Vec<Field> {
        let of = |key, value| Field { key, value };
        let button = |key, enabled| of(key, FieldValue::Button { enabled });
        let whole = |key, value: usize, min, max| {
            of(
                key,
                FieldValue::Integer {
                    value: value as i64,
                    min,
                    max,
                },
            )
        };
        let friends = own::friends().len();
        let Some(offer) = own::offer() else {
            return Vec::new();
        };
        let work = own::hosting(|h| h.work().len());
        let is_open = work.is_some();
        let selected = self.chosen.filter(|i| *i < friends);
        let mut out = vec![
            of("f_computers_for_you", FieldValue::Heading),
            of(
                FRIENDS,
                FieldValue::List {
                    rows: friends,
                    selected,
                },
            ),
            button(FORGET, selected.is_some()),
            of(ADDRESS, FieldValue::Edit),
            of(CODE, FieldValue::Edit),
            button(
                BEFRIEND,
                self.pairing.is_none()
                    && !self.address.trim().is_empty()
                    && !self.code.trim().is_empty(),
            ),
            of("f_computers_for_others", FieldValue::Heading),
            of(NAME, FieldValue::Edit),
            whole(PORT, usize::from(offer.port), 1024, i64::from(u16::MAX)),
            whole(AT_ONCE, offer.limits.at_once, 1, MOST_AT_ONCE),
            whole(THREADS, offer.limits.threads, 0, MOST_THREADS),
            whole(MEMORY, offer.limits.memory, 1, MOST_MEMORY),
            whole(HOURS, offer.limits.hours, 1, MOST_HOURS),
            button(if is_open { CLOSE } else { OPEN }, true),
        ];
        if self.pairing.is_some() {
            let after = out.iter().position(|f| f.key == BEFRIEND);
            let at = after.map_or(out.len(), |i| i + 1);
            out.insert(at, of(WAITS, FieldValue::Text));
            out.insert(at + 1, button(LEAVE, true));
        }
        if is_open {
            out.push(button(SHOW, true));
        }
        if own::code().is_some() {
            out.push(of(SHOWN, FieldValue::Text));
        }
        if let Some(rows) = work.filter(|n| *n > 0) {
            out.push(of(
                WORK,
                FieldValue::List {
                    rows,
                    selected: None,
                },
            ));
            out.push(button(END, true));
        }
        if !self.said.is_empty() {
            out.push(of(SAID, FieldValue::Text));
        }
        out
    }

    /// What others were told stays while they may come, and what was asked
    /// for while its answer is waited for.
    fn field_enabled(&self, key: &str) -> bool {
        if [ADDRESS, CODE].contains(&key) {
            return self.pairing.is_none();
        }
        let of_offer = [NAME, PORT, AT_ONCE, THREADS, MEMORY, HOURS].contains(&key);
        !of_offer || own::hosting(|_| ()).is_none()
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            FRIENDS => {
                let all = own::friends();
                all.iter()
                    .map(|f| ListRow::plain(row(f, self.lang)))
                    .collect()
            }
            WORK => {
                let all = own::hosting(|h| h.work()).unwrap_or_default();
                all.into_iter()
                    .map(|(of, name, runs, is_over)| {
                        let state = match (runs, is_over) {
                            (true, _) => "computers_runs",
                            (_, true) => "computers_is_over",
                            _ => "computers_waits",
                        };
                        ListRow::plain(format!("{of}: {name}, {}", tr(self.lang, state)))
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            ADDRESS => self.address.clone(),
            CODE => self.code.clone(),
            NAME => own::offer().map_or_else(String::new, |o| o.name),
            // The secret of a person, as a password on the screen: an agent
            // that looks at the window does not get it.
            SHOWN if acting::is_other() => tr(lang, "computers_code_hidden").into(),
            SHOWN => own::code().map_or_else(String::new, |c| {
                let text = tr(lang, "computers_code_shown");
                text.replacen("{}", &c.code.text(), 1)
                    .replacen("{}", &c.minutes().to_string(), 1)
            }),
            WAITS => match self.pairing.as_ref().and_then(Pairing::step) {
                Some(Step::Finds) => {
                    tr(lang, "computers_finds").replacen("{}", self.address.trim(), 1)
                }
                Some(Step::Greets) => tr(lang, "computers_greets").into(),
                Some(Step::Says) => tr(lang, "computers_says").into(),
                None => String::new(),
            },
            SAID => self.said.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            ADDRESS => self.address = text.trim().to_owned(),
            CODE => self.code = text.trim().to_owned(),
            NAME => {
                may()?;
                let name: String = text.trim().chars().take(60).collect();
                if name.is_empty() {
                    return Err("err_computers_name");
                }
                own::change_offer(|o| o.name = name);
            }
            _ => {}
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let count = |v: i64, min: i64, most: i64| v.clamp(min, most) as usize;
        let change = |f: &dyn Fn(&mut Offer)| {
            if may().is_ok() {
                own::change_offer(|o| f(o));
            }
        };
        match (key, value) {
            (PORT, FieldValue::Integer { value, .. }) => {
                change(&|o| o.port = count(value, 1024, i64::from(u16::MAX)) as u16);
            }
            (AT_ONCE, FieldValue::Integer { value, .. }) => {
                change(&|o| o.limits.at_once = count(value, 1, MOST_AT_ONCE));
            }
            (THREADS, FieldValue::Integer { value, .. }) => {
                change(&|o| o.limits.threads = count(value, 0, MOST_THREADS));
            }
            (MEMORY, FieldValue::Integer { value, .. }) => {
                change(&|o| o.limits.memory = count(value, 1, MOST_MEMORY));
            }
            (HOURS, FieldValue::Integer { value, .. }) => {
                change(&|o| o.limits.hours = count(value, 1, MOST_HOURS));
            }
            _ => {}
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == FRIENDS {
            self.chosen = row;
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        may()?;
        let said = match key {
            FORGET => {
                let name = self
                    .chosen
                    .take()
                    .and_then(|i| own::friends().get(i).cloned());
                match name {
                    Some(f) => own::forget(&f.name)
                        .map(|()| tr(self.lang, "computers_forgotten").replacen("{}", &f.name, 1)),
                    None => return Ok(Flow::Continue),
                }
            }
            BEFRIEND if self.pairing.is_some() => return Ok(Flow::Continue),
            BEFRIEND => own::befriend(&self.address, &self.code).map(|begun| {
                self.pairing = Some(begun);
                String::new()
            }),
            LEAVE => {
                // It may have come to an end just now.
                self.hears();
                match self.pairing.take() {
                    Some(_) => Ok(self.text_of("computers_left")),
                    None => return Ok(Flow::Continue),
                }
            }
            OPEN => own::open().map(|()| self.text_of("computers_opened")),
            CLOSE => {
                own::close();
                Ok(self.text_of("computers_closed"))
            }
            SHOW => own::show_code().map(|()| String::new()),
            END => {
                own::hosting(|h| h.end_all());
                Ok(String::new())
            }
            _ => return Ok(Flow::Continue),
        };
        self.says(said);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, _cx: &mut Cx) {
        self.hears();
    }

    /// While friends are being made the window looks again and again how far
    /// that is.
    fn play(&self, _seconds: f64) -> Option<(&'static str, FieldValue)> {
        self.pairing.as_ref().map(|_| (WAITS, FieldValue::Text))
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }
}
