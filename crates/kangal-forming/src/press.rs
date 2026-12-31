// SPDX-License-Identifier: AGPL-3.0-or-later
//! The punch goes down: small steps of time without solving equations, as in
//! `kangal-impact`. The tools push nodes out with a stiff spring; friction is a
//! spring along the surface that slips at Coulomb's limit.
//!
//! Heights are counted along the way of the punch, which is +z or -z.

use crate::bead::Laid;
use crate::course::Stage;
use crate::parallel::each;
use crate::result::Log;
use crate::sheet::Sheet;
use crate::tool::Surface;
use crate::{FormingError, Plan, Role, Tool};
use glam::DVec3;

/// The spring of a tool over the stiffest a node of its mass takes in a step.
pub(crate) const SPRING: f64 = 0.1;
/// The punch reaches its speed over this part of the stroke.
const START: f64 = 0.1;
/// The blank holder weighs so many times the sheet, and loses this part of
/// its speed in each step: it follows the sheet and does not jump.
const HOLDER_MASS: f64 = 2.0;
const HOLDER_DAMPING: f64 = 0.02;
/// The sheet loses this part of its speed in each step.
const DAMPING: f64 = 2e-5;
/// The blank holder stops when it is this part of the thickness nearer to
/// the die than at the start: the sheet has left it.
const HOLDER_STOP: f64 = 0.7;
/// Steps after which thickness and beads are looked at again.
const LOOK: usize = 20;
/// A tool is brought to a formed sheet in steps of this part of the thickness.
const NEARER: f64 = 0.25;

/// A tool where it stands.
pub(crate) struct Standing {
    pub role: Role,
    pub surface: Surface,
    /// From where the tool was given.
    pub offset: f64,
    speed: f64,
    friction: f64,
}

/// What the tools do to one node.
#[derive(Clone, Default)]
struct Touch {
    /// The springs along each tool.
    slip: Vec<DVec3>,
    force: Vec<DVec3>,
}

fn surface(t: &Tool, thickness: f64) -> Result<Surface, FormingError> {
    Surface::new(t, 2.0 * thickness)
}

/// The stand of a tool that touches the flat blank, which lies at height 0.
fn on_flat(role: Role, surface: &Surface, thickness: f64, along: f64) -> f64 {
    let half = 0.5 * thickness;
    let [lowest, highest] = surface.heights(along);
    match role {
        Role::Die => half - lowest,
        Role::Punch | Role::Holder => -half - highest,
    }
}

/// What the flat blank lies on before the first press: the die or the blank
/// holder, touching it.
pub(crate) fn first_stand(
    stage: &Stage,
    thickness: f64,
    on_die: bool,
) -> Result<Standing, FormingError> {
    let wanted = if on_die { Role::Die } else { Role::Holder };
    let own = stage.tools.iter().find(|t| t.role == wanted);
    let own = own.ok_or_else(|| {
        FormingError::input(
            "the sheet has nothing to sink onto: its weight points away from the die, and there \
             is no blank holder below it",
        )
    })?;
    let surface = surface(own, thickness)?;
    Ok(Standing {
        role: own.role,
        offset: on_flat(own.role, &surface, thickness, stage.along()),
        surface,
        speed: 0.0,
        friction: 0.0,
    })
}

/// Brings a tool to a formed sheet along the way of the punch, from its own side,
/// to the first touch.
fn brought(role: Role, surface: &Surface, sheet: &Sheet, along: f64) -> f64 {
    let used = sheet.used();
    let thick = sheet.thicknesses();
    let own = (0..sheet.at.len()).filter(|n| used[*n]);
    let nodes: Vec<(DVec3, f64)> = own.map(|n| (sheet.at[n], 0.5 * thick[n])).collect();
    let heights = nodes.iter().map(|(p, _)| along * p.z);
    let [lo, hi] = heights.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], h| {
        [lo.min(h), hi.max(h)]
    });
    let [lowest, highest] = surface.heights(along);
    let clear = sheet.thickness;
    // The die comes down against the way of the punch.
    let (first, last, way) = match role {
        Role::Die => (hi + clear - lowest, lo - clear - highest, -1.0),
        Role::Punch | Role::Holder => (lo - clear - highest, hi + clear - lowest, 1.0),
    };
    let touches = |offset: f64| {
        let lift = DVec3::new(0.0, 0.0, along * offset);
        let met = |(p, half): &(DVec3, f64)| {
            let near = surface.near(*p - lift);
            near.is_some_and(|m| m.distance < *half)
        };
        nodes.iter().any(met)
    };
    let step = NEARER * sheet.thickness;
    let count = ((last - first).abs() / step).ceil() as usize;
    let mut free = first;
    for k in 1..=count {
        let next = first + way * step * k as f64;
        if touches(next) {
            let (mut a, mut b) = (free, next);
            for _ in 0..20 {
                let middle = 0.5 * (a + b);
                match touches(middle) {
                    true => b = middle,
                    false => a = middle,
                }
            }
            return a;
        }
        free = next;
    }
    // It passes by the sheet: where it would touch a flat one.
    on_flat(role, surface, sheet.thickness, along)
}

