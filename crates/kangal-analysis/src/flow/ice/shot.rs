// SPDX-License-Identifier: AGPL-3.0-or-later
//! One shot: the catch, the balance of heat and water from place to place, and how thick the ice
//! of it lies.

use super::caught::caught;
use super::{Icing, Warms};
use crate::flow::case::Stream;
use crate::flow::compute::FlowRoom;
use crate::flow::grains::on_skins;
use crate::flow::PER_MM;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_flow::spray::{wall_spots, WallSpot};
use kangal_flow::{Flow, Place, WallLayer};
use kangal_geom::surface::Surface;
use kangal_ice::{
    run, thick, Air, Cold, Nose, Place as Wet, Ran, Rule, Spot, CLEAR, HEAT_OF_AIR, WHITE,
};

/// Of the speed beside a wall its friction gives back this part as heat, in a stirred layer and in
/// a calm one.
const GIVES_BACK: [f64; 2] = [0.88, 0.85];
/// Of water near 0 °C, Pa s.
const THIN: f64 = 1.79e-3;

pub(super) struct Shot {
    pub spots: Vec<WallSpot>,
    /// By cell its spot, or none.
    at: Vec<u32>,
    /// By spot, as all that follows: what strikes over what would without the body.
    pub shares: Vec<f64>,
    pub ran: Ran,
    pub heated: Vec<bool>,
    /// m, and the sharper curvature of the wall there, 1/m.
    pub thick: Vec<f64>,
    pub bends: Vec<f64>,
    /// The middle of its walls, m.
    pub centres: Vec<DVec3>,
    pub missing: bool,
}

/// What the flow tells at a spot, as means over its walls.
#[derive(Clone, Copy, Default)]
struct Seen {
    pressure: f64,
    film: f64,
    around: f64,
    size: f64,
    /// The largest of its walls, and how large that is.
    wall: u32,
    largest: f64,
}

pub(super) fn shot(
    of: &FlowRoom,
    flow: &Flow,
    own: &Icing,
    stream: &Stream,
    time: f64,
    watch: &mut Watch,
) -> Result<Shot, AnalysisError> {
    let mesh = &of.region.mesh;
    let caught = caught(of, flow, own, stream, watch)?;
    let spots = wall_spots(mesh, &flow.walls);
    let mut at = vec![u32::MAX; mesh.fluid];
    for (k, s) in spots.iter().enumerate() {
        at[s.cell as usize] = k as u32;
    }
    let mut seen = vec![Seen::default(); spots.len()];
    for w in &flow.walls {
        let (Some(k), Place::Wall(wall)) = (at.get(w.cell as usize), w.place) else {
            continue;
        };
        let Some(s) = seen.get_mut(*k as usize) else {
            continue;
        };
        let size = w.area.length();
        s.pressure += w.pressure * size;
        s.film += w.film * size;
        s.around += w.fluid_temperature * size;
        s.size += size;
        if size > s.largest {
            (s.wall, s.largest) = (wall, size);
        }
    }
    let mut shares = vec![0.0; spots.len()];
    for (b, area) in mesh.bounds.iter().zip(&caught.on) {
        if let Some(share) = shares.get_mut(at[b.cell as usize] as usize) {
            *share += area;
        }
    }
    for (share, s) in shares.iter_mut().zip(&spots) {
        *share /= s.size.max(f64::MIN_POSITIVE);
    }
    let cloud = Cloud::new(of, own, stream);
    let warms = heaters(of, own);
    let mut places = Vec::with_capacity(spots.len());
    let mut heated = Vec::with_capacity(spots.len());
    for ((s, seen), share) in spots.iter().zip(&seen).zip(&shares) {
        let own_heat = (warms.iter().rev()).find(|(walls, _)| walls.contains(&seen.wall));
        let mut spot = cloud.spot(s, seen, *share);
        let rule = match own_heat.map(|h| h.1) {
            Some(Warms::Flux(q)) => {
                spot.heat = q;
                Rule::Free
            }
            Some(Warms::Keeps(t)) => Rule::Kept(t),
            None => match own.body_at {
                // Later shots grow on ice, which holds the cold back.
                Some(t) if own.grown.0.is_empty() => Rule::Cold(Cold { at: t }, time),
                _ => Rule::Free,
            },
        };
        heated.push(own_heat.is_some());
        places.push(Wet {
            spot,
            rule,
            area: s.size.max(f64::MIN_POSITIVE),
            next: s.next.clone(),
        });
    }
    let ran = run(&places);
    let mut out = Shot {
        thick: Vec::with_capacity(spots.len()),
        bends: Vec::with_capacity(spots.len()),
        centres: Vec::new(),
        spots,
        at,
        shares,
        ran,
        heated,
        missing: caught.missing,
    };
    let centres = centres(of, &out);
    for (k, (s, f)) in seen.iter().zip(&out.ran.found).enumerate() {
        let (body, face) = of.rows.whose(s.wall);
        let solid = of.case.bodies.get(body as usize);
        let surface = solid.and_then(|b| Some(&b.faces.get(face as usize)?.surface));
        let outward = -out.spots[k].area;
        let lies: f64 = own.grown.0.iter().map(|l| l.at(s.wall, centres[k])).sum();
        let bent = surface.map_or([0.0; 2], |s| bends(s, centres[k] / PER_MM, outward));
        // On the ice of the shots before.
        let bent = bent.map(|c| c / PER_MM).map(|c| match 1.0 + c * lies {
            grown if grown > 0.1 => c / grown,
            _ => 0.0,
        });
        let density = if f.at < 0.0 { WHITE } else { CLEAR };
        out.thick.push(thick(f.ice * time / density, bent));
        out.bends.push(bent[0].max(bent[1]));
    }
    out.centres = centres;
    Ok(out)
}

