// SPDX-License-Identifier: AGPL-3.0-or-later
//! Works out the costings of a part (docs/design/cost.md, "In the part"):
//! after every update of its shape, those whose body, prices or parameters
//! changed. What did not change is not worked out again, so a file opens with
//! the costs it was saved with.

use super::judge::{judge, Ask, Known};
use super::way::{Way, BOUGHT};
use super::{subject, words};
use crate::artisan::engine::hash::Fnv;
use crate::command::Cx;
use crate::doc::{Document, FeatureId};
use crate::params::costing::{Costing, Outcome, TOTAL};
use kangal_make::cost::{Estimate, Share};
use kangal_make::{Limit, Part, Shop};

/// The shop a costing rests on.
pub fn shop_of(costing: &Costing) -> Shop {
    Shop::from_text(&costing.shop.to_string()).unwrap_or_default()
}

/// The same with the price of the body's own material and what parameters of
/// the part give, and the text keys of values whose parameter gives none.
pub fn asked(doc: &Document, costing: &Costing, material: &str) -> (Shop, Vec<String>) {
    let mut shop = shop_of(costing).for_material(material);
    let mut lacks = Vec::new();
    for (key, from) in &costing.links {
        let Some(limit) = Limit::ALL.iter().find(|l| l.about().key == key) else {
            continue;
        };
        let given = doc.known_value(from).ok();
        let taken = given.is_some_and(|v| shop.set(*limit, v.0).is_ok());
        if !taken {
            shop.forget(*limit);
            if !limit.is_price() {
                lacks.push(format!("mk_{key}"));
            }
        }
    }
    (shop, lacks)
}

/// What is done and bought for `body`; else the text key of why that cannot
/// be said.
pub fn estimate(
    cx: &Cx,
    body: FeatureId,
    way: &str,
    coated: bool,
    shop: &Shop,
) -> Result<Estimate, &'static str> {
    if way == BOUGHT {
        let shape = cx.build.shape(body).ok_or("err_make_no_solid")?;
        let part = Part::new(&shape.solid, &shape.mesh, &shape.index);
        let mut out = Estimate::bought(shop);
        out.finish(&part.ok_or("err_make_no_solid")?, shop, coated);
        return Ok(out);
    }
    let way = Way::of_key(way).ok_or("err_make_way")?;
    let ask = Ask {
        coated,
        ..Ask::usual(cx, body, way, shop)
    };
    judge(cx, body, &ask, shop).map(|j| j.estimate)
}

/// Changes with all that the cost follows from: the shape, the material and
/// the values it rests on.
fn stamp(cx: &Cx, costing: &Costing, shop: &Shop, lacks: &[String]) -> String {
    let mut h = Fnv::new();
    h.str(&costing.way);
    h.str(if costing.coated { "coated" } else { "" });
    h.str(&shop.to_text());
    lacks.iter().for_each(|l| h.str(l));
    let (_, density, _) = subject::stuff(cx, costing.body);
    h.str(&format!("{density:.6e}"));
    // Threads and fits do not change the shape. A costing without any keeps
    // the stamp it always had.
    let known = Known::of(cx, costing.body, shop);
    if known.fine != Default::default() {
        h.str(&format!("{:?}", known.fine));
    }
    let material = cx.doc.state.materials.of_body(costing.body);
    h.str(&format!("{:?}", material.map(|m| m.family)));
    if let Some(shape) = cx.build.shape(costing.body) {
        let solid = &shape.solid;
        // Five digits: the mesh may differ a little from one version of the
        // program to the next, the corners do not.
        let (volume, area) = (shape.mesh.volume(), shape.mesh.area());
        h.str(&format!("{} {volume:.4e} {area:.4e}", solid.faces.len()));
        for v in &solid.vertices {
            h.str(&format!("{:.4} {:.4} {:.4}", v.x, v.y, v.z));
        }
    }
    format!("{:016x}", h.finish())
}

fn outcome(cx: &Cx, costing: &Costing, shop: &Shop, lacks: Vec<String>) -> Outcome {
    let mut out = Outcome {
        currency: shop.currency.clone(),
        ..Outcome::default()
    };
    if !lacks.is_empty() {
        out.missing = lacks;
        return out;
    }
    let e = match estimate(cx, costing.body, &costing.way, costing.coated, shop) {
        Ok(e) => e,
        Err(why) => {
            out.missing = vec![why.to_owned()];
            return out;
        }
    };
    let priced = e.priced(shop);
    out.results.insert(TOTAL.to_owned(), priced.total());
    for share in Share::ALL {
        let own = priced.share(share);
        out.results.insert(share.key().to_owned(), own);
    }
    let lacking = priced.missing.iter();
    out.missing = lacking.map(|(l, why)| words::lack(*l, why)).collect();
    out
}

/// Works out what changed; true when a value did.
pub fn work_out(cx: &mut Cx) -> bool {
    let mut changed = false;
    for costing in cx.doc.costs().to_vec() {
        let material = subject::material(cx, costing.body);
        let (shop, lacks) = asked(&cx.doc, &costing, &material);
        let stamp = stamp(cx, &costing, &shop, &lacks);
        if stamp == costing.stamp {
            continue;
        }
        let found = outcome(cx, &costing, &shop, lacks);
        // Half looked at is no cost: the next update goes on with it.
        if kangal_kernel::interrupt::stopped() {
            break;
        }
        changed |= cx.doc.keep_cost(costing.id, Outcome { stamp, ..found });
    }
    changed
}
