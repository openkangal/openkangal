// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the user has put the document in order: selection sets, groups of the
//! tree and saved searches (docs/design/selection.md). They are stored with the
//! document and undone like any change, but change no geometry: nothing is
//! rebuilt for them. An id a set or a group names that the document no longer
//! has is left out wherever they are read.

use crate::command::SelItem;
use crate::doc::{Document, FeatureId};
use crate::naming::SubName;
use crate::template::{Origin, Template};
use serde::{Deserialize, Serialize};

/// One object of a selection set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetItem {
    /// The feature, or the one the face, edge or vertex belongs to.
    pub feature: FeatureId,
    /// The face, edge or vertex by its topological name; absent for the
    /// whole feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<SubName>,
}

impl SetItem {
    /// What a set can keep of a selected object: features, faces, edges and
    /// vertices (not the elements of an open sketch).
    pub fn of(item: &SelItem) -> Option<SetItem> {
        match item {
            SelItem::Feature(f) => Some(SetItem {
                feature: *f,
                sub: None,
            }),
            SelItem::Sub { feature, name } => Some(SetItem {
                feature: *feature,
                sub: Some(name.clone()),
            }),
            _ => None,
        }
    }

    pub fn item(&self) -> SelItem {
        match &self.sub {
            Some(name) => SelItem::Sub {
                feature: self.feature,
                name: name.clone(),
            },
            None => SelItem::Feature(self.feature),
        }
    }
}

/// A named selection kept with the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SelectionSet {
    /// Unique in the document (matched without regard to case).
    pub name: String,
    pub items: Vec<SetItem>,
}

/// Features shown as one row of the tree. A feature is in one group at most.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// Unique among the document's groups, never used again.
    pub id: u32,
    pub name: String,
    pub members: Vec<FeatureId>,
    /// One row in the tree, its features shown on asking only: a block with
    /// the values of its template (docs/design/feature-templates.md).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The places a template was inserted at, when one made the group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origins: Vec<Origin>,
}

/// A search kept by name: its condition as text (`selecting::query`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSearch {
    pub name: String,
    pub text: String,
}

/// The sets, groups and searches of a document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Organisation {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<SelectionSet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// The id the last group made got.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub last_group: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub searches: Vec<SavedSearch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<Template>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Two names that differ in case only are the same name.
fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// `base.N` with the first N none of `taken` has.
fn free_name<'a>(base: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    (1..)
        .map(|n| format!("{base}.{n}"))
        .find(|name| !taken.clone().any(|t| same(t, name)))
        .unwrap_or_default()
}

impl Organisation {
    pub fn is_empty(&self) -> bool {
        *self == Organisation::default()
    }

    pub fn set(&self, name: &str) -> Option<&SelectionSet> {
        self.sets.iter().find(|s| same(&s.name, name))
    }

    pub fn search(&self, name: &str) -> Option<&SavedSearch> {
        self.searches.iter().find(|s| same(&s.name, name))
    }

    pub fn template(&self, name: &str) -> Option<&Template> {
        self.templates.iter().find(|t| same(&t.name, name))
    }

    pub fn next_template_name(&self) -> String {
        free_name("Template", self.templates.iter().map(|t| t.name.as_str()))
    }

    /// Writes `template` (a new one, or over the one of its name).
    pub fn put_template(&mut self, template: Template) {
        match self
            .templates
            .iter_mut()
            .find(|t| same(&t.name, &template.name))
        {
            Some(old) => *old = template,
            None => self.templates.push(template),
        }
    }

    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// The group `feature` is in.
    pub fn group_of(&self, feature: FeatureId) -> Option<&Group> {
        self.groups.iter().find(|g| g.members.contains(&feature))
    }

    /// The name a new set, group or search is offered.
    pub fn next_set_name(&self) -> String {
        free_name("Selection Set", self.sets.iter().map(|s| s.name.as_str()))
    }

