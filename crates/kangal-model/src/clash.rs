// SPDX-License-Identifier: AGPL-3.0-or-later
//! Space Analysis Clash (docs/design/clash.md): which pairs of parts of a
//! product interfere, touch, or come closer than a clearance.
//!
//! The rules (docs/design/clash.md):
//!
//! - **Contact**: the parts are within the contact band of each other,
//!   whether a small gap or a small overlap: the band is the sum of the
//!   two parts' sags (0.2 mm each by default), 0.4 mm. Value 0.
//!   How far an overlap crosses is the thickness of the common volume
//!   (twice its volume over its area): a pin of radius 5 in a hole of 4.8
//!   crosses by 0.2 and touches.
//! - **Clash**: they overlap by more than the band. The value is minus the
//!   penetration depth (the least move that separates them); a measure on a tessellation
//!   would read about the band less than the true depth.
//!   OpenKangal reports the exact depth along the candidate directions and
//!   the exact volume of the interference.
//! - **Clearance** (only when a clearance is asked for): apart by more than
//!   the band but less than the clearance. Value: the minimum distance.
//!
//! The computation works on the exact solids of the view (`Shape::solid`,
//! placed in the product's frame): the boolean intersection gives the
//! interference volume, the exact face-to-face distance the gaps. A pair for
//! which that takes too long, or is refused, is answered by the triangles of
//! its parts, with the accuracy of that ([`Conflict::accuracy`]).
//!
//! An imported mesh (no B-rep) takes part by its triangles, against the
//! tessellation of the other side (clash_mesh.rs): crossing triangles, or
//! one inside the other, are a clash with no volume and no depth (value 0);
//! the gaps are measured between the triangles.

use crate::build::Shape;
use crate::product::{component_of, part_of, ComponentId, Product};
use glam::{DQuat, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::parallel;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;

mod by_triangles;
mod check;
mod distance;
#[cfg(test)]
mod helical_tests;
mod kept;
mod lines;
mod moved;
pub mod news;
mod one_axis;
mod pair;
mod places;
pub mod rules;
mod run;
pub(crate) mod thread;

pub use check::{check, state_of, Checked, Seen};
pub use distance::{min_distance, min_distance_moved, Gap};
pub use kept::{KeptCheck, KeptConflict, NEW_CHECK};
pub use moved::depth_moved;
pub use news::Change;
use pair::{bodies, box_gap, Body};

pub use run::{compute, compute_named};
pub use thread::{thread_wall, Threads};

/// The sag each part has by default (mm): two parts closer than
/// the sum of their sags are in contact.
pub const DEFAULT_SAG: f64 = 0.2;

/// What a pair of parts does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Clash,
    Contact,
    Clearance,
    /// The check was cancelled before the pair was decided, or neither the
    /// exact way nor the triangles told in their time ([`Conflict::late`]).
    Unknown,
}

impl Kind {
    /// The i18n key of its name in the result list.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Clash => "clash_kind_clash",
            Kind::Contact => "clash_kind_contact",
            Kind::Clearance => "clash_kind_clearance",
            Kind::Unknown => "clash_kind_unknown",
        }
    }
}

impl Conflict {
    /// The i18n key of what the result list calls it.
    pub fn type_key(&self) -> &'static str {
        match self.late {
            true => "clash_kind_late",
            false => self.kind.key(),
        }
    }
}

/// The status the user gives a conflict (three of them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    NotInspected,
    Relevant,
    Irrelevant,
}

impl Status {
    pub const KEYS: &'static [&'static str] = &[
        "clash_status_not_inspected",
        "clash_status_relevant",
        "clash_status_irrelevant",
    ];

    /// Nobody looked at it yet.
    pub fn is_open(&self) -> bool {
        *self == Status::NotInspected
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Status::Relevant,
            2 => Status::Irrelevant,
            _ => Status::NotInspected,
        }
    }
}

/// Which pairs are checked (the dialog's second Type list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    /// Every pair of parts of the product.
    #[default]
    BetweenAll,
    /// The pairs inside the first selection.
    InsideOne,
    /// The parts of the first selection against all the others.
    AgainstAll,
    /// The parts of the first selection against those of the second.
    BetweenTwo,
}

