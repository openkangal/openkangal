// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body judged for one way of making it: the findings by name, a rough
//! time and cost, and what the view shows of it.

use super::proposal::{proposal, Proposal};
use super::way::Way;
use super::{fine, kept_bends, subject};
use crate::build::Shape;
use crate::command::{Cx, Shaded};
use crate::doc::FeatureId;
use crate::naming::{SubName, SubRef};
use glam::DVec3;
use kangal_make::cost::{self, Estimate, Fine};
use kangal_make::machining::{Hold, Setup};
use kangal_make::printing::Way as WayUp;
use kangal_make::sheet::press::Course;
use kangal_make::sheet::{Basis, Bent, Metal};
use kangal_make::shop::{PrintLimits, Stuff};
use kangal_make::tube::{self, NoTube};
use kangal_make::{machining, moulding, printing, sheet, Finding, Limit, Part, Shop, Weight};
use std::sync::Arc;

/// Red: it cannot be made; orange: at a price.
pub const CANNOT: [u8; 3] = [214, 58, 47];
pub const COSTLY: [u8; 3] = [236, 152, 32];

/// What is asked of a body.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub way: Way,
    pub stuff: Stuff,
    /// kg/m³
    pub density: f64,
    /// Up in the printer; `None`: the best way.
    pub up: Option<DVec3>,
    /// The way a mould opens; `None`: the best one.
    pub pull: Option<DVec3>,
    /// A tube is read from its other end.
    pub back: bool,
    /// All of its skin gets a coat.
    pub coated: bool,
    pub known: Known,
    /// What holds the part on the mill.
    pub hold: Hold,
}

/// What the document knows of a body beside its shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Known {
    /// Threads and close holes.
    pub fine: Fine,
    pub metal: Metal,
    /// Young's modulus and Poisson's ratio of its material.
    pub elastic: Option<[f64; 2]>,
}

impl Known {
    pub fn of(cx: &Cx, body: FeatureId, shop: &Shop) -> Known {
        Known {
            fine: fine::fine(cx, body, shop),
            metal: subject::metal(cx, body),
            elastic: subject::elastic(cx, body),
        }
    }
}

impl Ask {
    /// `body` in its own material, standing and opened the best way.
    pub fn usual(cx: &Cx, body: FeatureId, way: Way, shop: &Shop) -> Ask {
        let (stuff, density, _) = subject::stuff(cx, body);
        Ask {
            way,
            stuff,
            density,
            up: None,
            pull: None,
            back: false,
            coated: false,
            known: Known::of(cx, body, shop),
            hold: Hold::default(),
        }
    }
}

/// A finding, its places and its change by name.
#[derive(Clone, Debug)]
pub struct Found {
    pub finding: Finding,
    pub items: Vec<SubName>,
    pub change: Option<Proposal>,
}

/// What is known besides the findings.
#[derive(Clone, Debug)]
pub enum Facts {
    Machined {
        setups: usize,
        turned: bool,
        holes: usize,
        /// Those on the mill, where what holds them was looked at.
        clampings: Vec<Setup>,
        /// No fewer do.
        least: Option<usize>,
    },
    /// Sawn off a bar, a tube or a profile.
    Sawn { length: f64, holes: usize },
    Printed {
        height: f64,
        /// Under overhangs, mm³.
        support: f64,
        bed: f64,
    },
    Folded {
        work: sheet::Work,
        bends: Vec<Bent>,
        /// The order the press can make them in.
        course: Course,
        /// The punches of the shop by their names.
        punches: Vec<String>,
        /// What the least bend radius rests on.
        basis: Basis,
        /// Who decided how long each bend is laid flat.
        factors: Vec<crate::sheet_metal::SmBendK>,
    },
    Moulded {
        wall: Option<f64>,
        slides: usize,
        /// The force that keeps it shut, N.
        clamping: f64,
    },
    Bent {
        diameter: f64,
        wall: Option<f64>,
        length: f64,
        /// Faces that belong to something else.
        others: usize,
        table: tube::Table,
        bends: Vec<tube::Bent>,
        points: Vec<Option<DVec3>>,
    },
}

/// A point, a direction and the number of a clamping.
pub type Arrow = (DVec3, DVec3, Option<usize>);

pub struct Judged {
    pub found: Vec<Found>,
    pub estimate: Estimate,
    pub facts: Facts,
    /// Where the clampings, the printer's up, the mould's halves or the start
    /// of a tube are.
    pub arrows: Vec<Arrow>,
    /// The parting line.
    pub parting: Vec<[DVec3; 2]>,
    /// The ways up in a printer, the best first.
    pub ups: Vec<WayUp>,
    pub shaded: Arc<Vec<Shaded>>,
}

