// SPDX-License-Identifier: AGPL-3.0-or-later
//! External References (docs/design/in-context.md): what the part took from
//! other components of a product, how each copy stands to its source, and
//! whether it follows, keeps its place or forgets the source.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, RowSign, SelItem};
use crate::doc::{Document, FeatureId};
use crate::i18n::{tr, Lang};
use crate::in_context::{self, LinkState};

const LIST: &str = "f_links_list";
const WAY: &str = "f_links_way";
const ALL: &str = "f_links_all";
const WHY: &str = "f_links_why";
const STATE: &str = "f_links_state";

/// What becomes of a link, in the order of [`WAYS`].
const WAYS: &[&str] = &["links_follow", "links_keep", "links_cut"];
const KEEP: usize = 1;
const CUT: usize = 2;

struct Row {
    id: FeatureId,
    name: String,
    /// Index into [`WAYS`], as it was and as it will be.
    was: usize,
    way: usize,
    state: LinkState,
    taken: Option<String>,
    offer: Option<String>,
}

/// The dialog.
pub struct ExternalLinksCommand {
    rows: Vec<Row>,
    selected: Option<usize>,
    lang: Lang,
}

fn rows_of(doc: &Document) -> Vec<Row> {
    let row = |f: &crate::doc::Feature| {
        let link = in_context::link_of(&f.kind)?;
        let was = if link.frozen { KEEP } else { 0 };
        Some(Row {
            id: f.id,
            name: f.name.clone(),
            was,
            way: was,
            state: doc.link_state(f.id),
            taken: link.taken.clone(),
            offer: link.offer.as_ref().map(|o| o.name.clone()),
        })
    };
    doc.state.features.iter().filter_map(row).collect()
}

/// The words of a state, the worst last.
fn words(state: &LinkState) -> (usize, &'static str) {
    match state {
        LinkState::Current => (0, "links_current"),
        LinkState::Closed => (1, "links_closed"),
        LinkState::Newer => (2, "links_newer"),
        LinkState::Lost("err_ref_external_other_kind") => (3, "links_other_kind"),
        LinkState::Lost("err_ref_external_offer") => (3, "links_no_offer"),
        LinkState::Lost(_) => (3, "links_lost"),
        LinkState::Ring(_) => (4, "links_ring"),
    }
}

impl ExternalLinksCommand {
    pub fn new(cx: &Cx) -> Self {
        ExternalLinksCommand {
            rows: rows_of(&cx.doc),
            selected: None,
            lang: cx.options.language,
        }
    }

    fn show(&self, cx: &mut Cx) {
        let row = self.selected.and_then(|i| self.rows.get(i));
        cx.selection = row.map(|r| SelItem::Feature(r.id)).into_iter().collect();
    }

    fn line(&self, row: &Row) -> String {
        let word = |key| tr(self.lang, key);
        let mut out = format!("{}: {}", row.name, word(WAYS[row.way]));
        out.push_str(", ");
        out.push_str(word(words(&row.state).1));
        if let Some(day) = &row.taken {
            out.push_str(", ");
            out.push_str(&word("links_taken").replacen("{}", day, 1));
        }
        if let Some(name) = &row.offer {
            out.push_str(", ");
            out.push_str(&word("links_offer").replacen("{}", name, 1));
        }
        out
    }
}

impl Command for ExternalLinksCommand {
    fn id(&self) -> &'static str {
        "external_links"
    }

    fn prompt(&self) -> &'static str {
        "prompt_external_links"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        match self.rows.is_empty() {
            true => Err("err_links_none"),
            false => Ok(Flow::Continue),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        // The workspace looked again; what was chosen stays chosen.
        let old = std::mem::replace(&mut self.rows, rows_of(&cx.doc));
        let at = self.selected.and_then(|i| old.get(i)).map(|r| r.id);
        for row in &mut self.rows {
            if let Some(o) = old.iter().find(|o| o.id == row.id && o.was == row.was) {
                row.way = o.way;
            }
        }
        self.selected = self.rows.iter().position(|r| Some(r.id) == at);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut push = |key, value| out.push(Field { key, value });
        push(STATE, FieldValue::Text);
        let (rows, selected) = (self.rows.len(), self.selected);
        push(LIST, FieldValue::List { rows, selected });
        if let Some(row) = selected.and_then(|i| self.rows.get(i)) {
            let selected = row.way;
            push(
                WAY,
                FieldValue::Choice {
                    options: WAYS,
                    selected,
                },
            );
            push(ALL, FieldValue::Button { enabled: rows > 1 });
            if matches!(row.state, LinkState::Ring(_)) {
                push(WHY, FieldValue::Text);
            }
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let row = self.selected.and_then(|i| self.rows.get(i));
        match key {
            WHY => match row.map(|r| &r.state) {
                Some(LinkState::Ring(way)) => way.clone(),
                _ => String::new(),
            },
            STATE => {
                // One sentence: the worst there is, and how many are so.
                let worst = self.rows.iter().map(|r| words(&r.state)).max();
                let Some(worst) = worst else {
                    return String::new();
                };
                let alike = self.rows.iter().filter(|r| words(&r.state) == worst);
                tr(lang, "links_worst")
                    .replacen("{}", &alike.count().to_string(), 1)
                    .replacen("{}", &self.rows.len().to_string(), 1)
                    .replacen("{}", tr(lang, worst.1), 1)
            }
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LIST => (self.rows.iter())
                .map(|r| ListRow::plain(self.line(r)))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        let row = self.rows.get(row).filter(|_| key == LIST)?;
        match row.state {
            LinkState::Lost(_) | LinkState::Ring(_) => Some(RowSign::Bad),
            _ => (row.way != row.was).then_some(RowSign::Chosen),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == LIST {
            self.selected = row.filter(|r| *r < self.rows.len());
            self.show(cx);
        }
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        let FieldValue::Choice { selected, .. } = value else {
            return;
        };
        let row = self.selected.and_then(|i| self.rows.get_mut(i));
        if let Some(row) = row.filter(|_| key == WAY && selected < WAYS.len()) {
            row.way = selected;
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let way = self.selected.and_then(|i| self.rows.get(i)).map(|r| r.way);
        if let Some(way) = way.filter(|_| key == ALL) {
            self.rows.iter_mut().for_each(|r| r.way = way);
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let changed: Vec<&Row> = self.rows.iter().filter(|r| r.way != r.was).collect();
        if changed.is_empty() {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        for row in changed {
            if row.way == CUT {
                in_context::cut(&mut cx.doc, row.id);
                continue;
            }
            let kind = cx.doc.feature_mut(row.id).map(|f| &mut f.kind);
            if let Some(link) = kind.and_then(in_context::link_mut) {
                link.frozen = row.way == KEEP;
            }
            // Looked at again by the workspace.
            cx.doc.lost_links.retain(|l| l.0 != row.id);
        }
        Ok(Flow::Finish)
    }
}
