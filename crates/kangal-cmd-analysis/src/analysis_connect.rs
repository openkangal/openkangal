// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding the connections of an analysis (docs/design/analysis-bodies.md,
//! "Finding"): the solids of the listed bodies go to `kangal_connect`, what it
//! proposes is merged into the document. A connection of the same faces
//! keeps its id and what the user set; one nobody touched is brought up to
//! date. Here the faces change from numbers of a solid to persistent names
//! and back.

use crate::analysis::{
    Analysis, Behaviour, BodyPlace, BoltValues, Connection, FoundBolt, ItemId, Measured, Origin,
    Side, Start, Support,
};
use crate::analysis_bodies::{face_among, replaced_by_bolts, Taking};
use crate::analysis_source::Source;
use crate::forms::told_first::only_bonds;
use crate::i18n::Lang;
use crate::joined_before::{key, same, taken_over, Before, Key, Same};
use crate::progress;
use crate::standard_bolts;
use kangal_connect as connect;
use kangal_connect::{ConnectionKind, ConnectionSet, Findings, Placed, ProposalKind};
use kangal_kernel::transform::Transform;
use std::collections::BTreeMap;

/// What is looked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// Faces no further apart than this touch, mm.
    pub tolerance: f64,
    /// Faces of two bodies that touch.
    pub contacts: bool,
    /// Bolts through holes, as beams; else their solids are joined to what
    /// they press on and hold in.
    pub beams: bool,
    /// What new contacts do; `None`: what was proposed.
    pub behaviour: Option<Behaviour>,
}

impl Default for Wanted {
    fn default() -> Self {
        Wanted {
            tolerance: connect::Options::default().tolerance,
            contacts: true,
            beams: true,
            behaviour: None,
        }
    }
}

/// What came of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub added: usize,
    pub kept: usize,
    /// The names of connections found before and not any more: they stay.
    pub gone: Vec<String>,
    /// What looks wrong, in words.
    pub warnings: Vec<String>,
}

/// Why nothing was found out: an i18n key.
pub type Refusal = &'static str;

/// Finds the connections of the bodies of `a` that are on and merges them
/// into `a`.
pub fn find(
    a: &mut Analysis,
    source: &Source,
    lang: Lang,
    wanted: &Wanted,
) -> Result<Report, Refusal> {
    let known = a.clone();
    // The solids of the bolts too: a beam found before is found again.
    let bodies: Vec<Taking> = (known.bodies.iter().filter(|b| b.on))
        .filter_map(|entry| {
            let solid = source.solid(Some(entry.shown()))?;
            Some(Taking { entry, solid })
        })
        .collect();
    let placed: Vec<Placed> = (bodies.iter())
        .map(|t| Placed {
            id: t.entry.id,
            name: t.entry.name.clone(),
            solid: &t.solid.solid,
            transform: Transform::identity(),
            is_bolt: standard_bolts::is_bolt(source, t.entry.shown()),
        })
        .collect();
    // What shells and beams would refuse is not proposed to them.
    let only_bonds = !known.studies.is_empty() && known.studies.iter().all(only_bonds);
    let wanted = &Wanted {
        behaviour: wanted.behaviour.or(only_bonds.then_some(Behaviour::Bonded)),
        ..*wanted
    };
    let options = connect::Options {
        tolerance: wanted.tolerance,
        ..connect::Options::default()
    };
    let found = progress::stoppable(|| connect::find(&placed, &options));
    let mut found = match found {
        Err(_) | Ok(Err(connect::FindError::Stopped)) => return Err("err_ana_stopped"),
        Ok(Err(connect::FindError::BadOptions(_))) => return Err("err_ana_tolerance"),
        Ok(Err(connect::FindError::SameId(_))) => return Err("err_ana_failed"),
        Ok(Ok(found)) => found,
    };
    choose(&mut found, wanted);
    let names = Faces {
        bodies: &bodies,
        source,
        lang,
    };
    // A new set takes every proposal as a connection, in their order.
    let mut new = ConnectionSet::default();
    new.merge(&placed, &found);
    let ids = names.merge(a, new.all(), wanted);
    let mut report = Report {
        warnings: found.warnings.iter().map(|w| w.text.clone()).collect(),
        ..ids.1
    };
    note_alike(a, &found, &ids.0);
    drop_other_way(a, wanted);
    report
        .gone
        .retain(|n| a.connections.iter().any(|c| c.name == *n));
    Ok(report)
}