impl Scope {
    pub const KEYS: &'static [&'static str] = &[
        "clash_scope_between_all",
        "clash_scope_inside_one",
        "clash_scope_against_all",
        "clash_scope_between_two",
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Scope::InsideOne,
            2 => Scope::AgainstAll,
            3 => Scope::BetweenTwo,
            _ => Scope::BetweenAll,
        }
    }

    /// Whether it needs the first selection; the second.
    pub fn selections(self) -> (bool, bool) {
        match self {
            Scope::BetweenAll => (false, false),
            Scope::InsideOne | Scope::AgainstAll => (true, false),
            Scope::BetweenTwo => (true, true),
        }
    }
}

/// Clash detection while components are dragged (Manipulation
/// Parameters, Clash Detection: off, on, stop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Watch {
    #[default]
    Off,
    /// Show clash: the parts that clash are highlighted while dragging.
    Show,
    /// Stop on clash: the move stops before the parts interpenetrate; the
    /// parts it stopped for are highlighted.
    Stop,
}

impl Watch {
    pub const KEYS: &'static [&'static str] =
        &["clash_watch_off", "clash_watch_show", "clash_watch_stop"];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Watch::Show,
            2 => Watch::Stop,
            _ => Watch::Off,
        }
    }
}

/// What a clash computation looks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Clearance + Contact + Clash: pairs closer than this are listed too.
    /// `None`: Contact + Clash.
    pub clearance: Option<f64>,
    /// The sag of each part: the contact band is twice this.
    pub sag: f64,
    /// How long the exact way may take for one pair among several; after it
    /// the triangles answer, with as long again for closer looks. A pair still
    /// open then, or checked alone, has six times that.
    /// `None`: as long as it needs.
    pub pair_limit: Option<Duration>,
}

/// The time a pair gets by default ([`Options::pair_limit`]).
pub const PAIR_LIMIT: Duration = Duration::from_secs(10);

impl Options {
    /// The contact band: closer than this, or crossing by less, touches.
    pub fn band(&self) -> f64 {
        2.0 * self.sag
    }

    /// The distance up to which a pair is worth a row.
    fn reach(&self) -> f64 {
        self.band().max(self.clearance.unwrap_or(0.0))
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            clearance: None,
            sag: DEFAULT_SAG,
            pair_limit: Some(PAIR_LIMIT),
        }
    }
}

/// One conflict: a pair of parts and what they do.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub a: ComponentId,
    pub b: ComponentId,
    pub kind: Kind,
    /// Minus the penetration depth for a clash, 0 for a
    /// contact, the minimum distance for a clearance (mm).
    pub value: f64,
    /// The volume of the interference (mm³; 0 unless they overlap).
    pub volume: f64,
    /// How far off its lengths may be (mm) when the triangles of the parts
    /// told it; `None`: it is exact.
    pub accuracy: Option<f64>,
    /// The closest points, when they are apart or touch; of an interference
    /// told by the triangles the ends of a line through it.
    pub points: Option<(DVec3, DVec3)>,
    /// The interference, for a clash: the solid both share. Empty when the
    /// triangles told it.
    pub common: Vec<Solid>,
    /// Of one not decided: its time was over. `false`: the check was cancelled.
    pub late: bool,
    pub status: Status,
    /// What the user wrote about it.
    pub comment: String,
    /// The middle of what they share, or of the closest points: in the axes of
    /// the product, in a kept or compared check in those of part `a`.
    pub place: Option<DVec3>,
    /// How it stands to the check before; `None`: there was none.
    pub change: Option<Change>,
    /// The status it had before it changed so that it has to be looked at
    /// again.
    pub was: Status,
}

/// The parts (components with something shown) below the selected item:
/// a component (itself when it is a part), a sub-product (the parts below
/// it), or the product itself (`product::root_item()`: all of them).
pub fn parts_below(p: &Product, shapes: &[Shape], item: ComponentId) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for s in shapes {
        let part = part_of(s.feature);
        let c = component_of(s.feature);
        if out.contains(&part) {
            continue;
        }
        let below = crate::product::is_root_item(crate::doc::FeatureId(item))
            || c == item
            || p.child_in(Some(item), c).is_some();
        if below {
            out.push(part);
        }
    }
    out
}

