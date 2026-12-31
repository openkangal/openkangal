// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of plies over zones, and the one of the borders at which plies
//! end: their cells, what is typed into them, and what speaks against a border.

use super::plies;
use crate::command::{Cell, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::layup::{BorderRow, Ending, Layup};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_layup::zones::Ends;

const ORDERS: [(Ending, &str); 3] = [
    (Ending::Inner, "cmp_ends_inner"),
    (Ending::Outer, "cmp_ends_outer"),
    (Ending::Alternating, "cmp_ends_alternating"),
];
const TOGETHER: [&str; 2] = ["cmp_ends_two", "cmp_ends_single"];

/// Length over height a step should have across the load and along it.
const SLOPES: [f64; 2] = [10.0, 20.0];
/// Plies that may end in one place.
const IN_ONE_PLACE: usize = 2;
const THERE: &str = "1";

pub fn table(data: &Layup, lang: Lang) -> Sheet {
    let heads = ["cmp_col_ply", "cmp_col_material", "cmp_col_angle"];
    let heads = heads.iter().map(|k| tr(lang, k).to_owned());
    let names = || data.materials.iter().map(|m| m.name.clone());
    let row = |r: &crate::layup::TableRow| {
        let material = data.materials.get(r.material);
        let mut cells = vec![
            Cell::typed(r.name.clone(), true),
            Cell::chosen(material.map_or("", |m| &m.name), names(), true),
            Cell::typed(r.angle.to_string(), true),
        ];
        cells.extend(data.zones.iter().enumerate().map(|(n, z)| {
            let shown = if r.zones.contains(&n) { THERE } else { "" };
            match z.strip {
                Some(_) => Cell::text(""),
                None => Cell::chosen(shown, [THERE, ""], true),
            }
        }));
        SheetRow::of(cells)
    };
    Sheet {
        columns: heads
            .chain(data.zones.iter().map(|z| z.name.clone()))
            .collect(),
        rows: data.table.iter().map(row).collect(),
    }
}

pub fn set_table(
    data: &mut Layup,
    (row, column): (usize, usize),
    text: &str,
) -> Result<(), &'static str> {
    let others = data.table.iter().enumerate();
    let others: Vec<String> = others
        .filter(|o| o.0 != row)
        .map(|o| o.1.name.clone())
        .collect();
    let zones = data.zones.len();
    let ply = data.table.get_mut(row).ok_or("err_cmp_cell")?;
    match column {
        0 => ply.name = plies::name(text, others.into_iter())?,
        1 => {
            let found = data.materials.iter().position(|m| m.name == text.trim());
            ply.material = found.ok_or("err_cmp_cell")?;
        }
        2 => ply.angle = plies::angle(text)?,
        z if z - 3 < zones => {
            let z = z - 3;
            ply.zones.retain(|own| *own != z);
            match text.trim() {
                "" | "0" => {}
                "1" | "x" | "X" => {
                    ply.zones.push(z);
                    ply.zones.sort_unstable();
                }
                _ => return Err("err_cmp_cell"),
            }
        }
        _ => return Err("err_cmp_cell"),
    }
    Ok(())
}

/// The borders where something ends, and those with rules of their own.
pub fn pairs(data: &Layup, ends: &[Ends]) -> Vec<[usize; 2]> {
    let met = ends.iter().map(|e| BorderRow::of([e.thick, e.thin], 0.0));
    let mut out: Vec<[usize; 2]> = met.map(|r| r.zones).collect();
    out.extend(data.borders.iter().map(|b| b.zones));
    out.sort_unstable();
    out.dedup();
    out
}

/// What speaks against the steps at a border.
fn remarks(e: &Ends, lang: Lang) -> Vec<String> {
    let mut out = Vec::new();
    let mut say = |key: &str| out.push(tr(lang, key).to_owned());
    match e.slope() {
        Some(s) if s < SLOPES[0] - 1e-6 => say("cmp_ends_steep_both"),
        Some(s) if s < SLOPES[1] - 1e-6 => say("cmp_ends_steep"),
        _ => {}
    }
    if e.most() > IN_ONE_PLACE {
        say("cmp_ends_many");
    }
    if e.outermost {
        say("cmp_ends_outermost");
    }
    if e.too_narrow {
        say("cmp_ends_narrow");
    }
    out
}

pub fn borders(data: &Layup, ends: &[Ends], f: &NumberFormat, lang: Lang) -> Sheet {
    let heads = [
        "cmp_col_between",
        "cmp_col_first_end",
        "cmp_col_in_one_place",
        "cmp_col_slope",
        "cmp_col_lengths",
        "cmp_col_ends_at",
        "cmp_col_remark",
    ];
    let name = |z: usize| data.zones.get(z).map_or("", |z| z.name.as_str());
    let row = |pair: [usize; 2]| {
        let own = data.border(pair[0], pair[1]);
        let order = ORDERS.iter().find(|o| o.0 == own.order).map_or("", |o| o.1);
        let here = |e: &&Ends| pair.contains(&e.thick) && pair.contains(&e.thin);
        let here: Vec<&Ends> = ends.iter().filter(here).collect();
        let at = here.iter().flat_map(|e| &e.ends);
        let at: Vec<String> = at.map(|e| f.result_number(Q::Length, e.at)).collect();
        let said: Vec<String> = here.iter().flat_map(|e| remarks(e, lang)).collect();
        SheetRow::of(vec![
            Cell::text(format!("{} / {}", name(pair[0]), name(pair[1]))),
            Cell::chosen(tr(lang, order), ORDERS.map(|o| tr(lang, o.1)), true),
            Cell::chosen(
                tr(lang, TOGETHER[usize::from(own.single)]),
                TOGETHER.map(|k| tr(lang, k)),
                true,
            ),
            Cell::typed(own.slope.to_string(), own.lengths.is_empty()),
            Cell::typed(plies::written(&own.lengths), true),
            Cell::text(at.join("; ")),
            Cell::text(said.join("; ")),
        ])
    };
    Sheet {
        columns: heads.iter().map(|k| tr(lang, k).to_owned()).collect(),
        rows: pairs(data, ends).into_iter().map(row).collect(),
    }
}

pub fn set_border(
    data: &mut Layup,
    ends: &[Ends],
    (row, column): (usize, usize),
    text: &str,
    lang: Lang,
) -> Result<(), &'static str> {
    let pair = pairs(data, ends).get(row).copied().ok_or("err_cmp_cell")?;
    let mut own = data.border(pair[0], pair[1]);
    let text = text.trim();
    match column {
        1 => {
            let found = ORDERS.iter().find(|o| tr(lang, o.1) == text);
            own.order = found.ok_or("err_cmp_cell")?.0;
        }
        2 => {
            let found = TOGETHER.iter().position(|k| tr(lang, k) == text);
            own.single = found.ok_or("err_cmp_cell")? == 1;
        }
        3 => {
            let read = text.replace(',', ".").parse::<f64>().ok();
            let sound = read.filter(|v| *v >= 0.0 && v.is_finite());
            own.slope = sound.ok_or("err_layup_slope")?;
        }
        4 => {
            let read = plies::angles(text)?;
            if read.iter().any(|l| *l < 0.0) {
                return Err("err_layup_distances");
            }
            own.lengths = read;
        }
        _ => return Err("err_cmp_cell"),
    }
    data.set_border(own);
    Ok(())
}
