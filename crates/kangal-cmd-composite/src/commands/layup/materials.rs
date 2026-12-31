// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of the ply materials: a row for each value, a column for each
//! material. It is also the table of the laminate calculator.

use crate::command::{Cell, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::material::Library;
use crate::units::{NumberFormat, Quantity as Q};
use kangal_composite::{Core, Kind, PlyMaterial, Strength};

/// The kinds and their words.
const KINDS: [(Kind, &str); 4] = [
    (Kind::OneDirection, "cmp_kind_one_direction"),
    (Kind::Fabric, "cmp_kind_fabric"),
    (Kind::Core, "cmp_kind_core"),
    (Kind::Even, "cmp_kind_even"),
];

/// kg/m³ of one kg/mm³.
const PER_CUBIC_METRE: f64 = 1e9;
/// Expansion is shown in millionths per kelvin.
const MILLIONTHS: f64 = 1e6;
/// Shrinking is shown in percent.
const PERCENT: f64 = 100.0;
/// A price is shown for one square metre, in mm².
const SQUARE_METRE: f64 = 1e6;
/// The temperature the values of the library are read at, K.
const ROOM: f64 = 293.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Name,
    Source,
    Kind,
    Thickness,
    E1,
    E2,
    Nu12,
    G12,
    G13,
    G23,
    Heat1,
    Heat2,
    Density,
    Pull1,
    Push1,
    Pull2,
    Push2,
    Shear12,
    Between1,
    Between2,
    Through,
    CellWidth,
    Width,
    Widths,
    Warned,
    Limit,
    Crack1,
    Crack2,
    Shrink1,
    Shrink2,
    Cost,
}

const ROWS: [(Row, &str, Q); 31] = [
    (Row::Name, "cmp_mat_name", Q::Real),
    (Row::Source, "cmp_mat_source", Q::Real),
    (Row::Kind, "cmp_mat_kind", Q::Real),
    (Row::Thickness, "cmp_mat_thickness", Q::Length),
    (Row::E1, "cmp_mat_e1", Q::Pressure),
    (Row::E2, "cmp_mat_e2", Q::Pressure),
    (Row::Nu12, "cmp_mat_nu12", Q::Real),
    (Row::G12, "cmp_mat_g12", Q::Pressure),
    (Row::G13, "cmp_mat_g13", Q::Pressure),
    (Row::G23, "cmp_mat_g23", Q::Pressure),
    (Row::Heat1, "cmp_mat_heat1", Q::Real),
    (Row::Heat2, "cmp_mat_heat2", Q::Real),
    (Row::Density, "cmp_mat_density", Q::Density),
    (Row::Pull1, "cmp_mat_pull1", Q::Pressure),
    (Row::Push1, "cmp_mat_push1", Q::Pressure),
    (Row::Pull2, "cmp_mat_pull2", Q::Pressure),
    (Row::Push2, "cmp_mat_push2", Q::Pressure),
    (Row::Shear12, "cmp_mat_shear12", Q::Pressure),
    (Row::Between1, "cmp_mat_between1", Q::Pressure),
    (Row::Between2, "cmp_mat_between2", Q::Pressure),
    (Row::Through, "cmp_mat_e3", Q::Pressure),
    (Row::CellWidth, "cmp_mat_cell", Q::Length),
    (Row::Width, "cmp_mat_width", Q::Length),
    (Row::Widths, "cmp_mat_widths", Q::Length),
    (Row::Warned, "cmp_mat_shear_warned", Q::Real),
    (Row::Limit, "cmp_mat_shear_limit", Q::Real),
    (Row::Crack1, "cmp_mat_crack1", Q::Real),
    (Row::Crack2, "cmp_mat_crack2", Q::Real),
    (Row::Shrink1, "cmp_mat_shrink1", Q::Real),
    (Row::Shrink2, "cmp_mat_shrink2", Q::Real),
    (Row::Cost, "cmp_mat_cost", Q::Real),
];

impl Row {
    /// A property of the material, whose source is named.
    fn is_property(self) -> bool {
        use Row::*;
        !matches!(
            self,
            Name | Source | Thickness | Width | Widths | Warned | Limit | CellWidth | Cost
        )
    }

    fn is_strength(self) -> bool {
        use Row::*;
        matches!(self, Pull1 | Push1 | Pull2 | Push2 | Shear12)
    }
}

/// A value of the strength.
fn strength(s: &mut Strength, row: Row) -> Option<&mut f64> {
    Some(match row {
        Row::Pull1 => &mut s.pull1,
        Row::Push1 => &mut s.push1,
        Row::Pull2 => &mut s.pull2,
        Row::Push2 => &mut s.push2,
        Row::Shear12 => &mut s.shear12,
        _ => return None,
    })
}