/// Leaves only the proposals that are wanted. The groups of alike ones and
/// the warnings name proposals by their number: the groups follow.
fn choose(found: &mut Findings, wanted: &Wanted) {
    let mut kept = Vec::new();
    let mut now = BTreeMap::new();
    for (i, p) in found.proposals.iter().enumerate() {
        let take = match p.kind {
            ProposalKind::Bolted { .. } => wanted.beams,
            _ => wanted.contacts,
        };
        if take {
            now.insert(i, kept.len());
            kept.push(p.clone());
        }
    }
    found.proposals = kept;
    for g in &mut found.groups {
        g.proposals = (g.proposals.iter())
            .filter_map(|p| now.get(p).copied())
            .collect();
    }
    if !wanted.beams {
        let solids = solid_bolts(found);
        found.proposals.extend(solids);
    }
}

/// The solids of the bolts joined to what they press on (head, nut) and
/// what holds their thread: bonded, one proposal for each pair of bodies.
fn solid_bolts(found: &Findings) -> Vec<connect::Proposal> {
    let mut out: Vec<connect::Proposal> = Vec::new();
    for c in found.contacts.iter().filter(|c| c.bolt.is_some()) {
        let holds = match c.kind {
            // A shank in a hole with clearance holds nothing.
            connect::ContactKind::CylinderInHole { .. } => c.gap.min <= 0.0,
            _ => true,
        };
        if !holds {
            continue;
        }
        let side = |i: usize| connect::Faces {
            body: c.bodies[i],
            faces: vec![c.faces[i]],
        };
        let same = out
            .iter_mut()
            .find(|p| p.sides[0][0].body == c.bodies[0] && p.sides[1][0].body == c.bodies[1]);
        match same {
            Some(p) => {
                for (own, face) in p.sides.iter_mut().zip(c.faces) {
                    if !own[0].faces.contains(&face) {
                        own[0].faces.push(face);
                    }
                }
                p.area += c.area;
            }
            None => out.push(connect::Proposal {
                kind: ProposalKind::Bonded,
                sides: [vec![side(0)], vec![side(1)]],
                contacts: Vec::new(),
                area: c.area,
                gap: Some(c.gap),
                reason: "The solid of a bolt presses here or its thread holds here: bonded."
                    .to_owned(),
                sure: true,
            }),
        }
    }
    out
}

/// Changes faces between the numbers of the solids and their names.
struct Faces<'a> {
    bodies: &'a [Taking<'a>],
    source: &'a Source,
    lang: Lang,
}

