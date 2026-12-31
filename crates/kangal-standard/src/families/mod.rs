// SPDX-License-Identifier: AGPL-3.0-or-later
//! The families, one file for those that share a table: the numbers first,
//! then what is made of them.

mod ball_bearings;
mod bearing_load;
mod bearing_shape;
mod bearing_tables;
mod blind_rivets;
mod cells;
mod disc_springs;
mod eye_bolts;
mod gears;
mod grommets;
mod hexagon_screws;
mod inserts;
mod keys;
mod lengths;
mod nuts;
mod o_rings;
mod pins;
mod profile_tables;
mod profiles;
mod pull_springs;
mod ring_tables;
mod rings;
mod rivet_nuts;
mod roller_bearings;
mod rolling;
mod sealing_rings;
mod set_screws;
mod shaft_seals;
mod shank;
mod six_lobe;
mod sleeves;
mod socket_screws;
mod split_pins;
mod spring_pins;
mod springs;
mod stand_offs;
mod stock;
mod studs;
mod tapped;
mod thrust_bearings;
mod turning_springs;
mod washers;

pub use profiles::{section, sections};

use crate::family::Family;

pub static ALL: &[&dyn Family] = &[
    &hexagon_screws::FULL_THREAD,
    &hexagon_screws::SHANK,
    &socket_screws::CAP,
    &socket_screws::LOW_CAP,
    &socket_screws::COUNTERSUNK,
    &socket_screws::BUTTON,
    &six_lobe::PAN,
    &eye_bolts::EYE_BOLT,
    &set_screws::FLAT,
    &set_screws::CUP,
    &studs::STUD,
    &nuts::REGULAR,
    &nuts::THIN,
    &nuts::LOCKING,
    &nuts::COUPLING,
    &washers::PLAIN,
    &washers::LARGE,
    &washers::SPRING,
    &stand_offs::FEMALE,
    &stand_offs::MALE,
    &sleeves::SLEEVE,
    &blind_rivets::BLIND_RIVET,
    &rivet_nuts::RIVET_NUT,
    &inserts::HEAT_SET,
    &pins::PARALLEL,
    &pins::TAPER,
    &spring_pins::SPRING_PIN,
    &split_pins::SPLIT_PIN,
    &rings::SHAFT_RING,
    &rings::BORE_RING,
    &keys::PARALLEL_KEY,
    &keys::DISC_KEY,
    &o_rings::O_RING,
    &shaft_seals::SHAFT_SEAL,
    &sealing_rings::SEALING_RING,
    &grommets::GROMMET,
    &ball_bearings::DEEP_GROOVE,
    &ball_bearings::ANGULAR,
    &roller_bearings::CYLINDRICAL_ROLLER,
    &roller_bearings::TAPERED_ROLLER,
    &roller_bearings::NEEDLE_CUP,
    &thrust_bearings::THRUST_BALL,
    &profiles::PROFILES[0],
    &profiles::PROFILES[1],
    &profiles::PROFILES[2],
    &profiles::PROFILES[3],
    &profiles::PROFILES[4],
    &profiles::PROFILES[5],
    &profiles::PROFILES[6],
    &profiles::PROFILES[7],
    &profiles::PROFILES[8],
    &profiles::PROFILES[9],
    &profiles::PROFILES[10],
    &profiles::PROFILES[11],
    &profiles::PROFILES[12],
    &profiles::PROFILES[13],
    &profiles::PROFILES[14],
    &springs::COMPRESSION,
    &pull_springs::EXTENSION,
    &turning_springs::TORSION,
    &disc_springs::DISC,
    &cells::ROUND_CELL,
    &gears::SPUR_GEAR,
    &gears::TOOTHED_PULLEY,
];
