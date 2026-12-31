// SPDX-License-Identifier: AGPL-3.0-or-later
//! What goes on one site: the part alone, or a screw with washers and nut
//! (docs/design/standard-parts.md section 6).

use super::sites::{Site, Stack};
use crate::asm_constraint::{ConstraintKind, ElementRef, Orientation};
use crate::asm_requests::{Hold, Piece, StandardPlace};
use crate::commands::standard_chooser::filled;
use crate::own_parts::OwnPart;
use crate::reference::FramePart;
use crate::standard_part::library::{self, Choice, Data, Matching};
use glam::{DMat3, DVec3};
use kangal_kernel::transform::Transform;
use std::sync::Arc;

/// The turns of the thread that stand out of a nut, at least, when nothing else
/// is said.
pub const TURNS_OUT: f64 = 2.0;

/// The washers on one side of a joint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Washers {
    #[default]
    Plain,
    Large,
    Spring,
    /// The spring washer on the plain one.
    PlainAndSpring,
    None,
}

impl Washers {
    pub const ALL: [Washers; 5] = [
        Washers::Plain,
        Washers::Large,
        Washers::Spring,
        Washers::PlainAndSpring,
        Washers::None,
    ];
    /// Their texts, in the same order.
    pub const KEYS: &'static [&'static str] = &[
        "stdp_washer_plain",
        "stdp_washer_large",
        "stdp_washer_spring",
        "stdp_washer_both",
        "stdp_washer_none",
    ];

    /// The washers for a screw whose plain one is `plain`, the one on the part
    /// first. Those there are not in this size are left out.
    fn list(self, plain: &Choice) -> Vec<Choice> {
        let of = |family: &str| Choice::new(family, &plain.size);
        let wanted = match self {
            Washers::Plain => vec![plain.clone()],
            Washers::Large => vec![of("large_washer")],
            Washers::Spring => vec![of("spring_washer")],
            Washers::PlainAndSpring => vec![plain.clone(), of("spring_washer")],
            Washers::None => Vec::new(),
        };
        let there = |c: &Choice| library::data(c).is_ok();
        wanted.into_iter().filter(there).collect()
    }
}

/// What goes with the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extras {
    pub washer: bool,
    /// Which washers, below the head and below the nut.
    pub below_head: Washers,
    pub below_nut: Washers,
    pub nut: bool,
    /// A thin nut below the nut holds it.
    pub second: bool,
    /// So many turns of the thread stand out of the nut, at least.
    pub turns: f64,
}

impl Default for Extras {
    fn default() -> Extras {
        Extras {
            washer: false,
            below_head: Washers::Plain,
            below_nut: Washers::Plain,
            nut: false,
            second: false,
            turns: TURNS_OUT,
        }
    }
}

/// What lies on both sides of the parts a screw holds, the one on the part
/// first.
struct Layers {
    head: Vec<Choice>,
    nut: Vec<Choice>,
}

impl Extras {
    fn layers(&self, choice: &Choice) -> Layers {
        let [washer, nut] = matching(choice);
        let washer = washer.filter(|_| self.washer);
        let of = |kind: Washers| washer.as_ref().map_or(Vec::new(), |w| kind.list(w));
        let mut under = Vec::new();
        if let Some(nut) = nut.filter(|_| self.nut) {
            under = of(self.below_nut);
            let thin = Choice::new("thin_nut", &nut.size);
            under.extend(Some(thin).filter(|c| self.second && library::data(c).is_ok()));
            under.push(nut);
        }
        Layers {
            head: of(self.below_head),
            nut: under,
        }
    }
}

/// The parts that belong to `choice`: washer and nut.
pub fn matching(choice: &Choice) -> [Option<Choice>; 2] {
    let list = library::data(choice).map_or(Vec::new(), |d| d.matching);
    let mut found = [None, None];
    for m in list {
        match m {
            Matching::Washer(c) => found[0] = Some(c),
            Matching::Nut(c) => found[1] = Some(c),
        }
    }
    found
}

/// The height of washers and nuts: how much room they take on the shank.
fn height(layers: &[Choice]) -> f64 {
    let of = |d: Data| d.dimension("h");
    let each = layers
        .iter()
        .map(|c| library::data(c).ok().and_then(of).unwrap_or(0.0));
    each.sum()
}

