// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Results for a value of one's own (docs/design/
//! looking-inside.md): the formula, what its scale is called, its unit, and
//! what is wrong with it.

use super::picture_rows::first_shown;
use super::Results;
use crate::analysis::{Picture, Shown, Shows};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::picture::{own_fault, own_names, values_of};

const ON: &str = "f_ana_own";
const TEXT: &str = "f_ana_own_text";
const NAME: &str = "f_ana_own_name";
const UNIT: &str = "f_ana_own_unit";
const SAID: &str = "f_ana_own_said";
const NAMES: &str = "f_ana_own_names";
/// The longest name and unit a file keeps.
const SHORT: usize = 200;

/// What is told of the formula; worked out when the picture is drawn.
#[derive(Clone, Debug, Default)]
pub(super) struct Told {
    /// Why there is no picture, or how many places are left out.
    said: String,
    /// What a formula may read.
    names: String,
}

impl Results {
    pub(super) fn own_rows(&self, out: &mut Vec<Field>) {
        let on = self.picture.shown == Shown::Own;
        let mut push = |key, value| out.push(Field { key, value });
        push(ON, FieldValue::Bool(on));
        if !on {
            return;
        }
        push(TEXT, FieldValue::Edit);
        push(UNIT, FieldValue::Edit);
        push(NAME, FieldValue::Edit);
        if !self.own.said.is_empty() {
            push(SAID, FieldValue::Text);
        }
        push(NAMES, FieldValue::Text);
    }

    pub(super) fn own_text(&self, key: &str, _: Lang) -> Option<String> {
        let own = self.picture.own.as_ref();
        let typed = |of: fn(&crate::analysis::OwnValue) -> &String| own.map(of).cloned();
        Some(match key {
            TEXT => typed(|o| &o.text).unwrap_or_default(),
            NAME => typed(|o| &o.name).unwrap_or_default(),
            UNIT => typed(|o| &o.unit).unwrap_or_default(),
            SAID => self.own.said.clone(),
            NAMES => self.own.names.clone(),
            _ => return None,
        })
    }

    /// What is to be told of the formula with the picture as it is.
    pub(super) fn tell_own(&self) -> Told {
        let seen = self.still.as_ref().or(self.solved.as_ref());
        let step = seen.and_then(|s| Some((s, s.fields.steps.get(self.picture.step)?)));
        let Some((solved, step)) = step.filter(|_| self.picture.shown == Shown::Own) else {
            return Told::default();
        };
        let formula = self.picture.own.clone().unwrap_or_default();
        let said = match own_fault(solved, step, &formula) {
            Some(fault) => fault.text(self.lang),
            // In the room of a flow the nodes have none anyway.
            None if step.room.is_some() => String::new(),
            None => {
                let all = values_of(solved, &self.picture).map_or_else(Vec::new, |v| v.on_nodes);
                match all.iter().filter(|v| !v.is_finite()).count() {
                    0 => String::new(),
                    n => tr(self.lang, "ana_own_without")
                        .replacen("{}", &n.to_string(), 1)
                        .replacen("{}", &all.len().to_string(), 1),
                }
            }
        };
        Told {
            said,
            names: own_names(solved, step),
        }
    }
}

/// The value of one's own is asked for, or no longer. False when `key` is not
/// that row.
pub(super) fn set(picture: &mut Picture, key: &str, value: FieldValue, shows: Shows) -> bool {
    let (ON, FieldValue::Bool(on)) = (key, value) else {
        return false;
    };
    if on != (picture.shown == Shown::Own) {
        picture.shown = if on { Shown::Own } else { first_shown(shows) };
        if on {
            picture.own.get_or_insert_default();
        }
        // Another value has another range and other limits.
        forget(picture);
    }
    true
}

fn forget(picture: &mut Picture) {
    picture.colours.range = None;
    picture.beyond = None;
}

/// `text` was typed into row `key`. False when it is none of these.
pub(super) fn set_text(picture: &mut Picture, key: &str, text: &str) -> Result<bool, &'static str> {
    let most = match key {
        TEXT => crate::params::expr::MAX_LENGTH,
        NAME | UNIT => SHORT,
        _ => return Ok(false),
    };
    let text = text.trim();
    if text.chars().count() > most {
        return Err("err_ana_own_long");
    }
    let own = picture.own.get_or_insert_default();
    match key {
        TEXT => text.clone_into(&mut own.text),
        NAME => text.clone_into(&mut own.name),
        _ => text.clone_into(&mut own.unit),
    }
    if key != NAME {
        forget(picture);
    }
    Ok(true)
}
