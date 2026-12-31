// SPDX-License-Identifier: AGPL-3.0-or-later
//! What to connect, how, and why (docs/design/connections.md, "Proposals").

use crate::body::Body;
use crate::bolt::{is_small, Bolt, BoltEnd};
use crate::contact::{Contact, ContactKind, Gap};
use kangal_geom::brep::FaceId;
use kangal_geom::surface::Surface;
use serde::Serialize;

/// Gaps up to this are none, mm.
pub(crate) const NO_GAP: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ProposalKind {
    /// The faces move together.
    Bonded,
    /// The faces stay on each other and slide along each other.
    Sliding,
    /// The bolt of this number.
    Bolted { bolt: usize },
}

/// Some faces of one body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Faces {
    pub body: usize,
    pub faces: Vec<FaceId>,
}

/// A connection worth making.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Proposal {
    pub kind: ProposalKind,
    /// The two sides. Of a bolt: the faces under its head, and those under
    /// its nut or second head or the threaded hole.
    pub sides: [Vec<Faces>; 2],
    /// The contacts it stands for.
    pub contacts: Vec<usize>,
    /// The common area, mm²; of a bolt, under its head.
    pub area: f64,
    /// `None` for a bolt.
    pub gap: Option<Gap>,
    /// Why, in plain words with the names of the parts.
    pub reason: String,
    /// `false`: worth a look before it is taken over.
    pub sure: bool,
}

/// A length or an area as it is read: four digits at most.
pub(crate) fn number(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return "0".into();
    }
    let digits = (3 - x.abs().log10().floor() as i32).clamp(0, 6) as usize;
    let s = format!("{x:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Why two faces are connected the way they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Flat,
    /// Flat faces pressed together by bolts.
    Clamped,
    /// Under a bolt, but one of the two is a washer.
    Washer,
    Pin,
    PressFit,
    Ball,
    LineOrPoint,
    Shaped,
}

fn why(bodies: &[Body], bolts: &[Bolt], c: &Contact) -> Why {
    let [a, b] = c.bodies;
    match c.kind {
        ContactKind::PlaneOnPlane { .. } => {
            if c.held_by.is_empty() {
                Why::Flat
            } else if c
                .held_by
                .iter()
                .any(|&k| is_small(bodies, &bolts[k], a) || is_small(bodies, &bolts[k], b))
            {
                Why::Washer
            } else {
                Why::Clamped
            }
        }
        ContactKind::CylinderInHole { .. } if c.gap.max < -NO_GAP => Why::PressFit,
        ContactKind::CylinderInHole { .. } => Why::Pin,
        ContactKind::General { line_or_point } => {
            let ball = |b: usize, f: FaceId| {
                matches!(bodies[b].solid.faces[f].surface, Surface::Sphere(_))
            };
            if line_or_point {
                Why::LineOrPoint
            } else if ball(a, c.faces[0]) && ball(b, c.faces[1]) {
                Why::Ball
            } else {
                Why::Shaped
            }
        }
    }
}

impl Why {
    fn kind(self) -> ProposalKind {
        match self {
            Why::Flat | Why::Washer | Why::PressFit | Why::Shaped => ProposalKind::Bonded,
            Why::Clamped | Why::Pin | Why::Ball | Why::LineOrPoint => ProposalKind::Sliding,
        }
    }

    fn text(self, a: &str, b: &str, c: &Contact, area: f64, gap: Gap) -> String {
        let area = number(area);
        let mut s = match self {
            Why::Flat => format!(
                "Flat faces of {a} and {b} lie on each other over {area} mm² and nothing else holds them: bonded."
            ),
            Why::Clamped => format!(
                "Flat faces of {a} and {b} lie on each other over {area} mm² and are pressed together by a bolt, which carries the load: sliding without gap."
            ),
            Why::Washer => format!(
                "Flat faces of {a} and {b} lie on each other over {area} mm² under a bolt, one of them a washer: bonded."
            ),
            Why::Pin | Why::PressFit => {
                let ContactKind::CylinderInHole {
                    pin_diameter,
                    hole_diameter,
                    pin_first,
                    ..
                } = c.kind
                else {
                    return String::new();
                };
                let (pin, hole) = if pin_first { (a, b) } else { (b, a) };
                let (p, h) = (number(pin_diameter), number(hole_diameter));
                if self == Why::Pin {
                    format!("{pin} (diameter {p} mm) sits in a hole of {hole} (diameter {h} mm) and can turn and move along it: sliding without gap.")
                } else {
                    format!("{pin} (diameter {p} mm) is larger than its hole in {hole} (diameter {h} mm), a press fit: bonded.")
                }
            }
            Why::Ball => format!(
                "A ball face of one of {a} and {b} sits in a socket of the other over {area} mm² and can turn: sliding without gap."
            ),
            Why::LineOrPoint => format!(
                "{a} and {b} touch only along a line or at a point: sliding without gap. The area of {area} mm² depends on the tolerance."
            ),
            Why::Shaped => format!(
                "Shaped faces of {a} and {b} follow each other over {area} mm²: bonded."
            ),
        };
        if self != Why::LineOrPoint {
            if gap.min > NO_GAP {
                let g = if gap.max - gap.min > NO_GAP {
                    format!("{} to {}", number(gap.min), number(gap.max))
                } else {
                    number(gap.max)
                };
                s.push_str(&format!(" There is a gap of {g} mm between them."));
            } else if self != Why::PressFit && gap.max < -NO_GAP {
                s.push_str(&format!(
                    " They are in each other by {} mm.",
                    number(-gap.min)
                ));
            }
        }
        s
    }
}