    pub fn next_group_name(&self) -> String {
        free_name("Group", self.groups.iter().map(|g| g.name.as_str()))
    }

    pub fn next_search_name(&self) -> String {
        free_name("Search", self.searches.iter().map(|s| s.name.as_str()))
    }

    /// Writes set `name` (a new one, or over the one of that name).
    pub fn put_set(&mut self, name: &str, items: Vec<SetItem>) {
        let mut kept: Vec<SetItem> = Vec::new();
        for item in items {
            if !kept.contains(&item) {
                kept.push(item);
            }
        }
        match self.sets.iter_mut().find(|s| same(&s.name, name)) {
            Some(set) => set.items = kept,
            None => self.sets.push(SelectionSet {
                name: name.trim().to_owned(),
                items: kept,
            }),
        }
    }

    pub fn put_search(&mut self, name: &str, text: &str) {
        match self.searches.iter_mut().find(|s| same(&s.name, name)) {
            Some(s) => s.text = text.to_owned(),
            None => self.searches.push(SavedSearch {
                name: name.trim().to_owned(),
                text: text.to_owned(),
            }),
        }
    }

    /// Makes a group of `members`, which leave the groups they were in; a
    /// group left empty goes.
    pub fn add_group(&mut self, name: &str, members: Vec<FeatureId>) -> u32 {
        self.leave(&members);
        self.last_group += 1;
        self.groups.push(Group {
            id: self.last_group,
            name: name.trim().to_owned(),
            members,
            closed: false,
            origins: Vec::new(),
        });
        self.last_group
    }

    /// Writes what the template of group `id` was and where it went.
    pub fn set_origins(&mut self, id: u32, origins: Vec<Origin>) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == id) {
            group.origins = origins;
        }
    }

    /// A newer template was taken over at place `at` of group `id`: what it
    /// is now, with `members` in the group.
    pub fn renew_origin(&mut self, id: u32, at: usize, origin: Origin, members: &[FeatureId]) {
        let Some(group) = self.groups.iter_mut().find(|g| g.id == id) else {
            return;
        };
        for member in members {
            if !group.members.contains(member) {
                group.members.push(*member);
            }
        }
        if let Some(kept) = group.origins.get_mut(at) {
            *kept = origin;
        }
    }

    /// Closes group `id` to a block, or opens it.
    pub fn close_group(&mut self, id: u32, closed: bool) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == id) {
            group.closed = closed;
        }
    }

    /// Writes the name and members of group `id`.
    pub fn change_group(&mut self, id: u32, name: &str, members: Vec<FeatureId>) {
        let others: Vec<u32> = self
            .groups
            .iter()
            .map(|g| g.id)
            .filter(|&g| g != id)
            .collect();
        for g in &mut self.groups {
            if others.contains(&g.id) {
                g.members.retain(|m| !members.contains(m));
            }
        }
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
            g.name = name.trim().to_owned();
            g.members = members;
        }
        self.groups.retain(|g| !g.members.is_empty());
    }

    /// Takes `features` out of their groups.
    pub fn leave(&mut self, features: &[FeatureId]) {
        for g in &mut self.groups {
            g.members.retain(|m| !features.contains(m));
        }
        self.groups.retain(|g| !g.members.is_empty());
    }

    /// Feature `id` is deleted: it leaves the groups, sets and templates. A set
    /// stays, empty if need be: the user named it.
    pub fn forget_feature(&mut self, id: FeatureId) {
        self.leave(&[id]);
        for set in &mut self.sets {
            set.items.retain(|i| i.feature != id);
        }
        for template in &mut self.templates {
            template.features.retain(|&f| f != id);
        }
        self.templates.retain(|t| !t.features.is_empty());
    }
}

/// The bit that marks a tree row as a group's: the rest is its id. Feature
/// ids stay far below it.
const GROUP_BIT: u64 = 1 << 57;

