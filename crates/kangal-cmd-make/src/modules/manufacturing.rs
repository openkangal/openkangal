// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `manufacturing`: the tab of the drawer Manufacturing
//! (docs/design/manufacturability.md).

use super::manufacturing_text::{RULES, TEXT, VALUES};
use crate::commands::way::Process;
use crate::commands::{
    check::Check, cost_over::CostOver, costing, mould_numbers::MouldNumbers, nesting::Nesting,
    overview::Overview, part_cost::PartCost, plate::Plate, saw_list::SawList, shop::ShopValues,
};
use crate::commands::{supports::Supports, way_up::WayUp};
use crate::registry::{Cmd, Factory, Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

const TAB: &str = "tab_manufacturing";
const CHECKS: &str = "tb_make_checks";
const COST: &str = "tb_make_cost";
const SHEETS: &str = "tb_make_sheets";
const PRINTING: &str = "tb_make_printing";
const SHOP: &str = "tb_make_shop";

pub fn register(r: &mut Registrar) {
    let made: [(&'static str, Factory); 15] = [
        ("make_check", |_| Box::new(Overview::default())),
        ("make_machining", |_| {
            Box::new(Check::new(Process::Machining))
        }),
        ("make_printing", |_| Box::new(Check::new(Process::Printing))),
        ("make_sheet", |_| Box::new(Check::new(Process::Sheet))),
        ("make_moulding", |_| Box::new(Check::new(Process::Moulding))),
        ("make_way_up", |_| Box::new(WayUp::default())),
        ("make_supports", |_| Box::new(Supports::default())),
        ("make_shop", |_| Box::new(ShopValues::default())),
        ("make_cost", |_| Box::new(PartCost::default())),
        ("make_cost_over", |_| Box::new(CostOver::default())),
        ("make_tube", |_| Box::new(Check::new(Process::Tube))),
        ("make_nest", |_| Box::new(Nesting::default())),
        ("make_saw_list", |_| Box::new(SawList::default())),
        ("make_plate", |_| Box::new(Plate::default())),
        ("make_mould_numbers", |_| Box::new(MouldNumbers::default())),
    ];
    for (n, (id, make)) in made.into_iter().enumerate() {
        r.command(Cmd::new(id).on(PD).create(make).order(1500 + n as u32));
    }
    const ITEMS: [&str; 7] = [
        "make_check",
        "make_machining",
        "make_printing",
        "make_sheet",
        "make_moulding",
        "make_tube",
        "make_mould_numbers",
    ];
    // After every other tab of the workbench.
    r.group(Group {
        name: CHECKS,
        place: Place::Ribbon(PD, TAB),
        order: 900,
        // A group shows four large buttons at most.
        large: &[
            "make_check",
            "make_machining",
            "make_printing",
            "make_sheet",
        ],
        small: &["make_moulding", "make_tube", "make_mould_numbers"],
    });
    for (n, id) in ITEMS.into_iter().enumerate() {
        r.item(CHECKS, 10 * (n as u32 + 1), id);
    }
    const PRINT: &[&str] = &["make_way_up", "make_supports", "make_plate"];
    r.group(Group {
        name: PRINTING,
        place: Place::Ribbon(PD, TAB),
        order: 905,
        large: PRINT,
        small: &[],
    });
    for (n, id) in PRINT.iter().enumerate() {
        r.item(PRINTING, 10 * (n as u32 + 1), *id);
    }
    r.group(Group {
        name: SHEETS,
        place: Place::Ribbon(PD, TAB),
        order: 904,
        large: &[
            "make_nest",
            "make_bend_table",
            "make_sheet_files",
            "make_saw_list",
        ],
        small: &[],
    });
    r.item(SHEETS, 10, "make_nest");
    super::sheet_order::register(r, SHEETS);
    r.item(SHEETS, 90, "make_saw_list");
    super::tool_paths::register(r, TAB);
    r.group(Group {
        name: COST,
        place: Place::Ribbon(PD, TAB),
        order: 905,
        large: &["make_cost", "make_cost_over"],
        small: &[],
    });
    r.item(COST, 10, "make_cost");
    r.item(COST, 20, "make_cost_over");
    r.part_costs(costing::work_out);
    r.group(Group {
        name: SHOP,
        place: Place::Ribbon(PD, TAB),
        order: 910,
        large: &["make_shop"],
        small: &[],
    });
    r.item(SHOP, 10, "make_shop");
    r.settings(crate::settings::ROWS);
    r.help(crate::help::manufacturing::ENTRIES);
    r.help(crate::help::supporting::ENTRIES);
    r.help(crate::help::plate::ENTRIES);
    r.help(crate::help::nesting::ENTRIES);
    r.help(crate::help::saw_list::ENTRIES);
    r.help(crate::help::mould_numbers::ENTRIES);
    r.icons(super::supporting::ICONS);
    r.icons(super::plate::ICONS);
    r.icons(super::nesting::ICONS);
    r.icons(super::saw_list::ICONS);
    r.icons(super::mould_numbers::ICONS);
    for texts in [
        TEXT,
        RULES,
        VALUES,
        super::shop_tables::TEXT,
        super::supporting::TEXT,
        super::plate::TEXT,
        super::nesting::TEXT,
        super::saw_list::TEXT,
        super::mould_numbers::TEXT,
    ] {
        r.strings(texts);
    }
}