impl Faces<'_> {
    /// Takes the connections `new` over. The connection of `a` for each of
    /// them, and how many were new, kept or are gone.
    fn merge(
        &self,
        a: &mut Analysis,
        new: &[connect::Connection],
        wanted: &Wanted,
    ) -> (Vec<ItemId>, Report) {
        let before: Vec<ItemId> = a.connections.iter().map(|c| c.id).collect();
        let on_faces = self.on_faces(a);
        let mut report = Report::default();
        // Those of just the same faces or the same bolt come first: no other
        // may take them.
        let mut met: Vec<ItemId> = Vec::new();
        let mut exact = Vec::with_capacity(new.len());
        for c in new {
            let old =
                (before.iter().copied()).find(|id| !met.contains(id) && self.is_same(a, *id, c));
            met.extend(old);
            exact.push(old);
        }
        let mut ids = Vec::with_capacity(new.len());
        let mut now = Vec::new();
        for (c, exact) in new.iter().zip(exact) {
            let is_contact = !matches!(c.kind, ConnectionKind::Bolted(_));
            let old = match exact {
                Some(id) => Same::Follows(id),
                None if is_contact => same(&on_faces, &met, &key_of_new(c)),
                None => Same::New,
            };
            if is_contact && !matches!(old, Same::Stays(_)) {
                now.push(key_of_new(c));
            }
            let id = match old {
                Same::Follows(id) => {
                    report.kept += 1;
                    self.bring_up_to_date(a, id, c, wanted);
                    id
                }
                Same::Stays(id) => {
                    report.kept += 1;
                    id
                }
                Same::New => {
                    report.added += 1;
                    self.add(a, c, wanted)
                }
            };
            met.push(id);
            ids.push(id);
        }
        let over = taken_over(&on_faces, &met, &now);
        a.connections.retain(|c| !over.contains(&c.id));
        let looked_for = |c: &&Connection| match c.bolt {
            Some(_) => wanted.beams,
            None => wanted.contacts,
        };
        let gone = (a.connections.iter())
            .filter(|c| !met.contains(&c.id) && !c.reason.is_empty())
            .filter(looked_for);
        report.gone = gone.map(|c| c.name.clone()).collect();
        (ids, report)
    }

    /// The connections of `a` between faces.
    fn on_faces(&self, a: &Analysis) -> Vec<Before> {
        let own = a.connections.iter().filter(|c| c.bolt.is_none());
        own.filter_map(|c| {
            Some(Before {
                id: c.id,
                key: self.key_of(a, c)?,
                untouched: c.origin == Origin::Found && c.on,
            })
        })
        .collect()
    }

    /// Is connection `id` the one `new` is about: the same bolt, or the same
    /// faces, whichever side is the first?
    fn is_same(&self, a: &Analysis, id: ItemId, new: &connect::Connection) -> bool {
        let Some(old) = a.connection(id) else {
            return false;
        };
        match (&old.bolt, &new.kind) {
            (Some(b), ConnectionKind::Bolted(n)) => {
                let shank = b.fasteners.first().map(|f| f.shown());
                let new_shank = n.fasteners.first().and_then(|id| self.entry(*id));
                shank.is_some() && shank == new_shank.map(|t| t.entry.shown())
            }
            (None, ConnectionKind::Bonded | ConnectionKind::Sliding) => {
                self.key_of(a, old) == Some(key_of_new(new))
            }
            _ => false,
        }
    }

    fn entry(&self, id: ItemId) -> Option<&Taking<'_>> {
        self.bodies.iter().find(|t| t.entry.id == id)
    }

    /// The faces of `c`; `None` when some are lost or not searched: it stays
    /// as it is.
    fn key_of(&self, a: &Analysis, c: &Connection) -> Option<Key> {
        let side = |s: &Side| -> Option<Vec<(ItemId, usize)>> {
            let faces = a.faces_of_side(s);
            let of = |s: &Support| {
                let (body, face) = face_among(self.bodies, s)?;
                Some((self.bodies[body].entry.id, face))
            };
            faces.iter().map(of).collect()
        };
        Some(key([side(&c.first)?, side(&c.second)?]))
    }

    /// What was measured now, and for a connection nobody touched also what
    /// it does.
    fn bring_up_to_date(
        &self,
        a: &mut Analysis,
        id: ItemId,
        new: &connect::Connection,
        wanted: &Wanted,
    ) {
        let bolt = self.found_bolt(new);
        let sides = [&new.a, &new.b].map(|s| self.side(s));
        let Some(c) = a.connection_mut(id) else {
            return;
        };
        c.measured = measured(new);
        if c.origin == Origin::Found {
            c.reason = self.reason(new, bolt.as_ref(), wanted);
            c.behaviour = behaviour(new, wanted);
            [c.first, c.second] = sides;
        }
        c.bolt = bolt.or(c.bolt.take());
    }

    /// Puts `new` into `a`. Its id.
    fn add(&self, a: &mut Analysis, new: &connect::Connection, wanted: &Wanted) -> ItemId {
        let name = free_name(a, &new.name);
        let bolt = self.found_bolt(new);
        let id = a.new_id();
        a.connections.push(Connection {
            id,
            name,
            first: self.side(&new.a),
            second: self.side(&new.b),
            behaviour: behaviour(new, wanted),
            start: Start::Closed,
            reach: None,
            on: new.on,
            origin: Origin::Found,
            reason: self.reason(new, bolt.as_ref(), wanted),
            measured: measured(new),
            bolt,
            same_size: None,
            same_mesh: false,
            heat: Default::default(),
            contact_resistance: None,
            most_friction: None,
            wear: None,
            enters: None,
            alike: None,
            line: Vec::new(),
        });
        id
    }

    fn side(&self, side: &connect::Side) -> Side {
        let mut faces = Vec::new();
        for b in side {
            if let Some(t) = self.entry(b.body) {
                let of = |f: &usize| self.source.support_on(self.lang, t.solid, *f);
                faces.extend(b.faces.iter().filter_map(of));
            }
        }
        Side {
            faces,
            groups: Vec::new(),
        }
    }

    /// Why `new` is what it is, with what is known of a standard bolt.
    fn reason(
        &self,
        new: &connect::Connection,
        bolt: Option<&FoundBolt>,
        wanted: &Wanted,
    ) -> String {
        let is_sliding = matches!(new.kind, ConnectionKind::Sliding);
        if is_sliding && behaviour(new, wanted) == Behaviour::Bonded {
            return format!(
                "{} Bonded all the same: that was asked for, or the study takes no other.",
                new.reason
            );
        }
        let known = bolt.and_then(|b| standard_bolts::about(self.source, b));
        match known {
            Some(words) => format!("{} {words}", new.reason),
            None => new.reason.clone(),
        }
    }

    /// The bolt of `c`, its line in the part with the shank.
    fn found_bolt(&self, c: &connect::Connection) -> Option<FoundBolt> {
        let ConnectionKind::Bolted(bolt) = &c.kind else {
            return None;
        };
        let fasteners: Vec<BodyPlace> = (bolt.fasteners.iter())
            .filter_map(|id| self.entry(*id))
            .map(|t| BodyPlace {
                component: t.entry.component.clone(),
                body: t.entry.body,
            })
            .collect();
        let shank = self.source.placed_as(fasteners.first()?.shown())?;
        let back = shank.at.inverse();
        Some(FoundBolt {
            origin: back.point(bolt.origin).into(),
            axis: back.direction(bolt.axis).into(),
            diameter: bolt.diameter,
            clamped_length: bolt.clamped_length,
            bearing: bolt
                .bearing
                .iter()
                .all(|r| *r > 0.0)
                .then_some(bolt.bearing),
            fasteners,
        })
    }
}