fn value(m: &PlyMaterial, row: Row) -> Option<f64> {
    Some(match row {
        Row::Name | Row::Kind | Row::Source | Row::Widths => return None,
        Row::Thickness => m.thickness,
        Row::E1 => m.lamina.e1,
        Row::E2 => m.lamina.e2,
        Row::Nu12 => m.lamina.nu12,
        Row::G12 => m.lamina.g12,
        Row::G13 => m.lamina.g13,
        Row::G23 => m.lamina.g23,
        Row::Heat1 => m.lamina.heat[0] * MILLIONTHS,
        Row::Heat2 => m.lamina.heat[1] * MILLIONTHS,
        Row::Density => m.density * PER_CUBIC_METRE,
        Row::Between1 => m.strength?.between?[0],
        Row::Between2 => m.strength?.between?[1],
        Row::Through => m.core?.e3,
        Row::CellWidth => m.core?.cell?,
        Row::Width => m.width?,
        Row::Warned => m.shear_limits[0],
        Row::Limit => m.shear_limits[1],
        Row::Crack1 => m.toughness?[0],
        Row::Crack2 => m.toughness?[1],
        Row::Shrink1 => m.lamina.shrink[0] * PERCENT,
        Row::Shrink2 => m.lamina.shrink[1] * PERCENT,
        Row::Cost => m.cost? * SQUARE_METRE,
        _ => *strength(&mut m.strength?, row)?,
    })
}

fn write(m: &mut PlyMaterial, row: Row, v: f64) {
    let l = &mut m.lamina;
    match row {
        Row::Name | Row::Kind | Row::Source | Row::Widths => {}
        Row::Thickness => m.thickness = v,
        Row::E1 => l.e1 = v,
        Row::E2 => l.e2 = v,
        Row::Nu12 => l.nu12 = v,
        Row::G12 => l.g12 = v,
        Row::G13 => l.g13 = v,
        Row::G23 => l.g23 = v,
        Row::Heat1 => l.heat[0] = v / MILLIONTHS,
        Row::Heat2 => l.heat[1] = v / MILLIONTHS,
        Row::Density => m.density = v / PER_CUBIC_METRE,
        // The other one is the same until it is typed.
        Row::Between1 | Row::Between2 => {
            if let Some(s) = &mut m.strength {
                s.between.get_or_insert([v; 2])[usize::from(row == Row::Between2)] = v;
            }
        }
        Row::Through => m.core.get_or_insert(Core { e3: v, cell: None }).e3 = v,
        Row::CellWidth => {
            if let Some(core) = &mut m.core {
                core.cell = (v > 0.0).then_some(v);
            }
        }
        Row::Width => m.width = (v > 0.0).then_some(v),
        Row::Warned => m.shear_limits[0] = v,
        Row::Limit => m.shear_limits[1] = v,
        // The other one is the same until it is typed.
        Row::Crack1 | Row::Crack2 => {
            m.toughness.get_or_insert([v; 2])[usize::from(row == Row::Crack2)] = v;
        }
        Row::Shrink1 => l.shrink[0] = v / PERCENT,
        Row::Shrink2 => l.shrink[1] = v / PERCENT,
        Row::Cost => m.cost = (v > 0.0).then_some(v / SQUARE_METRE),
        _ => {
            if let Some(own) = m.strength.as_mut().and_then(|s| strength(s, row)) {
                *own = v;
            }
        }
    }
}

/// Can the material have the value?
fn takes(m: &PlyMaterial, row: Row) -> bool {
    match row {
        Row::Between1 | Row::Between2 => m.strength.is_some(),
        Row::Through => m.kind == Kind::Core,
        Row::CellWidth => m.core.is_some(),
        Row::Crack1 | Row::Crack2 => m.kind == Kind::OneDirection,
        _ => true,
    }
}

fn kind_word(kind: Kind) -> &'static str {
    let found = KINDS.iter().find(|k| k.0 == kind);
    found.map_or("", |k| k.1)
}

pub fn sheet(materials: &[PlyMaterial], f: &NumberFormat, lang: Lang) -> Sheet {
    let cell = |m: &PlyMaterial, row: Row, q: Q| match row {
        Row::Name => Cell::typed(m.name.clone(), true),
        Row::Source => Cell::typed(m.source.clone(), true),
        Row::Widths => {
            let each: Vec<String> = m.more_widths.iter().map(|w| f.number(q, *w)).collect();
            Cell::typed(each.join("; "), true)
        }
        Row::Kind => Cell::chosen(
            tr(lang, kind_word(m.kind)),
            KINDS.map(|k| tr(lang, k.1)),
            true,
        ),
        _ => {
            let shown = value(m, row).map_or_else(String::new, |v| f.number(q, v));
            Cell::typed(shown, takes(m, row))
        }
    };
    let columns = (1..=materials.len()).map(|n| n.to_string());
    Sheet {
        columns: std::iter::once(tr(lang, "cmp_mat_value").to_owned())
            .chain(columns)
            .collect(),
        rows: ROWS
            .iter()
            .map(|(row, key, q)| {
                let name = Cell::text(crate::table::head(tr(lang, key), f, *q));
                let own = materials.iter().map(|m| cell(m, *row, *q));
                SheetRow::of(std::iter::once(name).chain(own).collect())
            })
            .collect(),
    }
}

