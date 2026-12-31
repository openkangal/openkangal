// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of reference problems, one file each.
//!
//! A new problem is a file with `pub fn problem() -> Problem` and its line
//! in [`all`]; the tests, the runner and the table find it there.

mod balance;
mod ball_on_plane;
mod bar_on_wall;
mod bar_tension;
mod bar_wave;
mod bar_with_sine_temperature;
mod bars_in_contact;
mod bars_meeting;
mod beam_collapse;
mod bimetal_strip;
mod block_on_slope;
mod cantilever_end_moment;
mod cantilever_force;
mod cantilever_frequency;
mod cloth_on_sphere;
mod column_collapse;
mod cracks;
mod creeping_tube;
mod curved_beam_bending;
mod curved_cantilever;
mod cylinder_cone_sphere;
mod disc_missions;
mod dropped_ball;
mod elastica;
mod electric;
mod euler_column;
mod even_moment;
mod fin_in_air;
mod flow;
mod gas;
mod glued_lap;
mod hanging_bar;
mod hanging_strip;
mod heat;
mod held_bar_heated;
mod hinged_beam;
mod holed_plate_collapse;
mod layered_material;
mod magnetic;
mod motion;
mod network;
mod optimised_beam;
mod patch_test;
mod plastic_cylinder;
mod plate_with_convection;
mod plate_with_hole;
mod press_fit;
mod pressed_seat;
mod resonance;
mod ring_diameters;
mod rubber_block;
mod rubber_tube;
mod shells;
mod skew_panel;
mod sliding_bar_frequency;
mod sliding_rings;
mod soap_film;
mod sound;
mod sphere_pressure;
mod spinning_disc;
mod spinning_sector;
mod sudden_pull;
mod superposition;
mod thick_cylinder;
mod thick_plate;
mod torsion;
mod tube_wall_heat;
mod waves;

use crate::engine::{POISSON, YOUNG};
use crate::{Input, Problem};

/// Every problem; one that is still open would come last.
pub fn all() -> Vec<Problem> {
    let mut out = vec![
        patch_test::problem(),
        bar_tension::problem(),
        cantilever_force::problem(),
        cantilever_end_moment::problem(),
        torsion::problem(),
        curved_beam_bending::problem(),
        curved_cantilever::problem(),
        thick_cylinder::problem(),
        rubber_tube::problem(),
        skew_panel::problem(),
        sphere_pressure::problem(),
        plate_with_hole::problem(),
        thick_plate::problem(),
        superposition::problem(),
        balance::problem(),
        hanging_bar::problem(),
        spinning_disc::problem(),
        held_bar_heated::problem(),
        bimetal_strip::problem(),
        press_fit::problem(),
        ball_on_plane::problem(),
        block_on_slope::problem(),
        cantilever_frequency::problem(),
        sliding_bar_frequency::problem(),
        euler_column::problem(),
        resonance::problem(),
        spinning_sector::problem(),
        ring_diameters::problem(),
        sudden_pull::problem(),
        bar_wave::problem(),
        bars_meeting::problem(),
        bar_on_wall::problem(),
        dropped_ball::problem(),
        plastic_cylinder::problem(),
        beam_collapse::problem(),
        holed_plate_collapse::problem(),
        elastica::problem(),
        even_moment::problem(),
        column_collapse::problem(),
        creeping_tube::problem(),
        pressed_seat::problem(),
        rubber_block::problem(),
        tube_wall_heat::problem(),
        plate_with_convection::problem(),
        fin_in_air::problem(),
        cylinder_cone_sphere::problem(),
        bar_with_sine_temperature::problem(),
        bars_in_contact::problem(),
        disc_missions::problem(),
        layered_material::problem(),
        optimised_beam::problem(),
        soap_film::problem(),
        hanging_strip::problem(),
        hinged_beam::problem(),
        sliding_rings::problem(),
        glued_lap::problem(),
        cloth_on_sphere::problem(),
    ];
    out.extend(heat::problems());
    out.extend(flow::problems());
    out.extend(electric::problems());
    out.extend(magnetic::problems());
    out.extend(waves::problems());
    out.extend(gas::problems());
    out.extend(shells::problems());
    out.extend(cracks::problems());
    out.extend(motion::problems());
    out.extend(sound::problems());
    out.extend(network::problems());
    out
}

/// The problem with this id.
pub fn find(id: &str) -> Option<Problem> {
    all().into_iter().find(|p| p.id == id)
}

/// `inputs` with the steel most problems use.
fn with_steel(mut inputs: Vec<Input>) -> Vec<Input> {
    inputs.push(Input::new("Young's modulus", YOUNG, "MPa"));
    inputs.push(Input::new("Poisson's ratio", POISSON, ""));
    inputs
}

#[cfg(test)]
#[path = "problems_tests.rs"]
mod tests;
