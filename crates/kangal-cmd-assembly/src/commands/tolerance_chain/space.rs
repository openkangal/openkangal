// SPDX-License-Identifier: AGPL-3.0-or-later
//! The chain the constraints of the product make (docs/design/tolerance-chain.md, "In
//! space"): the sizes the workspace tried, the values of the constraints and the errors
//! of the faces, with what each does to the gap.

use super::sizes::{deviations_text, Row};
use crate::asm_chain::{self, Asked, Changed, FaceError, Refused, SpaceChain, Way, What};
use crate::asm_constraint::ElementRef;
use crate::asm_doubled;
use crate::asm_flexible::AsBuilt;
use crate::chain_bridge::Found;
use crate::command::Cx;
use crate::i18n::{tr, Lang};
use crate::params::ParamKind;
use crate::product::Product;
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_handcalc::chain::{Made, Size};

/// A size with less than this part of the whole is not worth a row.
const LITTLE: f64 = 1e-3;
/// How far a constraint's value is changed when it has no tolerance yet, mm or rad.
const TRIED: [f64; 2] = [1e-2, 1e-4];

/// What the dialog asks for beside the two faces.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Wish {
    /// Half the tolerance of lengths without one, mm.
    pub general: Option<f64>,
    /// How wide the zone of form and lean of the flat faces is, mm.
    pub zone: Option<f64>,
}

/// A chain that was found.
pub(super) struct Space {
    pub chain: SpaceChain,
    /// How many sizes it has, those without a row too.
    pub sizes: usize,
    /// What the person has to know of it.
    pub notes: Vec<String>,
}

/// A size before it is a row.
struct Candidate {
    name: String,
    quantity: Q,
    nominal: f64,
    upper: f64,
    lower: f64,
    class: String,
    changed: Changed,
}

/// The elements a chain between `from` and `to` can go through: the two and those of
/// the constraints that place the components.
pub(super) fn elements(cx: &Cx, from: &ElementRef, to: &ElementRef) -> Vec<ElementRef> {
    let mut out = vec![from.clone(), to.clone()];
    let Some(p) = cx.doc.product() else {
        return out;
    };
    let mut add = |e: &ElementRef| {
        if !out.contains(e) {
            out.push(e.clone());
        }
    };
    for k in &p.constraints {
        if k.active && !p.rests(k) && k.owner == cx.constraints.active {
            k.elements.iter().for_each(&mut add);
        }
    }
    // Inside a flexible sub-product its own constraints place its components.
    for (holder, document) in &cx.constraints.inner {
        if !p.is_flexible(*holder) {
            continue;
        }
        for k in document.constraints.iter().filter(|k| k.active) {
            for e in &k.elements {
                let mut path = vec![e.component];
                path.extend(&e.path);
                add(&ElementRef {
                    component: *holder,
                    path,
                    name: e.name.clone(),
                });
            }
        }
    }
    out
}

fn instance(p: &Product, c: crate::product::ComponentId) -> String {
    let own = p.component(c).or_else(|| {
        let (holder, _) = crate::asm_flexible::inner_of(c)?;
        p.component(holder)
    });
    own.map_or(String::new(), |c| c.instance.clone())
}

/// The chain of the gap and its rows, those that matter; or in words why there is
/// none. `way`: the way across the gap, `None` for an angle.
pub(super) fn find(
    cx: &Cx,
    [from, to]: [&ElementRef; 2],
    way: Option<DVec3>,
    found: &Found,
    wish: &Wish,
    f: &NumberFormat,
    lang: Lang,
) -> Result<(Space, Vec<Row>), String> {
    let none = || tr(lang, "err_asm_not_product").to_owned();
    let p = cx.doc.product().ok_or_else(none)?;
    let built = AsBuilt::of(cx).ok_or_else(none)?;
    let asked = Asked {
        product: p,
        built,
        owner: cx.constraints.active,
        from,
        to,
        way,
    };
    let mut notes = found.left.clone();
    let mut all = from_parts(found);
    all.extend(from_constraints(&asked, wish));
    if let Some(zone) = wish.zone {
        all.extend(from_faces(&asked, zone, lang));
    }
    // A size that turns a constraint into another one is left out, the rest stays.
    let chain = loop {
        let changed: Vec<Changed> = all.iter().map(|c| c.changed.clone()).collect();
        match SpaceChain::new(&asked, &changed) {
            Ok(chain) => break chain,
            Err(Refused::Other(i)) if i < all.len() => {
                let gone = all.remove(i);
                notes.push(tr(lang, "chain_other_kind").replacen("{}", &gone.name, 1));
            }
            Err(why) => return Err(refusal(p, why, lang)),
        }
    };
    notes.extend(held_twice(p, &built, lang));
    let inside = |e: &ElementRef| !e.path.is_empty() && !p.is_flexible(e.component);
    if elements(cx, from, to).iter().any(inside) {
        notes.push(tr(lang, "chain_rigid_inside").to_owned());
    }
    let reach = |c: &Candidate, s: f64| s.abs() * (c.upper - c.lower) / 2.0;
    let whole: f64 = all
        .iter()
        .zip(chain.slopes())
        .map(|(c, s)| reach(c, *s))
        .sum();
    let mut rows = Vec::new();
    let mut small = 0;
    for (i, (c, s)) in all.iter().zip(chain.slopes()).enumerate() {
        let counts = match c.upper > c.lower {
            true => reach(c, *s) > LITTLE * whole,
            // The value of a constraint waits for its tolerance.
            false => s.abs() > 1e-6,
        };
        if !counts {
            small += usize::from(c.upper > c.lower && s.abs() > 1e-9);
            continue;
        }
        let tolerance = match c.class.is_empty() {
            true => deviations_text(c.upper, c.lower, c.quantity, f),
            false => c.class.clone(),
        };
        rows.push(Row {
            name: c.name.clone(),
            size: Size {
                nominal: c.nominal,
                upper: c.upper,
                lower: c.lower,
                effect: *s,
                measured: true,
                made: Made::Usual,
            },
            quantity: c.quantity,
            tolerance,
            found: Some(i),
            proposed: None,
        });
    }
    if small > 0 {
        notes.push(tr(lang, "chain_small").replacen("{}", &small.to_string(), 1));
    }
    if rows.is_empty() {
        return Err(tr(lang, "chain_no_sizes").to_owned());
    }
    let sizes = all.len();
    Ok((
        Space {
            chain,
            sizes,
            notes,
        },
        rows,
    ))
}