/// Brings each tool to the sheet.
fn placed(
    stage: &Stage,
    plan: &Plan,
    sheet: &Sheet,
    is_flat: bool,
) -> Result<Vec<Standing>, FormingError> {
    let count = |role| stage.tools.iter().filter(|t| t.role == role).count();
    if count(Role::Punch) != 1 || count(Role::Die) != 1 || count(Role::Holder) > 1 {
        return Err(FormingError::input(
            "forming needs a punch and a die, and takes one blank holder",
        ));
    }
    let along = stage.along();
    let one = |t: &Tool| {
        let surface = surface(t, sheet.thickness)?;
        let offset = match is_flat {
            true => on_flat(t.role, &surface, sheet.thickness, along),
            false => brought(t.role, &surface, sheet, along),
        };
        Ok(Standing {
            role: t.role,
            surface,
            offset,
            speed: 0.0,
            friction: t.friction.unwrap_or(plan.friction),
        })
    };
    stage.tools.iter().map(one).collect()
}

/// The stand of the punch over that of the die.
fn apart(tools: &[Standing]) -> f64 {
    let of = |role| {
        let own = tools.iter().find(|t| t.role == role);
        own.map_or(0.0, |t| t.offset)
    };
    of(Role::Punch) - of(Role::Die)
}