/// The shortest length in stock of `choice` that reaches through `stack`,
/// the washers and the nut; `None` if none does or no nut can go on.
pub fn length_for(choice: &Choice, extras: Extras, stack: &Stack) -> Option<f64> {
    stack.far.as_ref()?;
    let layers = extras.layers(choice);
    if layers.nut.is_empty() {
        return None;
    }
    let family = library::catalogue::family(&choice.family)?;
    let pitch = library::data(choice).ok()?.thread?.size.pitch;
    let need = stack.depth + height(&layers.head) + height(&layers.nut) + extras.turns * pitch;
    let stock = family.lengths(choice)?.usual;
    stock.into_iter().find(|l| *l >= need - 1e-9)
}

/// The parts for `site`, the chosen one first. `offset` moves it away from
/// its seat. `stack`: what is below, when a nut is asked for.
pub fn place(
    choice: &Choice,
    extras: Extras,
    site: &Site,
    offset: f64,
    stack: Option<&Stack>,
) -> Vec<StandardPlace> {
    let layers = extras.layers(choice);
    let near = Seat::near(site);
    // What goes around a shaft lies on it, not before its end.
    let on_shaft =
        !site.hole && !site.on_face && library::data(choice).is_ok_and(|d| d.seat.around);
    let mut parts = vec![if on_shaft {
        near.turned(choice, -offset)
    } else {
        near.part(choice, height(&layers.head) + offset)
    }];
    parts.extend(near.pile(&layers.head));
    let far = stack.and_then(|s| Some((s, s.far.as_ref()?)));
    if let Some((stack, face)) = far {
        let far = Seat {
            at: site.at - site.out * stack.depth,
            normal: -site.out,
            face: Some(face),
            round: &site.round,
        };
        parts.extend(far.pile(&layers.nut));
    }
    parts
}

/// The user's own part on `site`: its origin on the seat, its Z axis away
/// from it, as the parts of the library are drawn.
pub fn place_own(part: &Arc<OwnPart>, site: &Site, offset: f64) -> StandardPlace {
    let piece = Piece::Own(part.clone());
    Seat::near(site).set(piece, offset, site.out)
}

/// A face parts sit on, one over the other.
struct Seat<'a> {
    at: DVec3,
    normal: DVec3,
    face: Option<&'a ElementRef>,
    round: &'a ElementRef,
}

impl<'a> Seat<'a> {
    fn near(site: &'a Site) -> Seat<'a> {
        Seat {
            at: site.at,
            normal: site.out,
            face: site.seat.as_ref(),
            round: &site.round,
        }
    }

    /// The part `up` above the face, its head away from it.
    fn part(&self, choice: &Choice, up: f64) -> StandardPlace {
        self.set(Piece::Standard(filled(choice)), up, self.normal)
    }

    /// One on the other, the first on the face.
    fn pile(&self, layers: &[Choice]) -> Vec<StandardPlace> {
        let place = |(i, c): (usize, &Choice)| self.part(c, height(&layers[..i]));
        layers.iter().enumerate().map(place).collect()
    }

    /// The part turned over.
    fn turned(&self, choice: &Choice, up: f64) -> StandardPlace {
        self.set(Piece::Standard(filled(choice)), up, -self.normal)
    }

    fn set(&self, piece: Piece, up: f64, z: DVec3) -> StandardPlace {
        let orientation = if z == self.normal {
            Orientation::Same
        } else {
            Orientation::Opposite
        };
        let on_face = match up {
            0.0 => ConstraintKind::Coincidence { orientation },
            // Measured from the part, along its own axis.
            up => ConstraintKind::Offset {
                distance: -up * z.dot(self.normal).signum(),
                orientation,
            },
        };
        let in_line = ConstraintKind::Coincidence {
            orientation: Orientation::Undefined,
        };
        let mut holds = vec![Hold {
            kind: in_line,
            part: FramePart::Z,
            on: self.round.clone(),
        }];
        holds.extend(self.face.map(|face| Hold {
            kind: on_face,
            part: FramePart::Xy,
            on: face.clone(),
        }));
        StandardPlace {
            piece,
            at: standing(self.at + self.normal * up, z),
            holds,
        }
    }
}

/// The part's origin at `at`, its axis along `z`.
fn standing(at: DVec3, z: DVec3) -> Transform {
    let x = z.any_orthonormal_vector();
    let turn = DMat3::from_cols(x, z.cross(x), z);
    Transform::from_parts(turn, at).unwrap_or_else(|| Transform::translation(at))
}