/// The pairs `scope` checks, from the parts of the two selections.
pub fn pairs(
    all: &[ComponentId],
    scope: Scope,
    one: &[ComponentId],
    two: &[ComponentId],
) -> Vec<(ComponentId, ComponentId)> {
    let mut out = Vec::new();
    let mut known = HashSet::new();
    let mut add = |a: ComponentId, b: ComponentId| {
        if a != b && known.insert((a.min(b), a.max(b))) {
            out.push((a, b));
        }
    };
    let within = |list: &[ComponentId], add: &mut dyn FnMut(ComponentId, ComponentId)| {
        for (i, &a) in list.iter().enumerate() {
            for &b in &list[i + 1..] {
                add(a, b);
            }
        }
    };
    match scope {
        Scope::BetweenAll => within(all, &mut add),
        Scope::InsideOne => within(one, &mut add),
        Scope::AgainstAll => {
            for &a in one {
                for &b in all.iter().filter(|b| !one.contains(b)) {
                    add(a, b);
                }
            }
        }
        Scope::BetweenTwo => {
            for &a in one {
                for &b in two {
                    add(a, b);
                }
            }
        }
    }
    out
}

/// The pairs (moved part, other part), and those of two parts that move
/// apart from each other, that clash once the components
/// `moved` take the placements given, where `built` holds the placements
/// the view's `shapes` were made with: what Show clash highlights and
/// Stop on clash stops before (contacts do not count).
pub fn clashes_after(
    p: &Product,
    built: &crate::asm_flexible::AsBuilt,
    moved: &[(ComponentId, Transform)],
    sag: f64,
) -> Vec<(ComponentId, ComponentId)> {
    let all = depths_after(p, built, moved, sag).into_iter();
    all.map(|(a, b, _)| (a, b)).collect()
}

/// [`clashes_after`] with how far each pair goes into each other: the least
/// move that takes them apart, mm; 0 where that is not known.
pub fn depths_after(
    p: &Product,
    built: &crate::asm_flexible::AsBuilt,
    moved: &[(ComponentId, Transform)],
    sag: f64,
) -> Vec<(ComponentId, ComponentId, f64)> {
    let o = Options {
        clearance: None,
        sag,
        pair_limit: None,
    };
    let shapes = built.shapes;
    let mut mine: Vec<(ComponentId, Transform)> = Vec::new();
    for (c, at) in moved {
        let Some(was) = built.placed.world(*c) else {
            continue;
        };
        let delta = was.inverse().then(at);
        for part in built.parts(p, *c) {
            mine.push((part, delta));
        }
    }
    let others: Vec<ComponentId> = parts_below(p, shapes, crate::product::root_item().0)
        .into_iter()
        .filter(|c| !mine.iter().any(|m| m.0 == *c))
        .collect();
    let moved: Vec<Vec<Body>> = mine
        .iter()
        .map(|(m, delta)| bodies(shapes, *m).iter().map(|b| b.moved(delta)).collect())
        .collect();
    let still: Vec<Vec<Body>> = others.iter().map(|c| bodies(shapes, *c)).collect();
    // Parts that move as one stay to each other as they were.
    let apart = |a: &Transform, b: &Transform| {
        let mut both = a.rot.to_cols_array().into_iter().zip(b.rot.to_cols_array());
        both.any(|(x, y)| (x - y).abs() > 1e-12) || a.translation.distance(b.translation) > 1e-9
    };
    // A screw that is turned into its hole, and goes on in it, does not clash.
    let threads: Vec<Vec<_>> = (mine.iter())
        .map(|(m, delta)| {
            let own = thread::on_part(built.threads, *m);
            own.iter().map(|t| t.transformed(delta)).collect()
        })
        .chain(others.iter().map(|c| thread::on_part(built.threads, *c)))
        .collect();
    let n = moved.len();
    let across = (0..n).flat_map(|i| (0..still.len()).map(move |j| (i, n + j)));
    let among = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j)));
    let pairs: Vec<(usize, usize)> = across
        .chain(among.filter(|&(i, j)| apart(&mine[i].1, &mine[j].1)))
        .collect();
    let body = |k: usize| if k < n { &moved[k] } else { &still[k - n] };
    let name = |k: usize| if k < n { mine[k].0 } else { others[k - n] };
    let hits = parallel::map(pairs.len(), |k| {
        let (a, b) = pairs[k];
        let late = run::within(PAIR_LIMIT);
        let side = |k: usize| (&body(k)[..], &threads[k][..]);
        let (row, _) = thread::pair_in_threads(side(a), side(b), &o, late.as_ref());
        row.filter(|c| c.kind == Kind::Clash).map(|c| c.value.abs())
    });
    (hits.into_iter().enumerate())
        .filter_map(|(k, depth)| Some((name(pairs[k].0), name(pairs[k].1), depth?)))
        .collect()
}

