// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is done and bought for a part, for each way of making it.

use super::{Blank, Charge, Estimate, Item};
use crate::machining::{Machine, Machined};
use crate::moulding::Moulded;
use crate::part::Part;
use crate::printing::Printed;
use crate::sheet::Work;
use crate::shop::{Limit, MouldLimits, Moulding, PrintLimits, Printing, Shop, Stuff};
use kangal_kernel::sheet::SheetPart;

/// mm³ of a material of `density` kg/m³, in kg.
fn mass(volume: f64, density: f64) -> f64 {
    volume * 1e-9 * density
}

/// The price of an hour on `machine`.
pub fn mill_rate(machine: Machine) -> Limit {
    match machine {
        Machine::Tilting => Limit::MillRateTilt,
        _ => Limit::MillRate,
    }
}

/// Machining from a block, or from round stock on a lathe.
pub fn machining(
    part: &Part,
    shop: &Shop,
    machine: Machine,
    stuff: Stuff,
    density: f64,
    made: &Machined,
) -> Estimate {
    let mut out = Estimate::new(shop);
    let get = |l: Limit| shop.get(l);
    let extra = 2.0 * get(Limit::StockExtra);
    let volume = part.mesh.volume().abs();
    let [_, rough, price] = stuff.limits();
    let mill = mill_rate(machine);
    let (size, stock) = match &made.turned {
        Some(t) => {
            let (d, long) = (t.diameter + extra, t.length + extra);
            ([long, d, d], 0.25 * std::f64::consts::PI * d * d * long)
        }
        None => {
            let size = part.hi - part.lo + glam::DVec3::splat(extra);
            (size.to_array(), size.element_product())
        }
    };
    let blank = Blank {
        size,
        ..Blank::loose(mass(stock, density))
    };
    let charge = Charge::Stuff(blank, price);
    out.add(Item::Material, charge, &[Limit::StockExtra]);

    // What is turned off lies outside the turned faces, about; of the rest
    // the mill takes what the part lacks of its box.
    let chips = (stock - volume).max(0.0) / 1000.0;
    let area = |want: bool| -> f64 {
        let of = |i: usize| made.turned.as_ref().is_some_and(|t| t.reached[i]) == want;
        let spots = part.spots.iter().enumerate().filter(|(i, _)| of(*i));
        spots.map(|(_, s)| s.area).sum::<f64>() / 100.0
    };
    let (turned, milled) = (area(true), area(false));
    let share = turned / (turned + milled).max(f64::MIN_POSITIVE);
    if share > 0.0 {
        let minutes = chips * share / get(Limit::TurnRough) + turned / get(Limit::FinishRate);
        let from = [Limit::TurnRough, Limit::FinishRate];
        out.timed(Item::Turning, minutes, Charge::Each(Limit::TurnRate), &from);
    }
    let minutes = chips * (1.0 - share) / get(rough);
    out.timed(Item::Roughing, minutes, Charge::Each(mill), &[rough]);
    let holes: f64 = made.holes.iter().map(|h| h.depth()).sum();
    let in_holes: f64 = made
        .holes
        .iter()
        .map(|h| std::f64::consts::PI * h.diameter * h.depth() / 100.0)
        .sum();
    let minutes = (milled - in_holes).max(0.0) / get(Limit::FinishRate);
    out.timed(
        Item::Finishing,
        minutes,
        Charge::Each(mill),
        &[Limit::FinishRate],
    );
    if holes > 0.0 {
        let minutes = holes / get(Limit::DrillFeed);
        out.timed(
            Item::Drilling,
            minutes,
            Charge::Each(mill),
            &[Limit::DrillFeed],
        );
    }
    let setups = made.setups().max(1) as f64;
    let minutes = setups * get(Limit::LoadTime);
    out.timed(
        Item::Loading,
        minutes,
        Charge::Each(mill),
        &[Limit::LoadTime],
    );
    let minutes = setups * get(Limit::SetupTime);
    out.timed(
        Item::Setup,
        minutes,
        Charge::Batch(mill),
        &[Limit::SetupTime],
    );
    out
}

