// SPDX-License-Identifier: AGPL-3.0-or-later
//! Out of the tools: the sheet moves until its own stresses are in balance.
//! It moves with masses chosen so that all triangles take the same step, and
//! is damped as much as its slowest swing needs, read from how the forces
//! change along the way it goes (dynamic relaxation, Underwood 1983).

use crate::sheet::Sheet;
use crate::FormingError;
use glam::DVec3;
use kangal_sheet::Patch;

/// What pushes the sheet on its way to rest: it adds to the forces of all
/// nodes, whose places come first and whose masses in the computation, the smallest
/// of each, second.
pub(crate) type Push<'a> = &'a dyn Fn(&[DVec3], &[f64], &mut [DVec3]);

/// Steps after which the masses along the height are looked at again.
const LOOK: usize = 20;
/// What the lean of a triangle, squared, adds to its mass along the height: more
/// than 1, or its stretch would swing too fast in a step.
const LEAN: f64 = 4.0;
const MOST_STEPS: usize = 200_000;
/// It rests when no place has further to go than this part of the thickness.
const STILL: f64 = 1e-3;

/// `true`: it came to rest; `false`: it still moved after the last step.
///
/// First nothing yields. The way down to rest is not that of the real sheet:
/// a swing runs through it that bends some places further before it lets
/// them go. They stand at their yield strength and would keep that, and too
/// little would spring back. At rest what is over its strength then yields.
pub(crate) fn relax(
    sheet: &mut Sheet,
    push: Option<Push>,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<bool, FormingError> {
    sheet.held = true;
    let first = swing_out(sheet, push, false, &mut |part| go_on(0.8 * part));
    sheet.held = false;
    Ok(first? && swing_out(sheet, push, false, &mut |part| go_on(0.8 + 0.2 * part))?)
}

/// `lies`: the sheet lies nearly flat. Then only its bending holds the height, which
/// is far weaker than its stretch, and a small mass that way goes the same way in
/// a fraction of the steps: a strip of 600 by 1 mm needs 54 000 and not about 380 000.
pub(crate) fn swing_out(
    sheet: &mut Sheet,
    push: Option<Push>,
    lies: bool,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<bool, FormingError> {
    // With a step of 1 the wave goes through `share` of each height.
    let wave = sheet.wave();
    let full = |sheet: &Sheet, p: &Patch| wave / (sheet.step_share(p) * p.height).powi(2);
    let masses = sheet.masses(|p| full(sheet, p));
    // Along the height: the part of bending in the step, and what a lean brings
    // of the stretch.
    let upright = |sheet: &Sheet| {
        sheet.masses(|p| {
            let bends = (sheet.thickness / p.height).powi(2);
            let around = Sheet::around(p, &sheet.at, &sheet.mirrors);
            let lean = p.normal(&around).map_or(1.0, |n| 1.0 - n.z * n.z);
            full(sheet, p) * (bends / (1.0 + bends) + LEAN * lean).min(1.0)
        })
    };
    let mut heights = masses.clone();
    let count = sheet.at.len();
    let mut speeds = vec![DVec3::ZERO; count];
    let mut inner = vec![DVec3::ZERO; count];
    let mut before = vec![DVec3::ZERO; count];
    let mut outer = vec![DVec3::ZERO; count];
    // The swing of the way it goes, as an angle in a step, and for how many
    // steps there was nearly nothing left to go.
    let (mut swing, mut still) = (0.0_f64, 0.0);
    for step in 0..MOST_STEPS {
        if lies && step % LOOK == 0 {
            heights = upright(sheet);
        }
        sheet
            .resist(&mut inner)
            .map_err(|at| FormingError::Collapsed {
                depth: at.z,
                at: at.to_array(),
            })?;
        if let Some(push) = push {
            outer.fill(DVec3::ZERO);
            push(&sheet.at, &heights, &mut outer);
            inner.iter_mut().zip(&outer).for_each(|(i, o)| *i -= *o);
        }
        if step > 0 {
            // Rayleigh's quotient of the last way.
            let (mut stiff, mut moving) = (0.0, 0.0);
            for n in 0..count {
                stiff += speeds[n].dot(inner[n] - before[n]);
                let v = speeds[n];
                moving += masses[n] * v.truncate().length_squared() + heights[n] * v.z * v.z;
            }
            if moving == 0.0 {
                return Ok(true);
            }
            swing = (stiff / moving).max(0.0).sqrt().min(1.0);
        }
        before.clone_from(&inner);
        let mut fastest = 0.0;
        for n in 0..count {
            // A node of what was cut off stays where it is.
            if masses[n] <= 0.0 {
                continue;
            }
            let push = inner[n] / DVec3::new(masses[n], masses[n], heights[n]);
            let v = match step {
                0 => -0.5 * push,
                _ => ((1.0 - swing) * speeds[n] - push) / (1.0 + swing),
            };
            speeds[n] = sheet.keep_on(n, v);
            fastest = kangal_field::larger(fastest, speeds[n].length());
        }
        // Damped so, what is left to go is the speed over the swing. It has
        // to stay small for half a swing: the slow ones start last.
        still = match fastest < STILL * sheet.thickness * swing {
            true => still + swing,
            false => 0.0,
        };
        if still > std::f64::consts::PI {
            return Ok(true);
        }
        for (p, v) in sheet.at.iter_mut().zip(&speeds) {
            *p += *v;
        }
        if step % 100 == 0 && !go_on(step as f64 / MOST_STEPS as f64) {
            return Err(FormingError::Stopped);
        }
    }
    Ok(false)
}
