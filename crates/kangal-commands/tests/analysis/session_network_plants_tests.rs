// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Network with a fluid that boils, and with a cylinder behind its valve
//! (docs/design/network-boiling-oil.md).

use crate::analysis::FormCell;
use crate::network_tests::{add, cell, near, network, network_for, values, Set::*};

/// Wet steam of 1 MPa, 0.98 of it vapour, through a valve to 0.1 MPa: its heat content of
/// 2736.8 kJ/kg stays, and it leaves dry with 130.06 °C.
#[test]
fn wet_steam_dries_in_a_valve() {
    let mut ws = network(0, 3);
    let from = [
        ("f_ana_net_point", Count(1)),
        ("f_ana_net_pressure", Number(1.0)),
        ("f_ana_net_told_by", Choice(1)),
        ("f_ana_net_vapour", Number(0.98)),
    ];
    add(&mut ws, "ana_net_open_end", &from, None);
    let to = [
        ("f_ana_net_point", Count(2)),
        ("f_ana_net_pressure", Number(0.1)),
    ];
    add(&mut ws, "ana_net_open_end", &to, None);
    let valve = [("f_ana_net_from", Count(1)), ("f_ana_net_to", Count(2))];
    add(&mut ws, "ana_net_valve", &valve, None);
    let v = values(&mut ws);
    let rows = &v.tables["boiling"];
    assert_eq!(rows.len(), 2, "{rows:?}");
    let last = |k: usize| match &rows[1][k] {
        FormCell::Number(n) => *n,
        other => panic!("{other:?}"),
    };
    near(last(1), 1.0, 1e-9);
    near(last(2) + last(3), 403.207, 1e-4);
    near(last(4), 2736.83, 1e-4);
}

/// 140 bar over a valve with edges of 10 mm² push a rod of 50/30 mm out against 4 kN:
/// 0.459 m/s by hand.
#[test]
fn a_cylinder_runs_out() {
    let mut ws = network_for(2, 2, Some(0.4));
    for (point, pressure) in [(1, 14.101_325), (2, 0.101_325)] {
        let rows = [
            ("f_ana_net_point", Count(point)),
            ("f_ana_net_pressure", Number(pressure)),
        ];
        add(&mut ws, "ana_net_open_end", &rows, None);
    }
    add(
        &mut ws,
        "ana_net_four_way",
        &[("f_ana_net_edge_kv", Number(0.311_1))],
        None,
    );
    let cylinder = [
        ("f_ana_net_pushes_out", Count(3)),
        ("f_ana_net_pushes_in", Count(4)),
        ("f_ana_net_rod_load", Number(4000.0)),
    ];
    add(&mut ws, "ana_net_cylinder", &cylinder, None);
    let v = values(&mut ws);
    near(cell(&v, "rods", "Cylinder", 2), 459.3, 0.03);
}
