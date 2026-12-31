// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the rows of a product to the lines drawn
//! (docs/design/product-tree.md section 2). Works on blocks: a row with the
//! rows below it.

use super::find::{find, Found};
use super::keys::{self, Kind};
use super::{Branch, Inside, Line, Look, What};
use crate::i18n::{tr, Lang};
use crate::workspace::assembly::{ProductRow, RowKind};
use std::ops::Range;

/// A list of constraints longer than this starts closed.
const LONG_LIST: usize = 24;

/// What the lines depend on besides the rows.
pub struct Ask<'a> {
    pub look: Look,
    pub lang: Lang,
    /// Is this key among the branches remembered (`keys`)?
    pub remembered: &'a dyn Fn(u64) -> bool,
    pub chosen: &'a dyn Fn(&ProductRow) -> bool,
    /// What is typed in the filter.
    pub typed: &'a str,
}

/// The lines to draw.
pub fn arrange(rows: &[ProductRow], ask: &Ask) -> Vec<Line> {
    lines(rows, ask, false)
}

/// Every branch there is with its depth, those in closed ones too.
pub fn branches(rows: &[ProductRow], ask: &Ask) -> Vec<(usize, Branch)> {
    let all = lines(rows, ask, true);
    let branch = |l: Line| Some((l.depth, l.branch?));
    all.into_iter().filter_map(branch).collect()
}

fn lines(rows: &[ProductRow], ask: &Ask, all_open: bool) -> Vec<Line> {
    let found = if ask.typed.trim().is_empty() {
        Found::default()
    } else {
        let texts: Vec<_> = rows.iter().map(|r| (r.depth, searched(r))).collect();
        find(texts.iter().map(|(d, t)| (*d, t.as_deref())), ask.typed)
    };
    let kept = (0..rows.len()).filter(|&i| found.shows(i)).collect();
    let mut a = Arranger {
        rows,
        ask,
        all_open,
        found,
        kept,
        out: Vec::new(),
    };
    let whole = a.blocks(0..a.kept.len());
    a.run(&whole, 0);
    a.out
}

/// What the filter reads of a row; not the features of the parts, which are
/// the same in every instance.
fn searched(row: &ProductRow) -> Option<String> {
    if matches!(row.kind, RowKind::Feature { .. }) {
        return None;
    }
    let short = row.names.as_ref().and_then(|n| n.short.as_deref());
    Some(match short {
        Some(short) => format!("{} {short}", row.text),
        None => row.text.clone(),
    })
}

fn is_instance(row: &ProductRow) -> bool {
    row.names.is_some()
}

fn is_standard(row: &ProductRow) -> bool {
    row.names.as_ref().is_some_and(|n| n.standard)
}

/// Instances of one document; of one part number where it was not found.
fn same_part(a: &ProductRow, b: &ProductRow) -> bool {
    let own = matches!(a.kind, RowKind::Component);
    match (&a.names, &b.names) {
        (Some(x), Some(y)) if !own && a.kind == b.kind => {
            a.document == b.document && x.part_number == y.part_number && x.note == y.note
        }
        _ => false,
    }
}

/// A row and the rows below it, as places in `Arranger::kept`.
type Block = Range<usize>;

struct Arranger<'a> {
    rows: &'a [ProductRow],
    ask: &'a Ask<'a>,
    all_open: bool,
    found: Found,
    kept: Vec<usize>,
    out: Vec<Line>,
}