/// The middle of the walls of each spot, m.
fn centres(of: &FlowRoom, shot: &Shot) -> Vec<DVec3> {
    let mesh = &of.region.mesh;
    let mut all = vec![(DVec3::ZERO, 0.0); shot.spots.len()];
    for b in &mesh.bounds {
        if !matches!(b.place, Place::Wall(_)) {
            continue;
        }
        if let Some((sum, size)) = all.get_mut(shot.at[b.cell as usize] as usize) {
            let own = b.area.length();
            *sum += mesh.bound_centre(b) * own;
            *size += own;
        }
    }
    (all.into_iter())
        .map(|(sum, size)| sum / size.max(f64::MIN_POSITIVE))
        .collect()
}

/// The walls each heater warms.
fn heaters(of: &FlowRoom, own: &Icing) -> Vec<(Vec<u32>, Warms)> {
    let one = |h: &super::IceHeater| {
        let walls = (h.faces.iter()).filter_map(|f| of.rows.wall(f.body, f.face));
        (walls.collect(), h.gives)
    };
    own.heaters.iter().map(one).collect()
}

/// The air and the drops far away, and how the walls feel them.
struct Cloud<'a> {
    own: &'a Icing,
    stream: &'a Stream,
    speed: f64,
    density: f64,
    gives_back: f64,
    /// A gas that is pressed together tells its warmth itself.
    fast: bool,
    air: Air,
    nose: Option<f64>,
}

impl Cloud<'_> {
    fn new<'a>(of: &FlowRoom, own: &'a Icing, stream: &'a Stream) -> Cloud<'a> {
        let speed = stream.velocity.length();
        // At the mean of the air and of a wall that is wet.
        let air = Air::at(0.5 * stream.temperature, own.pressure);
        let nose = own.nose.map(|d| {
            let diameter = d * PER_MM;
            Nose { diameter, speed }.film(&air)
        });
        Cloud {
            own,
            stream,
            speed,
            density: of.case.fluid.density,
            gives_back: GIVES_BACK[usize::from(!of.stirred)],
            fast: of.case.gas.is_some(),
            air,
            nose,
        }
    }

    fn spot(&self, s: &WallSpot, seen: &Seen, share: f64) -> Spot {
        let size = seen.size.max(f64::MIN_POSITIVE);
        let pressed = seen.pressure / size;
        let pressure = (self.own.pressure + pressed).max(0.01 * self.own.pressure);
        let v2 = self.speed * self.speed;
        // Beside the wall by the pressure there.
        let beside = (v2 - 2.0 * pressed / self.density).max(0.0);
        let far = self.stream.temperature;
        let around = seen.around / size;
        let by_air = match self.fast && around.is_finite() {
            true => around,
            false => far + 0.5 * (v2 - (1.0 - self.gives_back) * beside) / HEAT_OF_AIR,
        };
        let faces = s.area.dot(self.stream.velocity) > 0.0;
        let film = self.nose.filter(|_| faces).unwrap_or(seen.film / size);
        // Behind a wall that blows no exchange is known: next to none.
        let film = if film > 1e-3 { film } else { 1e-3 };
        Spot {
            lands: share * self.own.water * self.speed,
            cloud: far,
            speed: self.speed,
            film,
            soaks: self.air.soaks(film),
            by_air,
            pressure,
            moist: Spot::moisture(self.own.moist, far, pressure, self.own.pressure),
            ..Spot::default()
        }
    }
}