fn add_face(side: &mut Vec<Faces>, body: usize, face: FaceId) {
    match side.iter_mut().find(|s| s.body == body) {
        Some(s) if s.faces.contains(&face) => {}
        Some(s) => s.faces.push(face),
        None => side.push(Faces {
            body,
            faces: vec![face],
        }),
    }
}

/// The bolts first, then for each pair of bodies its contacts that no bolt
/// takes, those of one sort together.
pub(crate) fn proposals(bodies: &[Body], contacts: &[Contact], bolts: &[Bolt]) -> Vec<Proposal> {
    let mut out: Vec<Proposal> = bolts
        .iter()
        .enumerate()
        .map(|(k, b)| bolted(bodies, contacts, k, b))
        .collect();
    struct Sort {
        bodies: [usize; 2],
        why: Why,
        contacts: Vec<usize>,
    }
    let mut sorts: Vec<Sort> = Vec::new();
    for (k, c) in contacts.iter().enumerate() {
        if c.bolt.is_some() {
            continue;
        }
        let w = why(bodies, bolts, c);
        // Near contacts of one pair follow each other in the list.
        match sorts
            .iter_mut()
            .rev()
            .take_while(|s| s.bodies == c.bodies)
            .find(|s| s.why == w)
        {
            Some(s) => s.contacts.push(k),
            None => sorts.push(Sort {
                bodies: c.bodies,
                why: w,
                contacts: vec![k],
            }),
        }
    }
    for s in sorts {
        let mut sides = [Vec::new(), Vec::new()];
        let mut area = 0.0;
        let mut gap = Gap {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        };
        for &k in &s.contacts {
            let c = &contacts[k];
            for (side, (&b, &f)) in sides.iter_mut().zip(c.bodies.iter().zip(&c.faces)) {
                add_face(side, b, f);
            }
            area += c.area;
            gap.min = gap.min.min(c.gap.min);
            gap.max = gap.max.max(c.gap.max);
        }
        let [a, b] = s.bodies.map(|b| bodies[b].name.as_str());
        let first = &contacts[s.contacts[0]];
        out.push(Proposal {
            kind: s.why.kind(),
            reason: s.why.text(a, b, first, area, gap),
            sure: s.why != Why::LineOrPoint
                && (s.why == Why::Pin || gap.min <= NO_GAP)
                && (s.why == Why::PressFit || gap.max >= -NO_GAP),
            sides,
            contacts: s.contacts,
            area,
            gap: Some(gap),
        });
    }
    out
}

fn bolted(bodies: &[Body], contacts: &[Contact], k: usize, b: &Bolt) -> Proposal {
    let name = |x: usize| bodies[x].name.as_str();
    let side = |s: &[crate::bolt::Bearing]| {
        let mut out = Vec::new();
        for x in s {
            for &f in &x.part_faces {
                add_face(&mut out, x.part, f);
            }
        }
        out
    };
    let parts: Vec<&str> = b.clamped.iter().map(|&x| name(x)).collect();
    let parts = match parts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => parts.concat(),
    };
    let ends = match (b.end, b.nuts.as_slice()) {
        (BoltEnd::Nut, [n, m]) => format!("has the nuts {} and {} on its ends", name(*n), name(*m)),
        (BoltEnd::Nut, n) => format!(
            "has a head on one side and the nut {} on the other",
            n.first().map_or("", |&n| name(n))
        ),
        (BoltEnd::ThreadedHole, _) => format!(
            "has a head on one side and ends in a hole of {} that fits it without clearance, taken as threaded",
            b.far.first().map_or("", |f| name(f.part))
        ),
        (BoltEnd::Head, _) => "has a head on both sides".to_string(),
    };
    let mut reason = format!(
        "{} (diameter {} mm) goes through the holes of {parts} and {ends}: bolted, with {} mm clamped.",
        name(b.body),
        number(b.diameter),
        number(b.clamped_length),
    );
    if let Some((x, y)) = b.open {
        reason.push_str(&format!(
            " {} and {} follow each other on it but do not touch.",
            name(x),
            name(y)
        ));
    } else if !b.sure {
        reason.push_str(
            " All its holes fit without clearance, so it may be a shaft or a pin with a shoulder.",
        );
    }
    Proposal {
        kind: ProposalKind::Bolted { bolt: k },
        sides: [side(&b.head), side(&b.far)],
        contacts: (0..contacts.len())
            .filter(|&c| contacts[c].bolt == Some(k))
            .collect(),
        area: b.head.iter().map(|h| h.area).sum(),
        gap: None,
        reason,
        sure: b.sure,
    }
}
