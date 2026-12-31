// SPDX-License-Identifier: AGPL-3.0-or-later
//! A program followed, against places and depths worked out by hand.

use super::*;
use crate::moves::{Coolant, Cycle, Return};
use crate::words::{write, Control};

/// 100 x 60 x 20, the zero on the top at a corner.
const RAW: Block = Block {
    lo: DVec3::new(0.0, 0.0, -20.0),
    hi: DVec3::new(100.0, 60.0, 0.0),
};
const CUTTER: Held = Held {
    radius: 5.0,
    tip: 0.0,
    out: 30.0,
    holder: 20.0,
    high: 50.0,
};

fn tool(number: u32, name: &str) -> Move {
    Move::Tool {
        number,
        name: name.into(),
        turns: 3000.0,
        coolant: Coolant::Flood,
    }
}

fn line(x: f64, y: f64, z: f64) -> Move {
    Move::Line {
        to: DVec3::new(x, y, z),
        feed: 200.0,
    }
}

fn rapid(x: f64, y: f64, z: f64) -> Move {
    Move::Rapid(DVec3::new(x, y, z))
}

/// A slot along X at y 30, 4 deep, from one side to the other.
fn slot(deep: f64) -> Vec<Move> {
    vec![
        tool(3, "Cutter 10.000"),
        rapid(-10.0, 30.0, 20.0),
        rapid(-10.0, 30.0, 2.0),
        line(-10.0, 30.0, -deep),
        line(110.0, 30.0, -deep),
        rapid(110.0, 30.0, 20.0),
    ]
}

fn program(moves: &[Move]) -> String {
    write(moves, "Block", &Control::default()).unwrap()
}

fn run(moves: &[Move], machine: &Machine) -> Followed {
    let own = read(&program(moves)).unwrap();
    follow(&own, machine, &|_| Some(CUTTER)).unwrap()
}

fn on_table() -> Machine {
    Machine {
        table: Some(-20.0),
        raw: Some(RAW),
        ..Machine::default()
    }
}

#[test]
fn a_program_gives_the_way_it_was_written_from() {
    let mut meant = slot(4.0);
    meant.push(tool(7, "Drill 8.000, 118"));
    meant.push(rapid(50.0, 10.0, 20.0));
    meant.push(Move::Hole {
        cycle: Cycle::Peck(5.0),
        at: DVec2::new(50.0, 10.0),
        from: 2.0,
        bottom: -12.0,
        back: Return::High,
        feed: 100.0,
    });
    let text = program(&meant);
    let own = read(&text).unwrap();
    let names = [(3, "Cutter 10.000"), (7, "Drill 8.000, 118")];
    assert_eq!(own.tools, names.map(|(n, t)| (n, t.to_owned())));
    let found: Vec<Move> = own.steps.iter().map(|s| s.by.clone()).collect();
    assert_eq!(crate::reader::differs(&meant, &found, 3e-4), None);
    // Each with the line it stands in.
    let down = own.steps.iter().find(|s| s.by == line(-10.0, 30.0, -4.0));
    let told = text.lines().nth(down.unwrap().line - 1).unwrap();
    assert!(told.contains("Z-4"), "{told}");
}

#[test]
fn a_slot_takes_its_volume_and_meets_nothing() {
    let found = run(&slot(4.0), &on_table());
    assert_eq!(found.clashes, []);
    // 100 x 10 x 4, to one cell at each side.
    let removed = found.removed.unwrap();
    assert!((removed - 4000.0).abs() < 4.0 * 100.0 * 1.3, "{removed}");
    let around = found.around.unwrap();
    // Places between two ends are rounded in the last digit.
    assert!((around.lo.x + 10.0).abs() < 1e-9 && (around.hi.x - 110.0).abs() < 1e-9);
    assert!((around.lo.z + 4.0).abs() < 1e-9);
}

#[test]
fn a_clamp_in_the_way_is_told_with_its_line_and_depth() {
    let clamp = Block {
        lo: DVec3::new(90.0, 33.0, -5.0),
        hi: DVec3::new(120.0, 50.0, 10.0),
    };
    let machine = Machine {
        clamps: vec![clamp],
        ..on_table()
    };
    let found = run(&slot(4.0), &machine);
    let [c] = &found.clashes[..] else {
        panic!("{:?}", found.clashes);
    };
    // The cutter, 5 wide to the side, passes 3 beside it. Its holder is at
    // 26, above the clamp.
    assert!((c.what, c.holder, c.tool) == (What::Clamp(0), false, 3));
    assert!((c.deep - 2.0).abs() < 1e-9, "{}", c.deep);
    let text = program(&slot(4.0));
    assert!(text.lines().nth(c.line - 1).unwrap().contains("X110"));
    // Across the slot and lower than the tool is out: the holder too.
    let high = Block {
        hi: DVec3::new(120.0, 50.0, 28.0),
        ..clamp
    };
    let machine = Machine {
        clamps: vec![high],
        ..on_table()
    };
    let found = run(&slot(4.0), &machine);
    let holder = found.clashes.iter().find(|c| c.holder).unwrap();
    // From above 2 only: 28 less 26.
    assert!((holder.deep - 2.0).abs() < 1e-9, "{}", holder.deep);
}