/// `t` taken the fraction `s` of the way from `a` (0) to `b` (1): the
/// translation straight, the rotation along the shortest arc.
pub fn between(a: &Transform, b: &Transform, s: f64) -> Transform {
    let qa = DQuat::from_mat3(&a.rot);
    let qb = DQuat::from_mat3(&b.rot);
    let rot = glam::DMat3::from_quat(qa.slerp(qb, s));
    Transform::from_parts(rot, a.translation.lerp(b.translation, s)).unwrap_or(*a)
}

/// Band Analysis: the triangles of the tessellation of part
/// `a` whose middle lies between `min` and `max` from part `b` (by the
/// triangles of `b`), with their total area.
pub fn band(shapes: &[Shape], a: u64, b: u64, min: f64, max: f64) -> (Vec<[DVec3; 3]>, f64) {
    let (ba, bb) = (bodies(shapes, a), bodies(shapes, b));
    let others: Vec<[DVec3; 3]> = bb
        .iter()
        .flat_map(|s| s.mesh.tris.iter().map(|t| t.p))
        .collect();
    let Some(region) = bb
        .iter()
        .filter_map(|s| s.mesh.bounds())
        .reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
    else {
        return (Vec::new(), 0.0);
    };
    let mut out = Vec::new();
    let mut area = 0.0;
    for s in &ba {
        for t in &s.mesh.tris {
            let m = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
            // Too far from the other part's box to be in the band.
            if box_gap((m, m), region) > max {
                continue;
            }
            let d = others
                .iter()
                .map(|o| kangal_kernel::triangle::closest_on_triangle(m, *o).distance(m))
                .fold(f64::INFINITY, f64::min);
            if d >= min && d <= max {
                area += (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length() / 2.0;
                out.push(t.p);
            }
        }
    }
    (out, area)
}

/// The text of a conflict's value as the result list shows it, with its
/// accuracy when it is not exact: `-2.35 ± 0.04`; of a pair not decided how
/// far apart it is at most, when that is known: `≤ 0.02`.
pub fn value_text(c: &Conflict) -> String {
    let number = |v: f64| crate::command::number_text(v, crate::command::READING_DECIMALS);
    let value = match c.kind {
        Kind::Contact => "0".to_owned(),
        // How near the two are is known, not what they do.
        Kind::Unknown => {
            let near = c.accuracy.map(|near| (near * 100.0).ceil() / 100.0);
            return near.map_or_else(|| "?".to_owned(), |near| format!("≤ {}", number(near)));
        }
        _ => number(c.value),
    };
    value + &accuracy_text(c.accuracy)
}

/// What a list says after a length that is off by up to `accuracy`:
/// ` ± 0.04`, up to the next hundredth; nothing after an exact one.
pub fn accuracy_text(accuracy: Option<f64>) -> String {
    let decimals = crate::command::READING_DECIMALS;
    accuracy.map_or_else(String::new, |off| {
        let off = (off * 100.0).ceil() / 100.0;
        format!(" ± {}", crate::command::number_text(off, decimals))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_make_their_pairs_once_each() {
        let all = [1, 2, 3, 4];
        assert_eq!(
            pairs(&all, Scope::BetweenAll, &[], &[]),
            [(1, 2), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4)]
        );
        assert_eq!(pairs(&all, Scope::InsideOne, &[2, 3], &[]), [(2, 3)]);
        assert_eq!(
            pairs(&all, Scope::AgainstAll, &[1], &[]),
            [(1, 2), (1, 3), (1, 4)]
        );
        assert_eq!(
            pairs(&all, Scope::BetweenTwo, &[1, 2], &[2, 3]),
            [(1, 2), (1, 3), (2, 3)]
        );
    }
}
