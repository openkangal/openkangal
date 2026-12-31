// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored connections of an analysis (docs/design/connections.md, "The
//! model").
//!
//! A connection names bodies by their permanent numbers. Its faces are
//! numbers of the solid they were found on; the document that stores it
//! maps them to its persistent face names ([`Connection::bodies_mut`]).

use crate::bolt::BoltEnd;
use crate::contact::Gap;
use crate::propose::{Faces, ProposalKind};
use crate::{Findings, Placed};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The permanent number of a connection: never given twice in a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ConnectionId(pub u64);

/// Some faces of one body.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BodyFaces {
    pub body: u64,
    pub faces: Vec<usize>,
}

/// One side of a connection: faces of one body, or of several.
pub type Side = Vec<BodyFaces>;

/// What a bolt is, for a study that replaces its bodies by a beam.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoltData {
    /// Where the head presses, on the axis.
    pub origin: DVec3,
    /// From the head to the other end.
    pub axis: DVec3,
    /// mm.
    pub diameter: f64,
    /// mm.
    pub clamped_length: f64,
    /// The outer radius of the ring that presses at each end, mm.
    #[serde(default)]
    pub bearing: [f64; 2],
    /// The last part holds the thread itself.
    pub threaded_hole: bool,
    /// The bodies the bolt stands for: itself and its nuts.
    pub fasteners: Vec<u64>,
    /// What it clamps, from the head on.
    pub clamped: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionKind {
    /// The faces move together.
    Bonded,
    /// The faces stay on each other and slide.
    Sliding,
    /// The sides are the faces under the head and those under the nut (or
    /// the threaded hole).
    Bolted(BoltData),
}

/// The give of a connection for each mm² of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stiffness {
    /// Along the normal, N/mm³.
    pub normal: f64,
    /// Along the faces, N/mm³.
    pub tangential: f64,
}

/// Values a study may read; `None` leaves the choice to the study.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The tension of a bolt before any load, N.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preload: Option<f64>,
    /// `None`: stiff.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<Stiffness>,
    /// Heat through each mm² and kelvin, mW/(mm²·K); `None`: no resistance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conductance: Option<f64>,
    /// How far apart the faces may be and still be joined, mm; `None`: the
    /// gap that was found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
}

/// Where a connection comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Proposed and not touched since.
    Found,
    /// Made or changed by the user.
    User,
}

/// What was measured when the connection was found.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// mm².
    pub area: f64,
    /// mm, below zero where the faces are in each other.
    pub gap: [f64; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: ConnectionId,
    pub name: String,
    pub kind: ConnectionKind,
    pub a: Side,
    pub b: Side,
    /// Off: kept, but no study uses it.
    pub on: bool,
    #[serde(default)]
    pub settings: Settings,
    pub origin: Origin,
    /// Why it was proposed; empty for one made by hand.
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub measured: Option<Measured>,
}

/// Why a connection cannot be used.
#[derive(Clone, Debug, PartialEq)]
pub enum ConnectionError {
    /// A side has no faces.
    EmptySide,
    /// A body is on both sides.
    SameBody(u64),
    BadValue(&'static str),
    /// A preload on something that is no bolt.
    PreloadWithoutBolt,
    Unknown(ConnectionId),
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectionError::EmptySide => write!(f, "one side of the connection has no faces"),
            ConnectionError::SameBody(b) => {
                write!(f, "body {b} is on both sides of the connection")
            }
            ConnectionError::BadValue(what) => write!(f, "bad value: {what}"),
            ConnectionError::PreloadWithoutBolt => write!(f, "only a bolt can have a preload"),
            ConnectionError::Unknown(id) => write!(f, "there is no connection {}", id.0),
        }
    }
}

impl std::error::Error for ConnectionError {}

/// A side in one order, to compare sides.
fn sorted(side: &Side) -> Side {
    let mut s = side.clone();
    for b in &mut s {
        b.faces.sort_unstable();
        b.faces.dedup();
    }
    s.sort();
    s
}

