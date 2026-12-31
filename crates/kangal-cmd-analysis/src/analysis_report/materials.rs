// SPDX-License-Identifier: AGPL-3.0-or-later
//! The materials of a study in its report: their numbers, where these come
//! from, and which are still to be checked.

use super::{note, row, table_block, Of, Report};
use crate::analysis::Study;
use crate::analysis_bodies::{is_structure, material_of_body, taking, Taking};
use crate::analysis_state::{mass, material};
use crate::material::Material;
use crate::result_tables::number_cell;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use kangal_matdata::{Material as Data, Property};
use kangal_report::{Block, Level};

/// The source of the first value of `p`, with what is remembered about it.
fn origin(data: &Data, p: Property) -> String {
    let Some(v) = data.values(p).into_iter().next() else {
        return String::new();
    };
    let said = [v.source.trim(), v.note.trim()];
    let said: Vec<&str> = said.into_iter().filter(|t| !t.is_empty()).collect();
    said.join(". ")
}

impl Report<'_> {
    pub(super) fn material(&self, of: &Of) -> Vec<Block> {
        let source = self.sources.source.as_ref();
        if is_structure(self.a) {
            return self.materials_of_bodies(of.study);
        }
        let Some(m) = source.and_then(|s| material(self.a, of.study, s)) else {
            return Vec::new();
        };
        let f = self.f;
        let data = m.full_data();
        let source_of = |p| origin(&data, p);
        let from = if self.a.material_of(of.study).is_some() {
            "ana_rep_material_own"
        } else {
            "ana_rep_material_part"
        };
        let mut rows = vec![
            row(self.t("ana_rep_material"), m.name.clone()).note(self.t(from)),
            row(
                self.t("ana_rep_young"),
                f.result(Q::Pressure, m.young_modulus),
            )
            .note(source_of(Property::Elasticity)),
            row(
                self.t("ana_rep_poisson"),
                f.result_number(Q::Real, m.poisson_ratio),
            ),
            row(self.t("ana_rep_density"), f.result(Q::Density, m.density))
                .note(source_of(Property::Density)),
        ];
        if m.yield_strength > 0.0 {
            let strength = f.result(Q::Pressure, m.yield_strength);
            let strength = row(self.t("ana_rep_yield_strength"), strength);
            rows.push(strength.note(source_of(Property::YieldStrength)));
        }
        if let Some(kg) = source.and_then(|s| mass(self.a, of.study, s)) {
            rows.push(row(self.t("ana_mass"), f.result(Q::Mass, kg)));
        }
        let mut out = vec![rows.into()];
        out.extend(self.to_check(&m));
        out
    }

    /// Which values of `m` nobody has compared with a source yet.
    fn to_check(&self, m: &Material) -> Option<Block> {
        let open = m.full_data().to_check();
        let open: Vec<&str> = open.into_iter().map(Property::label).collect();
        let said = |all: String| format!("{}: {}: {all}", m.name, self.t("ana_rep_to_check"));
        (!open.is_empty()).then(|| note(Level::Note, said(open.join(", "))))
    }

    /// A row for each body of several with its material, and what of them is
    /// to be checked.
    fn materials_of_bodies(&self, study: &Study) -> Vec<Block> {
        let Some(source) = self.sources.source.as_ref() else {
            return Vec::new();
        };
        let f = self.f;
        let line = |t: &Taking| {
            let mut row = vec![Cell::text(&t.entry.name)];
            let Some(m) = material_of_body(self.a, study, source, t.entry) else {
                row.extend((0..6).map(|_| Cell::text("-")));
                return row;
            };
            let kg = source.volume(t.solid.feature);
            let kg = kg.map(|v| v * m.density_per_mm3());
            row.extend([
                Cell::text(&m.name),
                Cell::of(f, Q::Pressure, m.young_modulus),
                Cell::of(f, Q::Real, m.poisson_ratio),
                Cell::of(f, Q::Density, m.density),
                number_cell(
                    f,
                    Q::Pressure,
                    (m.yield_strength > 0.0).then_some(m.yield_strength),
                ),
                number_cell(f, Q::Mass, kg),
            ]);
            row
        };
        let heads = [
            self.t("ana_col_body").to_owned(),
            self.t("ana_rep_material").to_owned(),
            head(self.t("ana_rep_young"), f, Q::Pressure),
            self.t("ana_rep_poisson").to_owned(),
            head(self.t("ana_rep_density"), f, Q::Density),
            head(self.t("ana_rep_yield_strength"), f, Q::Pressure),
            head(self.t("ana_mass"), f, Q::Mass),
        ];
        let table = Table {
            heads: heads.to_vec(),
            rows: taking(self.a, source).iter().map(line).collect(),
        };
        let mut out = vec![table_block(self.t("ana_sec_materials"), table)];
        let mut named: Vec<String> = Vec::new();
        for t in taking(self.a, source) {
            let m = material_of_body(self.a, study, source, t.entry);
            let Some(m) = m.filter(|m| !named.contains(&m.name)) else {
                continue;
            };
            out.extend(self.to_check(&m));
            named.push(m.name.clone());
        }
        out
    }
}