/// `Err`: the text key of why the body cannot be judged so.
pub fn judge(cx: &Cx, body: FeatureId, ask: &Ask, shop: &Shop) -> Result<Judged, &'static str> {
    let shape = cx.build.shape(body).ok_or("err_make_no_solid")?;
    let part = Part::new(&shape.solid, &shape.mesh, &shape.index).ok_or("err_make_no_solid")?;
    let mut arrows = Vec::new();
    let (mut parting, mut ups) = (Vec::new(), Vec::new());
    let (findings, mut estimate, facts) = match ask.way {
        Way::Milled(machine) => milled(&part, ask, shop, machine, &mut arrows),
        Way::Printed(kind) => {
            ups = printing::ways(&part, &PrintLimits::of(shop, kind));
            let best = ups.first().map(|w| w.up);
            let up = ask.up.or(best).unwrap_or(DVec3::Z);
            let made = printing::check(&part, shop, kind, up, best);
            let cost = cost::printing(&part, shop, kind, &made);
            arrows.push(arrow(&part, up, None));
            let hanging = &made.way.hanging;
            let facts = Facts::Printed {
                height: hanging.height,
                support: hanging.below,
                bed: hanging.bed,
            };
            (made.findings, cost, facts)
        }
        Way::Folded => {
            let own = crate::sheet_metal::body_sheet(&cx.doc, &cx.build, body);
            let own = own.ok_or("err_make_no_sheet")?;
            let factors = crate::sheet_metal::bend_factors(&cx.doc, &own);
            let sheet = own.part;
            let chosen = kept_bends::chosen(cx, body, &sheet);
            let metal = &ask.known.metal;
            let made = sheet::check_with(&sheet, &shape.solid, shop, metal, chosen.as_deref());
            let mut cost = cost::sheet(shop, &sheet, &made.work, ask.density);
            let mut findings = made.findings;
            // What other tools did to the sheet and its record does not know.
            let left = crate::sheet_metal::not_in_flat(&cx.doc, &cx.build, body);
            if !left.is_empty() {
                let own = |f: &usize| {
                    let name = shape.faces.get(*f);
                    name.is_some_and(|n| left.contains(&n.feature))
                };
                let faces = (0..shape.solid.faces.len()).filter(own).collect();
                findings.push(sheet::left_out(&shape.solid, faces));
                findings = kangal_make::finding::sorted(findings);
                let name = |id: &FeatureId| cx.doc.feature(*id).map(|f| f.name.clone());
                cost.without = left.iter().filter_map(name).collect();
            }
            let facts = Facts::Folded {
                work: made.work,
                bends: made.bends,
                course: made.course,
                punches: shop.punches().into_iter().map(|p| p.id).collect(),
                basis: made.basis,
                factors,
            };
            (findings, cost, facts)
        }
        Way::Moulded(kind) => {
            let pull = ask.pull.unwrap_or_else(|| moulding::best(&part));
            let made = moulding::check(&part, shop, kind, pull);
            let cost = cost::moulding(&part, shop, kind, ask.density, &made);
            arrows.push(arrow(&part, pull, None));
            parting = made.parting.iter().flat_map(|e| edge(shape, *e)).collect();
            let facts = Facts::Moulded {
                wall: made.wall,
                slides: made.slides(&part),
                clamping: cost::clamping(shop, kind, &made),
            };
            (made.findings, cost, facts)
        }
        Way::Bent => bent(&part, ask, shop, &mut arrows)?,
    };
    if !matches!(ask.way, Way::Milled(_)) {
        estimate.fine(ask.known.fine, shop, Limit::HandRate);
    }
    estimate.finish(&part, shop, ask.coated);
    let shaded = Arc::new(shaded(shape, &findings));
    let found = findings.into_iter().map(|finding| {
        let place = &finding.place;
        let faces = place.faces.iter().map(|f| shape.name_of(SubRef::Face(*f)));
        let edges = place.edges.iter().map(|e| shape.edge_name(*e));
        Found {
            items: faces.chain(edges).collect(),
            change: (finding.change.as_ref()).and_then(|c| proposal(&cx.doc, shape, c)),
            finding,
        }
    });
    Ok(Judged {
        found: found.collect(),
        estimate,
        facts,
        arrows,
        parting,
        ups,
        shaded,
    })
}

type Made = (Vec<Finding>, Estimate, Facts);