impl Connection {
    /// Whether it can be used by a study.
    pub fn check(&self) -> Result<(), ConnectionError> {
        for side in [&self.a, &self.b] {
            if side.is_empty() || side.iter().any(|s| s.faces.is_empty()) {
                return Err(ConnectionError::EmptySide);
            }
        }
        if let ConnectionKind::Bolted(b) = &self.kind {
            // One part may lie under both the head and the nut.
            let sizes = [b.diameter, b.clamped_length];
            if sizes.iter().any(|x| !(x.is_finite() && *x > 0.0)) {
                return Err(ConnectionError::BadValue(
                    "the diameter and the clamped length must be above zero",
                ));
            }
            if !(b.origin.is_finite() && (b.axis.length() - 1.0).abs() <= 1e-6) {
                return Err(ConnectionError::BadValue("the axis must be a unit vector"));
            }
        } else {
            if let Some(s) = self
                .a
                .iter()
                .find(|s| self.b.iter().any(|t| t.body == s.body))
            {
                return Err(ConnectionError::SameBody(s.body));
            }
            if self.settings.preload.is_some() {
                return Err(ConnectionError::PreloadWithoutBolt);
            }
        }
        let s = &self.settings;
        let bad = |v: Option<f64>| v.is_some_and(|v| !(v.is_finite() && v >= 0.0));
        if bad(s.preload) {
            return Err(ConnectionError::BadValue("the preload is negative"));
        }
        if bad(s.conductance) {
            return Err(ConnectionError::BadValue("the conductance is negative"));
        }
        if bad(s.tolerance) {
            return Err(ConnectionError::BadValue("the tolerance is negative"));
        }
        if s.stiffness
            .is_some_and(|k| bad(Some(k.normal)) || bad(Some(k.tangential)))
        {
            return Err(ConnectionError::BadValue("the stiffness is negative"));
        }
        Ok(())
    }

    /// The faces of both sides, to map them when the parts have changed.
    pub fn bodies_mut(&mut self) -> impl Iterator<Item = &mut BodyFaces> {
        self.a.iter_mut().chain(self.b.iter_mut())
    }

    /// Whether both join the same faces, whichever side is the first.
    fn joins_same(&self, o: &Connection) -> bool {
        let bolt = |c: &Connection| matches!(c.kind, ConnectionKind::Bolted(_));
        let (a, b, p, q) = (sorted(&self.a), sorted(&self.b), sorted(&o.a), sorted(&o.b));
        bolt(self) == bolt(o) && ((a == p && b == q) || (a == q && b == p))
    }
}

/// The connections of an analysis.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConnectionSet {
    next: u64,
    connections: Vec<Connection>,
}

/// What [`ConnectionSet::merge`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    pub added: Vec<ConnectionId>,
    /// Were there already; what the user set was kept.
    pub kept: Vec<ConnectionId>,
    /// Found before, but not any more. They stay in the set: the caller
    /// shows them and removes them or not.
    pub gone: Vec<ConnectionId>,
}

impl ConnectionSet {
    pub fn all(&self) -> &[Connection] {
        &self.connections
    }

    /// Those a study uses.
    pub fn active(&self) -> impl Iterator<Item = &Connection> {
        self.connections.iter().filter(|c| c.on)
    }

    pub fn get(&self, id: ConnectionId) -> Option<&Connection> {
        self.connections.iter().find(|c| c.id == id)
    }

    /// Adds a connection made by hand. Its id is set here.
    pub fn add(&mut self, connection: Connection) -> Result<ConnectionId, ConnectionError> {
        connection.check()?;
        Ok(self.push(connection))
    }

    fn push(&mut self, mut c: Connection) -> ConnectionId {
        // A set read from a file made by hand may have a low `next`.
        let used = self.connections.iter().map(|c| c.id.0 + 1).max();
        let id = self.next.max(used.unwrap_or(0));
        self.next = id + 1;
        c.id = ConnectionId(id);
        self.connections.push(c);
        ConnectionId(id)
    }