fn from_parts(found: &Found) -> Vec<Candidate> {
    let one = |s: &crate::chain_bridge::PartSize| Candidate {
        name: s.name.clone(),
        quantity: s.kind.quantity(),
        nominal: s.nominal,
        upper: s.upper,
        lower: s.lower,
        class: s.class.clone(),
        changed: Changed {
            step: s.step,
            what: What::Elements(s.elements.clone()),
        },
    };
    found.sizes.iter().map(one).collect()
}

/// The distances and angles typed into the constraints.
fn from_constraints(asked: &Asked, wish: &Wish) -> Vec<Candidate> {
    let p = asked.product;
    let own = p.constraints.iter();
    let own = own.filter(|k| k.active && k.owner == asked.owner && !p.rests(k));
    let one = |k: &crate::asm_constraint::Constraint| {
        // Between limits the value is free.
        let (_, kind, nominal) = k.param().filter(|_| k.limits.is_none())?;
        let angle = kind == ParamKind::Angle;
        let half = wish.general.filter(|_| !angle).unwrap_or(0.0);
        Some(Candidate {
            name: k.name.clone(),
            quantity: kind.quantity(),
            nominal,
            upper: half,
            lower: -half,
            class: String::new(),
            changed: Changed {
                step: half.max(TRIED[usize::from(angle)]),
                what: What::Value(k.id),
            },
        })
    };
    own.filter_map(one).collect()
}

/// The errors of form and lean of the faces the constraints hold.
fn from_faces(asked: &Asked, zone: f64, lang: Lang) -> Vec<Candidate> {
    let one = |e: FaceError| {
        let k = asked.product.constraint(e.constraint);
        let key = match e.way {
            Way::Shift => "chain_face_shift",
            Way::Lean(0) => "chain_face_lean",
            Way::Lean(_) => "chain_face_lean_across",
        };
        let part = instance(asked.product, e.element.component);
        let name = tr(lang, key).replacen("{}", &part, 1);
        Candidate {
            name: name.replacen("{}", k.map_or("", |k| &k.name), 1),
            quantity: match e.way {
                Way::Shift => Q::Length,
                Way::Lean(_) => Q::Angle,
            },
            nominal: 0.0,
            upper: e.half,
            lower: -e.half,
            class: String::new(),
            changed: e.changed,
        }
    };
    asm_chain::errors(asked, zone)
        .into_iter()
        .map(one)
        .collect()
}

/// With other sizes two constraints that hold the same contradict each other: which
/// they are, and which counts.
fn held_twice(p: &Product, built: &AsBuilt, lang: Lang) -> Option<String> {
    let doubled = asm_doubled::of_constraints(p, built);
    if doubled.is_empty() {
        return None;
    }
    let spare = doubled.spare.iter().map(|(id, _)| id);
    let name = |id: &u64| p.constraint(*id).map(|k| k.name.clone());
    let names: Vec<String> = spare.chain(&doubled.partly).filter_map(name).collect();
    Some(tr(lang, "chain_held_twice").replacen("{}", &names.join(", "), 1))
}

/// Why a gap has no chain, in words.
pub(super) fn refusal(p: &Product, why: Refused, lang: Lang) -> String {
    let key = match why {
        Refused::Free(c) => {
            return tr(lang, "chain_free").replacen("{}", &instance(p, c), 1);
        }
        Refused::Elements | Refused::Other(_) => "err_asm_pick_element",
        Refused::NotUpdated => "chain_not_updated",
        Refused::Flat => "chain_flat",
    };
    tr(lang, key).to_owned()
}