/// One stroke. `is_flat`: the sheet is as it came.
pub(crate) fn press(
    sheet: &mut Sheet,
    stage: &Stage,
    plan: &Plan,
    is_flat: bool,
    log: &mut Log,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<(), FormingError> {
    let along = stage.along();
    let mut tools = placed(stage, plan, sheet, is_flat)?;
    let stroke = stage.closes.map_or(stage.stroke, |end| end - apart(&tools));
    if !(stroke > 0.0) {
        return Err(FormingError::input(
            "the tools are closed before the punch touches the sheet",
        ));
    }
    let metal = sheet.metal;
    let masses = sheet.masses(|_| metal.density);
    let wave = (sheet.wave() / metal.density).sqrt();
    let dt = (sheet.cells.iter())
        .map(|c| sheet.step_share(&c.patch) * c.patch.height / wave)
        .fold(f64::INFINITY, f64::min);
    if !(dt > 0.0 && dt.is_finite()) {
        return Err(FormingError::input(
            "the mesh of the blank has an element without an area",
        ));
    }
    let mut beads: Vec<Laid> = stage.beads.iter().map(|b| b.laid(sheet)).collect();
    let count = sheet.at.len();
    let threads = crate::parallel::threads(plan.threads, count);
    let none = Touch {
        slip: vec![DVec3::ZERO; tools.len()],
        force: vec![DVec3::ZERO; tools.len()],
    };
    let mut touches = vec![none; count];
    let mut speeds = vec![DVec3::ZERO; count];
    let mut inner = vec![DVec3::ZERO; count];
    let mut dragged = vec![DVec3::ZERO; count];
    let mut thickness = sheet.thicknesses();
    let holder_mass = HOLDER_MASS * masses.iter().sum::<f64>();
    let start_time = START * stroke / plan.speed;
    // A sheet that is not flat lets the holder further before it leaves it.
    let room = match is_flat {
        true => 0.0,
        false => sheet.span(),
    };
    let stops: Vec<f64> = (tools.iter())
        .map(|t| t.offset + HOLDER_STOP * sheet.thickness + room)
        .collect();

    log.start(stroke);
    let (mut time, mut depth, mut work) = (0.0, 0.0, 0.0);
    let mut step = 0usize;
    let mut lifted = 0.0;
    while depth < stroke {
        let risen = (time / start_time).min(1.0);
        let punch_speed = plan.speed * risen;
        sheet
            .resist(&mut inner)
            .map_err(|at| FormingError::Collapsed {
                depth,
                at: at.to_array(),
            })?;
        if step % LOOK == 0 {
            thickness = sheet.thicknesses();
            beads.iter_mut().for_each(|b| b.look(sheet));
            lifted = beads.iter().map(Laid::lifts).sum::<f64>();
        }
        for t in &mut tools {
            if t.role == Role::Punch {
                t.speed = punch_speed;
            }
        }
        let (at, tools_now) = (&sheet.at, &tools);
        let (speeds_now, thick, mass) = (&speeds, &thickness, &masses);
        each(threads, &mut touches, |n, touch| {
            let spring = SPRING * mass[n] / (dt * dt);
            for (k, t) in tools_now.iter().enumerate() {
                let lift = DVec3::new(0.0, 0.0, along * t.offset);
                let met = t.surface.near(at[n] - lift);
                let met = met.map(|m| (0.5 * thick[n] - m.distance, m.away));
                let Some((deep, away)) = met.filter(|(deep, _)| *deep > 0.0) else {
                    touch.slip[k] = DVec3::ZERO;
                    touch.force[k] = DVec3::ZERO;
                    continue;
                };
                let push = spring * deep;
                let beside = |v: DVec3| v - v.dot(away) * away;
                let passing = beside(speeds_now[n] - DVec3::new(0.0, 0.0, along * t.speed));
                let slip = beside(touch.slip[k]) - spring * dt * passing;
                let slip = slip.clamp_length_max(t.friction * push);
                touch.slip[k] = slip;
                touch.force[k] = push * away + slip;
            }
        });
        let mut on_tools = vec![0.0; tools.len()];
        for touch in &touches {
            for (sum, f) in on_tools.iter_mut().zip(&touch.force) {
                *sum -= along * f.z;
            }
        }
        if !beads.is_empty() {
            dragged.fill(DVec3::ZERO);
            for b in &mut beads {
                b.drag(sheet, &speeds, &masses, dt, &mut dragged);
            }
        }
        let mut moving = 0.0;
        for n in 0..count {
            let pushed: DVec3 = touches[n].force.iter().sum::<DVec3>() + dragged[n];
            let v = speeds[n] + (pushed - inner[n]) * (dt / masses[n].max(f64::MIN_POSITIVE));
            let v = sheet.keep_on(n, v * (1.0 - DAMPING));
            moving += 0.5 * masses[n] * v.length_squared();
            speeds[n] = v;
            sheet.at[n] += v * dt;
        }
        for ((t, felt), last) in tools.iter_mut().zip(&on_tools).zip(&stops) {
            match t.role {
                Role::Die => {}
                Role::Punch => {
                    // What it feels points against its way.
                    work -= felt * punch_speed * dt;
                    log.pushes(-felt);
                    t.offset += punch_speed * dt;
                }
                Role::Holder => {
                    let own = stage.holds(depth) - lifted;
                    log.lifts(own);
                    let push = own.max(0.0) * risen + felt;
                    t.speed = (t.speed + push / holder_mass * dt) * (1.0 - HOLDER_DAMPING);
                    let next = t.offset + t.speed * dt;
                    if next > *last {
                        t.speed = 0.0;
                    }
                    t.offset = next.min(*last);
                }
            }
        }
        depth += punch_speed * dt;
        time += dt;
        step += 1;
        // At the first touch everything moves and nothing has been done yet.
        if depth > 0.2 * stroke && work > 0.0 {
            log.moves(moving / work);
        }
        let done = depth / stroke;
        log.on_the_way(sheet, depth, done);
        if step % 50 == 0 && !go_on(done) {
            return Err(FormingError::Stopped);
        }
    }
    let stands = tools.iter().map(|t| (t.role, t.offset)).collect();
    log.end(sheet, depth, apart(&tools), stands);
    Ok(())
}
