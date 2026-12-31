// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every text key a described kind of study names is a text, every command
//! of it has an icon (docs/patterns/study-kinds.md; it takes the texts).

use crate::analysis::{StudyForm, Takes, COURSES, STUDIES};
use crate::registry::registry;
use std::collections::BTreeSet;

/// All text keys `form` names.
fn keys_of(form: &'static StudyForm) -> Vec<&'static str> {
    let kind = &form.kind;
    let mut keys = vec![kind.command, kind.prompt, kind.question, kind.solution];
    keys.extend(form.list.as_ref().map(|l| l.key));
    let of_list = form.list.iter().flat_map(|l| l.settings);
    let of_loads = form.loads.iter().flat_map(|l| l.settings);
    for s in form.settings.iter().chain(of_list).chain(of_loads) {
        keys.push(s.key);
        match s.takes {
            Takes::Choice { keys: own, .. } => keys.extend(own),
            Takes::Table { x, y } => keys.extend([x, y]),
            _ => {}
        }
    }
    keys.extend(form.loads.iter().flat_map(|l| [l.command, l.no_study]));
    keys.extend(kind.needs_load.map(|n| n.1));
    keys.extend(kind.gives.numbers.iter().map(|g| g.name));
    keys.extend(form.fields.iter().map(|f| f.name));
    for t in form.tables {
        keys.push(t.name);
        keys.extend(t.columns.iter().map(|c| c.0));
    }
    keys.extend(form.charts.iter().flat_map(|c| [c.name, c.x.0, c.y.0]));
    keys.extend(kind.feeds.iter().flat_map(|f| [f.name, f.row]));
    keys.extend(kind.feeds.iter().filter_map(|f| f.needed));
    keys
}

#[test]
fn everything_a_study_form_names_has_its_words_and_icons() {
    let known = registry();
    let mut missing = BTreeSet::new();
    let mut look = |of: &str, key: &str| {
        if known.text(key).is_none() {
            missing.insert(format!("{of}: no text {key}"));
        }
    };
    for form in STUDIES {
        keys_of(form).into_iter().for_each(|key| look(form.id, key));
    }
    for c in COURSES {
        let keys = [c.key, c.chart, c.axes[0], c.axes[1]];
        keys.into_iter().for_each(|key| look(c.setting, key));
    }
    for form in STUDIES {
        let loads = form.loads.iter().map(|l| l.command);
        for id in std::iter::once(form.kind.command).chain(loads) {
            if !known.icons().iter().any(|i| i.0 == id) {
                missing.insert(format!("{}: no icon {id}", form.id));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