/// All five strengths at once, `1500/1500/40/246/68`: a material without any
/// has none that could be typed alone.
fn all_strengths(text: &str, f: &NumberFormat) -> Option<Strength> {
    let read = |t: &str| f.parse_quantity_over(Q::Pressure, t.trim(), 0.0).ok();
    let values: Option<Vec<f64>> = text.split('/').map(read).collect();
    let [pull1, push1, pull2, push2, shear12] = values?[..] else {
        return None;
    };
    Some(Strength {
        pull1,
        push1,
        pull2,
        push2,
        shear12,
        between: None,
    })
}

/// A typed cell. A material that would not be possible stays as it was. Once a
/// property is changed the source says so.
pub fn set(
    materials: &mut [PlyMaterial],
    (row, column): (usize, usize),
    text: &str,
    f: &NumberFormat,
    lang: Lang,
) -> Result<(), &'static str> {
    let at = column.checked_sub(1);
    let old = at
        .and_then(|n| materials.get_mut(n))
        .ok_or("err_cmp_cell")?;
    let (row, _, q) = *ROWS.get(row).ok_or("err_cmp_cell")?;
    if !takes(old, row) {
        return Err("err_cmp_cell");
    }
    let mut new = old.clone();
    let text = text.trim();
    match row {
        Row::Name if text.is_empty() => return Err("err_cmp_name"),
        Row::Name => new.name = text.to_owned(),
        Row::Source => new.source = text.to_owned(),
        Row::Widths => {
            let each = text.split(';').map(str::trim).filter(|t| !t.is_empty());
            let read = each.map(|t| f.parse_quantity_over(q, t, 0.0));
            let all: Result<Vec<f64>, _> = read.collect();
            new.more_widths = all.map_err(|_| "err_cmp_number")?;
        }
        Row::Kind => {
            let kind = KINDS.iter().find(|k| tr(lang, k.1) == text);
            new.kind = kind.ok_or("err_cmp_cell")?.0;
        }
        // Without a value there is none.
        Row::Width | Row::CellWidth | Row::Cost if text.is_empty() => write(&mut new, row, 0.0),
        Row::Crack1 | Row::Crack2 if text.is_empty() => new.toughness = None,
        Row::Between1 | Row::Between2 if text.is_empty() => {
            if let Some(s) = &mut new.strength {
                s.between = None;
            }
        }
        _ if row.is_strength() && old.strength.is_none() => {
            new.strength = Some(all_strengths(text, f).ok_or("err_cmp_strengths")?);
        }
        _ => {
            let current = value(old, row).unwrap_or(0.0);
            let v = f.parse_quantity_over(q, text, current);
            write(&mut new, row, v.map_err(|_| "err_cmp_number")?);
        }
    }
    new.check().map_err(|_| "err_cmp_material")?;
    let changed = tr(lang, "cmp_source_changed");
    if row.is_property() && new != *old && !new.source.is_empty() && !new.source.ends_with(changed)
    {
        new.source = format!("{}. {changed}", new.source);
    }
    *old = new;
    Ok(())
}

/// The materials of the library with values along and across fibres.
pub fn of_library(library: &Library) -> Vec<String> {
    let layered = |m: &kangal_matdata::Material| {
        matches!(
            m.elasticity,
            Some(kangal_matdata::elastic::Elasticity::Orthotropic(_))
        )
    };
    let all = library.all().filter(|(_, m)| layered(m));
    all.map(|(_, m)| m.name.clone()).collect()
}

/// The layer `name` of the library as one more material; its number. The
/// library knows no thickness of a ply: a usual one is taken.
pub fn take(
    materials: &mut Vec<PlyMaterial>,
    library: &Library,
    name: &str,
) -> Result<usize, &'static str> {
    let found = library.all().find(|(_, m)| m.name == name);
    let (_, full) = found.ok_or("err_cmp_material")?;
    let of = |kind, thick| PlyMaterial::of(full, kind, thick, ROOM);
    let mut own = of(Kind::OneDirection, 0.125).map_err(|_| "err_cmp_material")?;
    if own.lamina.e2 > 0.5 * own.lamina.e1 {
        own = of(Kind::Fabric, 0.25).map_err(|_| "err_cmp_material")?;
    }
    materials.push(own);
    Ok(materials.len() - 1)
}