/// Printing one piece at a time.
pub fn printing(part: &Part, shop: &Shop, kind: Printing, made: &Printed) -> Estimate {
    let mut out = Estimate::new(shop);
    let v = PrintLimits::of(shop, kind);
    let at = PrintLimits::limits(kind);
    let [speed, rise, rate] = [at[10], at[11], at[12]];
    let [price, density, support, setup] = [at[13], at[14], at[15], at[16]];
    let volume = part.mesh.volume().abs() + v.support * made.way.hanging.below;
    let charge = Charge::Stuff(Blank::loose(mass(volume, v.density)), price);
    out.add(Item::Material, charge, &[density, support]);
    let minutes = 60.0 * made.way.hours;
    out.timed(
        Item::Printing,
        minutes,
        Charge::Each(rate),
        &[speed, rise, support],
    );
    out.timed(Item::Setup, v.setup, Charge::Each(rate), &[setup]);
    out
}

/// Cutting the flat pattern and bending it.
pub fn sheet(shop: &Shop, sheet: &SheetPart, work: &Work, density: f64) -> Estimate {
    let mut out = Estimate::new(shop);
    let get = |l: Limit| shop.get(l);
    let t = sheet.params.thickness;
    // The box of the flat pattern, or of the walls when there is none.
    let blank = work.blank.unwrap_or_else(|| {
        let area = |w: &kangal_kernel::sheet::Wall| w.region.outer.exact_area().abs();
        glam::DVec2::splat(sheet.walls.iter().map(area).sum::<f64>().sqrt())
    });
    let nest = get(Limit::SheetNest) / 100.0;
    let blank = Blank {
        size: [blank.x, blank.y, t],
        sheet: true,
        weight: mass(blank.x * blank.y * t / nest, density),
        nest,
    };
    let charge = Charge::Stuff(blank, Limit::SheetPrice);
    out.add(Item::Material, charge, &[Limit::SheetNest]);
    let minutes =
        work.cut / get(Limit::SheetCut) + work.outlines as f64 * get(Limit::SheetPierce) / 60.0;
    let from = [Limit::SheetCut, Limit::SheetPierce];
    let charge = Charge::Each(Limit::SheetCutRate);
    out.timed(Item::Cutting, minutes, charge, &from);
    let rate = Limit::SheetBendRate;
    let minutes = work.bends as f64 * get(Limit::SheetBend) / 60.0;
    out.timed(
        Item::Bending,
        minutes,
        Charge::Each(rate),
        &[Limit::SheetBend],
    );
    let minutes = get(Limit::SheetSetup);
    out.timed(
        Item::Setup,
        minutes,
        Charge::Batch(rate),
        &[Limit::SheetSetup],
    );
    out
}

/// One cavity; the mould is paid by the pieces.
pub fn moulding(
    part: &Part,
    shop: &Shop,
    kind: Moulding,
    density: f64,
    made: &Moulded,
) -> Estimate {
    let mut out = Estimate::new(shop);
    let v = MouldLimits::of(shop, kind);
    let at = MouldLimits::limits(kind);
    let [cooling, handling, tool, slide] = [at[7], at[9], at[10], at[11]];
    let [rate, price] = [at[12], at[13]];
    let volume = part.mesh.volume().abs();
    let blank = Blank::loose(mass(volume, density));
    out.add(Item::Material, Charge::Stuff(blank, price), &[]);
    // The thickest place cools last.
    let thick = made
        .findings
        .iter()
        .filter(|f| f.rule == crate::Rule::ThickSpot);
    let wall = thick
        .map(|f| f.value)
        .fold(made.wall.unwrap_or(0.0), f64::max);
    let minutes = (v.cooling * wall * wall + v.handling) / 60.0;
    out.timed(
        Item::Cycle,
        minutes,
        Charge::Each(rate),
        &[cooling, handling],
    );
    let mould = vec![(1.0, tool), (made.slides(part) as f64, slide)];
    out.add(Item::Tool, Charge::Once(mould), &[]);
    out
}

/// The force that keeps a mould shut, N.
pub fn clamping(shop: &Shop, kind: Moulding, made: &Moulded) -> f64 {
    MouldLimits::of(shop, kind).pressure * made.release.projected
}