/// The two curvatures of a face near `p`, 1/mm, positive where the body bulges towards `outward`.
fn bends(s: &Surface, p: DVec3, outward: DVec3) -> [f64; 2] {
    if matches!(s, Surface::Plane(_)) {
        return [0.0; 2];
    }
    let uv = s.project(p);
    let [su, sv] = s.d1(uv);
    let [suu, suv, svv] = s.d2(uv);
    let n = s.normal(uv);
    let n = if n.dot(outward) < 0.0 { -n } else { n };
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let det = e * g - f * f;
    if det <= 1e-24 * (e * g).max(f64::MIN_POSITIVE) {
        return [0.0; 2];
    }
    // It bends away from the normal where the body bulges.
    let (l, m, k) = (-suu.dot(n), -suv.dot(n), -svv.dot(n));
    let both = (l * k - m * m) / det;
    let mean = (e * k - 2.0 * f * m + g * l) / (2.0 * det);
    let off = (mean * mean - both).max(0.0).sqrt();
    [mean - off, mean + off]
}

impl Shot {
    /// The part of the water at a spot that freezes.
    pub fn frozen(&self, k: usize) -> f64 {
        let f = self.ran.found[k];
        let all = f.ice + f.runs_on + f.dries;
        if all > 0.0 {
            f.ice / all
        } else {
            0.0
        }
    }

    /// How deep water runs, m: driven by the pull of the air alone.
    pub fn depth(&self, k: usize) -> f64 {
        let (s, f) = (&self.spots[k], self.ran.found[k]);
        let pull = s.pull.length();
        if f.runs_on <= 0.0 || pull <= 0.0 {
            return 0.0;
        }
        let through = f.runs_on * s.size.sqrt();
        (2.0 * THIN * through / (kangal_ice::DROP * pull)).sqrt()
    }

    /// The ice of this shot on the walls of its room.
    pub fn layer(&self, room: &FlowRoom) -> WallLayer {
        let mesh = &room.region.mesh;
        let on = |b: &kangal_flow::Bound| {
            let spot = self.at[b.cell as usize] as usize;
            self.thick.get(spot).copied().unwrap_or(0.0)
        };
        WallLayer::new(mesh, mesh.bounds.iter().map(on).collect())
    }

    /// Values by spot, computed in `room`, on the points of the skin of `of`.
    pub fn on_skin(
        &self,
        of: &FlowRoom,
        room: &FlowRoom,
        value: &dyn Fn(usize) -> f64,
    ) -> Vec<f64> {
        let mesh = &room.region.mesh;
        on_skins(room, &of.skins, |i, _| {
            let spot = self.at[mesh.bounds[i].cell as usize] as usize;
            if spot < self.spots.len() {
                value(spot)
            } else {
                0.0
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_geom::geom::Frame;
    use kangal_geom::primitive::{make_cylinder, make_sphere};

    #[test]
    fn a_rod_bends_one_way_and_a_ball_both() {
        let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let rod = make_cylinder(&frame, 25.0, 100.0).unwrap();
        let round = |s: &kangal_geom::brep::Solid| {
            let bent = s.faces.iter().map(|f| f.surface.clone());
            let mut round = bent.filter(|s| !matches!(s, Surface::Plane(_)));
            round.next().unwrap()
        };
        let at = DVec3::new(15.0, 20.0, 30.0);
        let out = DVec3::new(0.6, 0.8, 0.0);
        let [low, high] = bends(&round(&rod), at, out);
        assert!(low.abs() < 1e-12 && (high - 0.04).abs() < 1e-12);
        // Seen from inside it is a hollow.
        let [low, high] = bends(&round(&rod), at, -out);
        assert!((low + 0.04).abs() < 1e-12 && high.abs() < 1e-12);
        let ball = make_sphere(&frame, 25.0).unwrap();
        let both = bends(&round(&ball), DVec3::new(15.0, 20.0, 0.0), out);
        assert!(both.iter().all(|c| (c - 0.04).abs() < 1e-9), "{both:?}");
    }
}