/// The tree row of group `id`.
pub fn group_row(id: u32) -> FeatureId {
    FeatureId(GROUP_BIT | u64::from(id))
}

/// The group a tree row stands for.
pub fn group_of_row(row: FeatureId) -> Option<u32> {
    (row.0 & GROUP_BIT != 0)
        .then(|| u32::try_from(row.0 & !GROUP_BIT).ok())
        .flatten()
}

type Row = (FeatureId, usize);

impl Document {
    /// The rows of [`Document::tree`] with the groups: a group stands where
    /// its first member is, its members (with what is below them) one level
    /// below it.
    pub fn tree_with_groups(&self) -> Vec<Row> {
        let rows = self.tree();
        if self.state.organisation.groups.is_empty() {
            return rows;
        }
        let mut out = Vec::with_capacity(rows.len() + 4);
        self.place_rows(&rows, false, 0, &mut out);
        out
    }

    /// Writes the sibling `rows` (each with its rows below it), `shift`
    /// levels deeper; `grouped`: they are members of a body or set, where
    /// groups show.
    fn place_rows(&self, rows: &[Row], grouped: bool, shift: usize, out: &mut Vec<Row>) {
        let mut blocks: Vec<&[Row]> = Vec::new();
        let mut at = 0;
        while at < rows.len() {
            let depth = rows[at].1;
            let end = rows[at + 1..]
                .iter()
                .position(|r| r.1 <= depth)
                .map_or(rows.len(), |n| at + 1 + n);
            blocks.push(&rows[at..end]);
            at = end;
        }
        let group = |block: &[Row]| {
            grouped
                .then(|| self.state.organisation.group_of(block[0].0))
                .flatten()
                .map(|g| g.id)
        };
        let place = |block: &[Row], shift: usize, out: &mut Vec<Row>| {
            let (id, depth) = block[0];
            out.push((id, depth + shift));
            self.place_rows(&block[1..], self.is_container(id), shift, out);
        };
        let mut done: Vec<u32> = Vec::new();
        for block in &blocks {
            let Some(g) = group(block) else {
                place(block, shift, out);
                continue;
            };
            if done.contains(&g) {
                continue;
            }
            done.push(g);
            out.push((group_row(g), block[0].1 + shift));
            // A closed block is one row.
            if self.state.organisation.group(g).is_some_and(|g| g.closed) {
                continue;
            }
            for member in blocks.iter().filter(|b| group(b) == Some(g)) {
                place(member, shift + 1, out);
            }
        }
    }

    /// `features` without the sketches another of the body took as its
    /// profile: those show below that feature, not as rows of their own.
    pub fn groupable(&self, features: &[FeatureId]) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = Vec::new();
        for &f in features {
            let taken = self
                .users_of(f)
                .into_iter()
                .any(|u| self.feature(u).and_then(|u| u.kind.profile_sketch()) == Some(f));
            if !taken && !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }

    /// The members of group `id` the document has, in tree order.
    pub fn group_members(&self, id: u32) -> Vec<FeatureId> {
        let Some(group) = self.state.organisation.group(id) else {
            return Vec::new();
        };
        self.state
            .features
            .iter()
            .map(|f| f.id)
            .filter(|f| group.members.contains(f))
            .collect()
    }

    /// Whether `features` can be one group, or the i18n key of why not: all
    /// of one body or set, none of them a body, set or origin plane.
    pub fn can_group(&self, features: &[FeatureId]) -> Result<(), &'static str> {
        if features.is_empty() {
            return Err("err_group_empty");
        }
        let place = |f: FeatureId| {
            (self.feature(f).is_some() && !self.is_container(f))
                .then(|| self.container_of(f))
                .flatten()
        };
        let Some(first) = place(features[0]) else {
            return Err("err_group_kind");
        };
        for &f in features {
            match place(f) {
                None => return Err("err_group_kind"),
                Some(c) if c != first => return Err("err_group_places"),
                Some(_) => {}
            }
        }
        Ok(())
    }
}