fn key_of_new(c: &connect::Connection) -> Key {
    let flat = |side: &connect::Side| {
        let faces = side.iter();
        let all = faces.flat_map(|b| b.faces.iter().map(|&f| (b.body, f)));
        all.collect::<Vec<_>>()
    };
    key([flat(&c.a), flat(&c.b)])
}

fn behaviour(new: &connect::Connection, wanted: &Wanted) -> Behaviour {
    match &new.kind {
        ConnectionKind::Bolted(_) => Behaviour::Bolt(BoltValues::default()),
        ConnectionKind::Bonded => wanted.behaviour.unwrap_or(Behaviour::Bonded),
        ConnectionKind::Sliding => wanted.behaviour.unwrap_or(Behaviour::Sliding),
    }
}

fn measured(c: &connect::Connection) -> Option<Measured> {
    c.measured.map(|m| Measured {
        area: m.area,
        gap: m.gap,
    })
}

/// `name`, or `name.2`, `name.3`, ... when a connection has it.
pub(crate) fn free_name(a: &Analysis, name: &str) -> String {
    let taken = |n: &str| a.connections.iter().any(|c| c.name == n);
    let numbered = (2..).map(|i| format!("{name}.{i}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    names.find(|n| !taken(n)).unwrap_or_default()
}

/// Notes which connections differ only in their place; `ids` are those of
/// the proposals.
fn note_alike(a: &mut Analysis, found: &Findings, ids: &[ItemId]) {
    for g in &found.groups {
        let family: Vec<ItemId> = g.proposals.iter().map(|p| ids[*p]).collect();
        if family.len() < 2 {
            continue;
        }
        for id in &family {
            if let Some(c) = a.connection_mut(*id) {
                c.alike = Some(family[0]);
            }
        }
    }
}

/// Takes out what nobody touched and stands for the bolts the other way:
/// beams when their solids are joined, and the joints of those solids when
/// they are beams.
fn drop_other_way(a: &mut Analysis, wanted: &Wanted) {
    let beams = replaced_by_bolts(a);
    a.connections.retain(|c| {
        let sides = c.first.faces.iter().chain(&c.second.faces);
        let of_bolt = sides.map(Support::shown).any(|s| beams.contains(&s));
        let other = match wanted.beams {
            true => c.bolt.is_none() && of_bolt,
            false => c.bolt.is_some(),
        };
        c.origin != Origin::Found || !other
    });
}
