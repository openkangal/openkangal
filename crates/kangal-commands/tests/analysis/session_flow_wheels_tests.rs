// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bladed Disc and the new ways of Moved Part and Flow Zone in the window
//! (docs/design/flow-case.md, docs/design/flow-structure.md).

use crate::analysis::{Filled, FlowZone, Load, Settings, BLADED_DISC, MOVED_PART};

fn asked(s: &Settings) -> Vec<&'static str> {
    s.asked().map(|(s, _)| s.id).collect()
}

/// Only what the choice of what moves a part needs is asked for.
#[test]
fn a_moved_part_asks_for_what_belongs_to_it() {
    let usual = Filled::usual(&MOVED_PART).settings;
    assert_eq!(asked(&usual), ["how", "along", "course", "shuts"]);
    let pushed = usual.with("course", 3.0).unwrap();
    let all = asked(&pushed);
    for id in ["weighed", "down", "spring", "damping", "stops"] {
        assert!(all.contains(&id), "{id}: {all:?}");
    }
    for id in ["mass", "loose", "low", "spring_turn", "way", "rate"] {
        assert!(!all.contains(&id), "{id}: {all:?}");
    }
    let sprung = pushed.with("spring", 2.0).unwrap();
    let held = sprung.with("stops", 1.0).unwrap();
    let all = asked(&held);
    assert!(all.contains(&"loose") && all.contains(&"high") && all.contains(&"bounce"));
    // One that is free in all ways has neither spring nor stops.
    let free = held.with("how", 2.0).unwrap();
    assert_eq!(asked(&free), ["how", "course", "weighed", "down", "shuts"]);
    let turning = usual.with("how", 1.0).unwrap().with("course", 2.0).unwrap();
    let all = asked(&turning);
    assert!(all.contains(&"rate") && all.contains(&"blades") && !all.contains(&"speed"));
}

/// Its table takes blades from the hub to the tip and nothing else.
#[test]
fn a_bladed_disc_takes_the_table_of_a_blade() {
    let disc = Load::Form(Filled::usual(&BLADED_DISC));
    assert!(disc.is_zone());
    let blade = vec![vec![20.0, 12.0, 40.0], vec![100.0, 8.0, 12.0]];
    assert!(disc.takes_rows(&blade));
    let backwards: Vec<_> = blade.iter().rev().cloned().collect();
    assert!(!disc.takes_rows(&backwards) && !disc.takes_rows(&blade[..1]));
    assert!(!disc.takes_rows(&[vec![0.0, 12.0, 40.0], vec![100.0, 8.0, 12.0]]));
}

/// What a file did not know is written only once it is not as usual, so stored results of
/// such a file stay up to date.
#[test]
fn new_settings_are_written_when_they_are_used() {
    let usual = Filled::usual(&MOVED_PART);
    let text = serde_json::to_string(&Load::Form(usual)).unwrap();
    assert!(
        !text.contains("shuts") && !text.contains("spring"),
        "{text}"
    );
    let shuts = Load::Form(usual.with("shuts", 1.0).unwrap());
    let text = serde_json::to_string(&shuts).unwrap();
    assert!(text.contains("shuts") && !text.contains("bounce"), "{text}");
    assert_eq!(serde_json::from_str::<Load>(&text).unwrap(), shuts);
}

/// A file that says only how fast a zone turns opens as ever, and is written the same.
#[test]
fn a_zone_of_an_older_file_has_one_position() {
    let old = r#"{"Rotor":{"turns":600.0}}"#;
    let zone: FlowZone = serde_json::from_str(old).unwrap();
    let FlowZone::Rotor {
        positions, blades, ..
    } = zone
    else {
        panic!("{zone:?}");
    };
    assert_eq!((positions, blades), (1, 1));
    assert_eq!(serde_json::to_string(&zone).unwrap(), old);
}