    /// Changes a connection; it counts as the user's from then on. Nothing
    /// changes when the result cannot be used.
    pub fn change(
        &mut self,
        id: ConnectionId,
        f: impl FnOnce(&mut Connection),
    ) -> Result<(), ConnectionError> {
        let c = self
            .connections
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(ConnectionError::Unknown(id))?;
        let mut new = c.clone();
        f(&mut new);
        new.id = id;
        new.origin = Origin::User;
        new.check()?;
        *c = new;
        Ok(())
    }

    pub fn remove(&mut self, id: ConnectionId) -> Option<Connection> {
        let k = self.connections.iter().position(|c| c.id == id)?;
        Some(self.connections.remove(k))
    }

    /// Takes over the proposals for `parts`. A connection of the same faces
    /// keeps its id and all the user set; one nobody touched is brought up
    /// to date.
    pub fn merge(&mut self, parts: &[Placed], found: &Findings) -> Merged {
        let mut out = Merged::default();
        let before = self.connections.len();
        let mut met = vec![false; before];
        for p in &found.proposals {
            let new = from_proposal(parts, found, p);
            // Two faces may be joined twice, for two reasons: each once.
            let old = (0..before).find(|&k| !met[k] && self.connections[k].joins_same(&new));
            match old {
                Some(k) => {
                    met[k] = true;
                    let c = &mut self.connections[k];
                    c.measured = new.measured;
                    if c.origin == Origin::Found {
                        c.kind = new.kind;
                        c.reason = new.reason;
                    } else if let (ConnectionKind::Bolted(old), ConnectionKind::Bolted(new)) =
                        (&mut c.kind, new.kind)
                    {
                        // The place follows the parts, whoever owns it.
                        old.origin = new.origin;
                        old.axis = new.axis;
                    }
                    out.kept.push(c.id);
                }
                None => out.added.push(self.push(new)),
            }
        }
        out.gone = self.connections[..before]
            .iter()
            .zip(&met)
            .filter(|(c, met)| !**met && !c.reason.is_empty())
            .map(|(c, _)| c.id)
            .collect();
        out
    }
}

fn from_proposal(parts: &[Placed], found: &Findings, p: &crate::Proposal) -> Connection {
    let id = |b: usize| parts[b].id;
    let name = |b: usize| parts[b].name.as_str();
    let side = |s: &[Faces]| -> Side {
        s.iter()
            .map(|f| BodyFaces {
                body: id(f.body),
                faces: f.faces.clone(),
            })
            .collect()
    };
    let pair = || {
        let first = |s: &[Faces]| s.first().map_or("", |f| name(f.body));
        format!("{} - {}", first(&p.sides[0]), first(&p.sides[1]))
    };
    let (kind, title) = match p.kind {
        ProposalKind::Bonded => (ConnectionKind::Bonded, pair()),
        ProposalKind::Sliding => (ConnectionKind::Sliding, pair()),
        ProposalKind::Bolted { bolt } => {
            let b = &found.bolts[bolt];
            let fasteners = std::iter::once(b.body).chain(b.nuts.iter().copied());
            let data = BoltData {
                origin: b.origin,
                axis: b.axis,
                diameter: b.diameter,
                clamped_length: b.clamped_length,
                bearing: b.bearing,
                threaded_hole: b.end == BoltEnd::ThreadedHole,
                fasteners: fasteners.map(id).collect(),
                clamped: b.clamped.iter().map(|&x| id(x)).collect(),
            };
            (ConnectionKind::Bolted(data), name(b.body).to_string())
        }
    };
    let mut out = Connection {
        id: ConnectionId(0),
        name: title,
        kind,
        a: side(&p.sides[0]),
        b: side(&p.sides[1]),
        on: true,
        settings: Settings::default(),
        origin: Origin::Found,
        reason: p.reason.clone(),
        measured: p.gap.map(|Gap { min, max }| Measured {
            area: p.area,
            gap: [min, max],
        }),
    };
    // A nut that touches nothing leaves a side empty: for the user to fill.
    out.on = out.check().is_ok();
    out
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
