// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a flow with cavitation gives. All values are means over the last fillings of the room.

use crate::Place;
use glam::DVec3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CavityFlow {
    /// By cell: m/s, Pa and the part of the volume that is vapour.
    pub velocity: Vec<DVec3>,
    pub pressure: Vec<f64>,
    pub vapour: Vec<f64>,
    /// By piece of the boundary, Pa.
    pub at_walls: Vec<f64>,
    pub shear: Vec<DVec3>,
    pub through: Vec<Through>,
    /// m³ of vapour in the room.
    pub volume: f64,
    pub history: Vec<CavityPoint>,
    /// The flow came to rest before its time was over.
    pub stands: bool,
    /// How far the flow swings about its mean at the end, as a part of it.
    pub swings: f64,
    pub steps: usize,
}

/// What passes a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Through {
    pub place: Place,
    /// Into the room, kg/s.
    pub mass: f64,
}

/// The flow at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CavityPoint {
    /// s
    pub time: f64,
    /// All that enters, kg/s.
    pub mass: f64,
    /// m³
    pub vapour: f64,
}