/// Milled out of a block or turned; or sawn off a bar, and only its holes
/// made.
fn milled(
    part: &Part,
    ask: &Ask,
    shop: &Shop,
    machine: machining::Machine,
    arrows: &mut Vec<Arrow>,
) -> Made {
    // Of a material that was not applied nothing is known.
    let asked = machining::Asked {
        machine,
        stuff: ask.stuff,
        elastic: ask.known.elastic,
        hold: ask.hold.clone(),
    };
    let made = machining::check_as(part, shop, &asked);
    let rate = cost::mill_rate(machine);
    if let Some(bar) = cost::bar(part, shop, &made) {
        let mut cost = bar.estimate(shop, ask.stuff, ask.density, &made, rate);
        cost.fine(ask.known.fine, shop, rate);
        let facts = Facts::Sawn {
            length: bar.length,
            holes: bar.holes.len(),
        };
        // Its sides come with the bar.
        let holes = bar.holes.iter().flat_map(|h| &made.holes[*h].faces);
        let drilled: Vec<usize> = holes.copied().collect();
        let mut findings = made.findings;
        findings.retain(|f| f.place.faces.iter().any(|f| drilled.contains(f)));
        return (findings, cost, facts);
    }
    let mut cost = cost::machining(part, shop, machine, ask.stuff, ask.density, &made);
    cost.fine(ask.known.fine, shop, rate);
    let first = 1 + usize::from(made.turned.is_some());
    for (n, s) in made.plan.setups.iter().enumerate() {
        arrows.push(arrow(part, s.up, Some(first + n)));
    }
    if let Some(t) = &made.turned {
        arrows.push(arrow(part, t.axis, Some(1)));
    }
    let facts = Facts::Machined {
        setups: made.setups(),
        turned: made.turned.is_some(),
        holes: made.holes.len(),
        clampings: match ask.hold.kinds.is_empty() {
            true => Vec::new(),
            false => made.plan.setups.clone(),
        },
        least: made.plan.least.map(|n| n + first - 1),
    };
    (made.findings, cost, facts)
}

/// Bent from a straight tube.
fn bent(
    part: &Part,
    ask: &Ask,
    shop: &Shop,
    arrows: &mut Vec<Arrow>,
) -> Result<Made, &'static str> {
    let tube = tube::read(part).map_err(|why| match why {
        NoTube::Other => "err_make_no_tube",
        NoTube::Closed => "err_make_tube_closed",
        NoTube::FreeBend => "err_make_tube_bend",
    })?;
    let tube = if ask.back { tube.back() } else { tube };
    let made = tube::check(&tube, shop);
    let cost = cost::tube(shop, &tube, ask.density);
    let (at, way) = tube.start();
    let long = 2.0 * tube.diameter;
    arrows.push((at - way * long, way * long, None));
    let facts = Facts::Bent {
        diameter: tube.diameter,
        wall: tube.wall,
        length: tube.length(),
        others: tube.others,
        table: made.table,
        bends: made.bends,
        points: made.points,
    };
    Ok((made.findings, cost, facts))
}

/// An arrow that stands beside the part and points along `d`.
fn arrow(part: &Part, d: DVec3, number: Option<usize>) -> Arrow {
    let half = 0.5 * (part.hi - part.lo);
    let middle = 0.5 * (part.hi + part.lo);
    let reach = half.dot(d.abs());
    (middle + d * reach, d * (0.3 * part.size()), number)
}

/// An edge as a run of short lines.
fn edge(shape: &Shape, e: usize) -> Vec<[DVec3; 2]> {
    const PIECES: usize = 16;
    let e = &shape.solid.edges[e];
    let at = |k: usize| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / PIECES as f64);
    (0..PIECES).map(|k| [at(k), at(k + 1)]).collect()
}

/// The faces with findings in the colour of the worst on them.
fn shaded(shape: &Shape, findings: &[Finding]) -> Vec<Shaded> {
    let mut worst: Vec<Option<Weight>> = vec![None; shape.solid.faces.len()];
    for f in findings {
        for face in &f.place.faces {
            worst[*face] = worst[*face].max(Some(f.weight));
        }
    }
    let colour = |face: usize| match worst.get(face).copied().flatten()? {
        Weight::Cannot => Some(CANNOT),
        Weight::Costly => Some(COSTLY),
        Weight::Note => None,
    };
    let all = shape.mesh.tris.iter();
    all.filter_map(|t| Some((t.p, [colour(t.face as usize)?; 3])))
        .collect()
}
