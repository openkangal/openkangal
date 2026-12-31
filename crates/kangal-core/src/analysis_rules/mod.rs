// SPDX-License-Identifier: AGPL-3.0-or-later
//! Face groups that find their members by a rule
//! (docs/design/analysis-bodies.md, "Groups"): what a rule finds in the
//! parts as they are now, and what that changes in the groups of an analysis.
//! Nothing changes by itself: a group keeps its faces until the new ones are
//! taken.

mod host;
mod near;

use crate::analysis::{Analysis, FaceGroup, FillRule, ItemId, Study, Support};
use crate::analysis_bodies::{face_of_source, is_structure};
use crate::analysis_fill::fill;
use crate::analysis_source::Source;
use crate::i18n::Lang;
pub use host::entity_of;
use host::Host;
use kangal_model::analysis::selection::{find, EntityKind, Rule};

/// What a rule finds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// By body, then by face.
    pub faces: Vec<Support>,
    /// Round faces only a part of which looks the way asked for: they are not
    /// taken.
    pub partly: usize,
}

/// The faces `rule` finds; why it cannot be asked, in words.
pub fn ask(a: &Analysis, source: &Source, lang: Lang, rule: &Rule) -> Result<Found, String> {
    let host = Host::new(a, source, lang);
    let found = find(rule, EntityKind::Face, &host).map_err(|e| e.to_string())?;
    Ok(Found {
        faces: host.supports(&found),
        partly: host.partly(),
    })
}

/// The faces `group` takes besides the picked ones, as the parts are now:
/// those of its rule without the ones taken out.
pub fn members(
    a: &Analysis,
    source: &Source,
    lang: Lang,
    group: &FaceGroup,
) -> Result<Found, String> {
    let mut out = match (group.rule, &group.asks) {
        (FillRule::Asked, Some(rule)) => ask(a, source, lang, rule)?,
        (FillRule::Asked, None) => Found::default(),
        (rule, _) => Found {
            faces: fill(source, lang, &group.picked, rule),
            partly: 0,
        },
    };
    let out_of_it = |s: &Support| {
        group
            .picked
            .iter()
            .chain(&group.dropped)
            .any(|o| o.is_same(s))
    };
    out.faces.retain(|s| !out_of_it(s));
    Ok(out)
}

/// A group whose rule finds other faces now than it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub group: ItemId,
    /// The faces the rule finds; why it cannot be asked any more.
    pub now: Result<Vec<Support>, String>,
    pub new: Vec<Support>,
    pub gone: usize,
}

impl Change {
    /// Can the new faces be taken? A group that would be empty keeps its old
    /// ones: a load on nothing would be no load.
    pub fn can_be_taken(&self, a: &Analysis) -> bool {
        let picked = a.group(self.group).is_some_and(|g| !g.picked.is_empty());
        self.now.as_ref().is_ok_and(|now| picked || !now.is_empty())
    }
}

/// The groups of `a` whose rules find something else now.
pub fn changes(a: &Analysis, source: &Source) -> Vec<Change> {
    if a.groups.iter().all(|g| g.rule == FillRule::Picked) || source.shapes.is_empty() {
        return Vec::new();
    }
    let joined = a.connections.iter();
    let joined: Vec<_> = joined.map(|c| (&c.first, &c.second, &c.line)).collect();
    let asked = serde_json::to_string(&(&a.groups, &a.bodies, &a.materials, joined));
    let asked = asked.unwrap_or_default();
    let mut kept = source
        .group_changes
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some((of, known)) = kept.as_ref() {
        if *of == asked {
            return known.clone();
        }
    }
    let found: Vec<Change> = a
        .groups
        .iter()
        .filter_map(|g| change(a, source, g))
        .collect();
    *kept = Some((asked, found.clone()));
    found
}

fn change(a: &Analysis, source: &Source, group: &FaceGroup) -> Option<Change> {
    if group.rule == FillRule::Picked {
        return None;
    }
    let place = |s: &Support| face_of_source(source, s).map(|(solid, face)| (solid.feature, face));
    let was: Vec<_> = group.found.iter().map(place).collect();
    let gone = |now: &[Support]| {
        let now: Vec<_> = now.iter().map(place).collect();
        let lost = |w: &&Option<_>| w.is_none() || !now.contains(w);
        was.iter().filter(lost).count()
    };
    let out = match members(a, source, Lang::En, group) {
        Ok(found) => {
            let is_new = |s: &&Support| !was.contains(&place(s));
            Change {
                group: group.id,
                new: found.faces.iter().filter(is_new).cloned().collect(),
                gone: gone(&found.faces),
                now: Ok(found.faces),
            }
        }
        Err(why) => Change {
            group: group.id,
            new: Vec::new(),
            gone: 0,
            now: Err(why),
        },
    };
    (out.now.is_err() || !out.new.is_empty() || out.gone > 0).then_some(out)
}

/// `a` with the faces its groups find now, those `which` says; `None`: that
/// changes nothing.
pub fn taken(
    a: &Analysis,
    source: &Source,
    which: impl Fn(&FaceGroup) -> bool,
) -> Option<Analysis> {
    let mut next = a.clone();
    let mut any = false;
    for change in changes(a, source) {
        let own = next.groups.iter_mut().find(|g| g.id == change.group);
        let Some(own) = own.filter(|g| which(g) && change.can_be_taken(a)) else {
            continue;
        };
        if let Ok(now) = change.now {
            own.found = now;
            any = true;
        }
    }
    any.then_some(next)
}

/// The same for the groups that take what they find by themselves.
pub fn taken_by_themselves(a: &Analysis, source: &Source) -> Option<Analysis> {
    taken(a, source, |g| g.by_itself)
}

/// The groups `study` stands on: of its items, its mesh and its connections.
pub fn groups_of(a: &Analysis, study: &Study) -> Vec<ItemId> {
    let sizes = a.mesh_of(study).local_sizes.iter();
    let sizes = sizes.flat_map(|i| i.groups.iter().copied());
    let own = study.supported().flat_map(|i| i.groups.iter().copied());
    let mut out: Vec<ItemId> = sizes.chain(own).collect();
    if is_structure(a) {
        for c in a.connections.iter().filter(|c| c.on) {
            out.extend(c.first.groups.iter().chain(&c.second.groups));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