#[test]
fn a_holder_that_comes_down_on_the_piece_is_told() {
    let deep = run(&slot(15.0), &on_table());
    assert_eq!(deep.clashes, []);
    let own = read(&program(&slot(15.0))).unwrap();
    let short = Held {
        out: 12.0,
        ..CUTTER
    };
    let found = follow(&own, &on_table(), &|_| Some(short)).unwrap();
    let [c] = &found.clashes[..] else {
        panic!("{:?}", found.clashes);
    };
    // The top of the piece is 15 over the tip, the holder 12.
    assert!(c.holder && c.what == What::Raw && (c.deep - 3.0).abs() < 1e-9);
}

#[test]
fn a_fast_way_through_the_piece_and_one_into_the_table() {
    let mut moves = slot(4.0);
    moves.extend([rapid(110.0, 30.0, -4.0), rapid(-10.0, 30.0, -4.0)]);
    // Back through its own slot nothing stands.
    assert_eq!(run(&moves, &on_table()).clashes, []);
    moves.push(rapid(-10.0, 45.0, -4.0));
    moves.push(rapid(110.0, 45.0, -4.0));
    let found = run(&moves, &on_table());
    let [c] = &found.clashes[..] else {
        panic!("{:?}", found.clashes);
    };
    assert!(c.what == What::Raw && !c.holder && (c.deep - 4.0).abs() < 1e-9);
    let found = run(&slot(21.0), &on_table());
    let table = found.clashes.iter().find(|c| c.what == What::Table);
    assert!((table.unwrap().deep - 1.0).abs() < 1e-9);
}

#[test]
fn the_axes_have_ends() {
    let machine = Machine {
        // The spindle stands 80 above the tip: from 76 to 100.
        reach: [Some([-5.0, 200.0]), None, Some([78.0, 150.0])],
        ..on_table()
    };
    let found = run(&slot(4.0), &machine);
    let of = |axis| {
        let is = |c: &&Clash| c.what == What::Reach(axis);
        found.clashes.iter().find(is).map(|c| c.deep)
    };
    assert!((of(0).unwrap() - 5.0).abs() < 1e-9);
    assert_eq!(of(1), None);
    assert!((of(2).unwrap() - 2.0).abs() < 1e-9);
}

#[test]
fn before_a_height_is_told_nothing_is_said_to_be_hit() {
    // The tool hangs at the height of the change: this way is no clash,
    // though the height told last was in the piece.
    let text = "T1 M6\nG0 X-10 Y30\nZ-4\nG1 X20 F100\nT2 M6\nG0 X50\nZ5\nG1 Z-2\n";
    let own = read(text).unwrap();
    let from: Vec<bool> = own.steps.iter().map(|s| s.from.is_some()).collect();
    assert_eq!(from, [true, false, true, true, true, false, true, true]);
    let found = follow(&own, &on_table(), &|_| Some(CUTTER)).unwrap();
    assert_eq!(found.clashes, []);
    assert_eq!(read("G1 X5 Y5 F100\n"), Err(Refused::Place(1)));
    // Lifted to the top of the machine: how high that is, it alone knows.
    let own = read("G0 X1 Y1 Z-4\nG53 G0 Z0\nG0 X9\nZ5\n").unwrap();
    let from: Vec<bool> = own.steps.iter().map(|s| s.from.is_some()).collect();
    assert_eq!(from, [true, false, true]);
    // What is in the spindle at the start is a tool too.
    let own = read("G0 X1 Y1 Z5\nT2 M6\nG0 Z4\n").unwrap();
    assert_eq!(own.tools.iter().map(|t| t.0).collect::<Vec<_>>(), [0, 2]);
}

#[test]
fn what_is_not_known_is_named_and_not_passed_over() {
    let text = "G21 G90\nT1 M6\nG41 D1\nG0 X1 Y1 Z5\nM98 P12\n";
    let Err(Refused::Unread(all)) = read(text) else {
        panic!("it knows them");
    };
    assert_eq!(all.iter().map(|u| u.line).collect::<Vec<_>>(), [3, 5]);
    let two = "T1 M6\nG54 G0 X1 Y1 Z5\nG55 G0 X2\n";
    assert_eq!(read(two), Err(Refused::Zeros(3)));
    let turns = "T1 M6\nG53 G0 Z0\nG0 A10 C20\nG0 X1 Y1 Z5\n";
    assert_eq!(read(turns), Err(Refused::Turns(3)));
    assert_eq!(read("(nothing)\nM30\n"), Err(Refused::Empty));
    let own = read(&program(&slot(4.0))).unwrap();
    let none = follow(&own, &Machine::default(), &|_| None);
    assert_eq!(none, Err(Refused::Tool(3)));
}