impl<'a> Arranger<'a> {
    fn row(&self, at: usize) -> &'a ProductRow {
        &self.rows[self.kept[at]]
    }

    fn head(&self, block: &Block) -> &'a ProductRow {
        self.row(block.start)
    }

    fn blocks(&self, range: Range<usize>) -> Vec<Block> {
        let mut out = Vec::new();
        let mut at = range.start;
        while at < range.end {
            let depth = self.row(at).depth;
            let below = (at + 1..range.end).take_while(|&i| self.row(i).depth > depth);
            let end = at + 1 + below.count();
            out.push(at..end);
            at = end;
        }
        out
    }

    fn branch(&self, key: u64, starts_open: bool) -> Branch {
        let remembered = self.ask.remembered;
        let open = if remembered(key) {
            true
        } else if remembered(keys::closed(key)) {
            false
        } else {
            starts_open
        };
        Branch {
            key,
            open: open || self.all_open,
            starts_open,
        }
    }

    /// The rows below the row `of`: the standard parts in a group of their
    /// own, the constraints and mechanisms after them.
    fn below(&mut self, of: &ProductRow, blocks: Vec<Block>, shift: usize) {
        let standard = |b: &&Block| is_standard(self.head(b));
        let count = blocks.iter().filter(standard).count();
        let others = blocks.iter().any(|b| {
            let row = self.head(b);
            is_instance(row) && !is_standard(row)
        });
        let enough = self.ask.look.group_from.is_some_and(|n| count >= n);
        // What is searched for is shown, not the group it is in.
        if !enough || !others || self.found.filters() {
            return self.run(&blocks, shift);
        }
        let (standard, rest): (Vec<_>, Vec<_>) =
            blocks.into_iter().partition(|b| is_standard(self.head(b)));
        let after = rest.iter().rposition(|b| is_instance(self.head(b)));
        let (instances, last) = rest.split_at(after.map_or(0, |i| i + 1));
        self.run(instances, shift);
        self.standard(of, standard, shift);
        self.run(last, shift);
    }

    fn run(&mut self, blocks: &[Block], shift: usize) {
        let mut at = 0;
        while at < blocks.len() {
            let first = self.head(&blocks[at]);
            let alike = blocks[at + 1..]
                .iter()
                .take_while(|b| same_part(first, self.head(b)));
            let n = 1 + alike.count();
            let run = &blocks[at..at + n];
            if self.ask.look.fold_from.is_some_and(|from| n >= from.max(2)) {
                self.fold(run, shift);
            } else {
                run.iter().for_each(|b| self.block(b, shift));
            }
            at += n;
        }
    }

    fn standard(&mut self, of: &ProductRow, mut blocks: Vec<Block>, shift: usize) {
        // Equal ones beside each other, in the order they come first.
        let mut kinds: Vec<&ProductRow> = Vec::new();
        let mut kind_of = Vec::with_capacity(blocks.len());
        for b in &blocks {
            let row = self.head(b);
            let known = kinds.iter().position(|k| same_part(k, row));
            kind_of.push(known.unwrap_or_else(|| {
                kinds.push(row);
                kinds.len() - 1
            }));
        }
        let mut order: Vec<usize> = (0..blocks.len()).collect();
        order.sort_by_key(|&i| kind_of[i]);
        blocks = order.into_iter().map(|i| blocks[i].clone()).collect();

        let holder = keys::of_row(of).unwrap_or(0);
        let branch = self.branch(keys::made(Kind::Standard, &[holder]), false);
        let name = tr(self.ask.lang, "tree_standard_parts");
        let text = format!("{name} ({})", blocks.len());
        self.many(What::Standard, text, branch, &blocks, shift);
        if branch.open {
            self.run(&blocks, shift + 1);
        }
    }

    fn fold(&mut self, blocks: &[Block], shift: usize) {
        let first = self.head(&blocks[0]);
        let part = first.names.as_ref().map_or("", |n| n.part());
        let key = keys::made(Kind::Fold, &keys::place(first));
        let text = format!("{} x {part}", blocks.len());
        let branch = self.branch(key, false);
        self.many(What::Fold, text, branch, blocks, shift);
        if branch.open {
            blocks.iter().for_each(|b| self.block(b, shift + 1));
        }
    }

    /// The line of several components, and below a closed one those that
    /// are selected or being edited.
    fn many(&mut self, what: What, text: String, branch: Branch, blocks: &[Block], shift: usize) {
        let inside = self.inside(blocks.iter().map(|b| b.start));
        self.out.push(Line {
            depth: self.head(&blocks[0]).depth + shift,
            what,
            text,
            branch: Some(branch),
            rows: blocks.iter().map(|b| self.kept[b.start]).collect(),
            inside,
            found: blocks.iter().any(|b| self.found.has(self.kept[b.start])),
        });
        if branch.open {
            return;
        }
        let some = inside.chosen < blocks.len();
        for b in blocks {
            let row = self.head(b);
            if row.active || (some && self.is_chosen(row)) {
                self.block(b, shift + 1);
            }
        }
    }

    fn block(&mut self, block: &Block, shift: usize) {
        let (at, below) = (block.start, block.start + 1..block.end);
        let row = self.row(at);
        let many = below.len();
        let list = matches!(row.kind, RowKind::Constraints);
        let mut inside = Inside::default();
        if list {
            inside = self.inside(below.clone());
            let fine = inside.failed + inside.waiting == 0;
            if !self.ask.look.constraints && fine && !self.found.filters() {
                return;
            }
        }
        let starts_open = match row.kind {
            RowKind::Constraints => many <= LONG_LIST,
            RowKind::Kinematic { .. } => true,
            _ => false,
        };
        let key = keys::of_row(row).filter(|_| many > 0);
        let mut branch = key.map(|key| self.branch(key, starts_open));
        if let Some(b) = branch.as_mut() {
            b.open |= self.found.opens(self.kept[at]);
        }
        let open = branch.is_none_or(|b| b.open);
        if open {
            inside = Inside::default();
        } else if !list {
            // The features of a part have no faults here.
            inside = self.inside(below.clone());
        }
        let text = match &row.names {
            Some(names) => names.shown(self.ask.look.names),
            None if list && !open => format!("{} ({many})", row.text),
            None => row.text.clone(),
        };
        self.out.push(Line {
            depth: row.depth + shift,
            what: What::Row(self.kept[at]),
            text,
            branch,
            rows: Vec::new(),
            inside,
            found: self.found.has(self.kept[at]),
        });
        if open {
            let blocks = self.blocks(below);
            self.below(row, blocks, shift);
        } else {
            self.peek(below, row.depth + 1 + shift);
        }
    }

    /// Below a closed branch: what is selected in it.
    fn peek(&mut self, below: Range<usize>, depth: usize) {
        for at in below {
            let row = self.row(at);
            if (row.active || self.is_chosen(row)) && !matches!(row.kind, RowKind::Feature { .. }) {
                let alone = Line {
                    depth,
                    what: What::Row(self.kept[at]),
                    text: match &row.names {
                        Some(names) => names.shown(self.ask.look.names),
                        None => row.text.clone(),
                    },
                    branch: None,
                    rows: Vec::new(),
                    inside: Inside::default(),
                    found: false,
                };
                self.out.push(alone);
            }
        }
    }

    /// Selected by itself: the rows inside a part or a sub-product are
    /// selected with it.
    fn is_chosen(&self, row: &ProductRow) -> bool {
        row.path.is_empty()
            && !matches!(row.kind, RowKind::Feature { .. })
            && (self.ask.chosen)(row)
    }

    fn inside(&self, places: impl Iterator<Item = usize>) -> Inside {
        let mut out = Inside::default();
        for at in places {
            let row = self.row(at);
            if matches!(row.kind, RowKind::Feature { .. }) {
                continue;
            }
            let state = match row.kind {
                RowKind::Constraint { state, .. } => state,
                _ => "",
            };
            out.hidden += usize::from(row.hidden);
            out.failed += usize::from(row.problem.is_some());
            out.waiting += usize::from(state == "not_satisfied");
            out.fixed += usize::from(row.fixed);
            out.active |= row.active;
            out.chosen += usize::from(self.is_chosen(row));
        }
        out
    }
}
