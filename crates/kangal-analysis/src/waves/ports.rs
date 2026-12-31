// SPDX-License-Identifier: AGPL-3.0-or-later
//! What goes through the ports of bodies over a range of frequencies, the
//! field at one of them, and with a room without end what an antenna sends.

use super::antenna::{AntennaResult, AntennaRoom, AntennaWanted, Laid};
use super::emission::emission;
use super::mesh::{close_radius, limits_for, Fine, WaveSpace};
use super::picture::{Drawing, WavePicture, WaveSkin};
use super::seen::{InPairs, Seen};
use super::tissue::{skin_flow, tissue, SkinFlow, Tissue};
use super::{wave_error, WaveCase};
use crate::field_finer::{of_scattering, settle, FieldRounds, FieldStudy, OnMesh};
use crate::refine::Refine;
use crate::{AnalysisError, Stage, Watch};
use kangal_volmesh::SizePoint;
use kangal_waves::far::alike;
use kangal_waves::{
    c64, wave_number, PortMode, Scattering, SweepPoint, WaveModel, WaveOptions, Waves, LIGHT,
};

/// What is wanted of the ports.
#[derive(Clone, Debug, PartialEq)]
pub struct PortsAsked {
    /// Hz.
    pub from: f64,
    pub to: f64,
    /// So many frequencies, both ends among them.
    pub points: usize,
    /// How far a scattering parameter may be off between the frequencies that
    /// are solved.
    pub accuracy: f64,
    /// Hz: the pictures are drawn at it.
    pub shown: f64,
    /// W, into the port of a picture.
    pub power: f64,
    /// rad.
    pub phase: f64,
    /// All ports driven at once, each with its part of the power and by how
    /// much it runs ahead, rad; empty: one after the other.
    pub together: Vec<[f64; 2]>,
    /// From where the parameters are given, and pairs among the ports.
    pub seen: Seen,
}

/// The field when power comes to one mode of one port.
#[derive(Clone, Debug)]
pub struct Driven {
    /// The mode that is driven; none when several are.
    pub mode: Option<usize>,
    /// W.
    pub power: f64,
    /// Parts of that power: what comes back at the same mode, what comes out
    /// of the others.
    pub back: f64,
    pub through: f64,
    pub picture: WavePicture,
    pub antenna: Option<AntennaResult>,
    pub tissue: Option<Tissue>,
}

/// One port while all are driven.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TogetherPort {
    pub mode: usize,
    /// W, that come to it.
    pub power: f64,
    /// rad.
    pub ahead: f64,
    /// The part of them that goes back there, with what the others send into
    /// it.
    pub back: f64,
}

pub type Together = Vec<TogetherPort>;

#[derive(Clone, Debug, Default)]
pub struct PortsResult {
    pub skin: WaveSkin,
    /// Of every mode, in the order of the matrices.
    pub names: Vec<String>,
    /// Rising in frequency.
    pub points: Vec<SweepPoint>,
    pub solved: usize,
    /// The largest error of a scattering parameter where it was checked.
    pub error: f64,
    /// At the frequency of the pictures.
    pub modes: Vec<Option<PortMode>>,
    pub scattering: Scattering,
    /// With pairs of ports taken as one.
    pub pairs: Option<InPairs>,
    /// One for each mode a wave goes through.
    pub driven: Vec<Driven>,
    /// What each port does when all are driven; empty when they are not.
    pub together: Together,
    /// How alike the signals of two antennas are, by their modes, 0 to 1.
    pub alike: Vec<([usize; 2], f64)>,
    /// Through the skin of what takes power, when that was asked for.
    pub skin_flow: Option<SkinFlow>,
    /// Hz and V/m at the distance asked for.
    pub emission: Vec<[f64; 2]>,
    pub elements: usize,
    pub unknowns: usize,
    /// What the meshes gave when it was refined.
    pub finer: Option<FieldRounds>,
    pub notes: Vec<String>,
}

impl PortsAsked {
    fn check(&self) -> Result<(), AnalysisError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let refuse = |what| Err(AnalysisError::BadInput(what));
        if !(good(self.from) && good(self.to) && self.from <= self.to) {
            return refuse("the range of frequencies");
        }
        if !good(self.shown) || !good(self.power) || !good(self.accuracy) || self.points == 0 {
            return refuse("the frequency, the power or the accuracy");
        }
        Ok(())
    }

    /// 1/mm, rising.
    fn numbers(&self) -> Vec<f64> {
        if self.points < 2 || self.from == self.to {
            return vec![wave_number(self.from)];
        }
        let step = (self.to - self.from) / (self.points - 1) as f64;
        (0..self.points)
            .map(|i| wave_number(self.from + step * i as f64))
            .collect()
    }

    /// mm: the shortest and the longest wave in empty space.
    fn waves(&self) -> [f64; 2] {
        let highest = self.to.max(self.shown);
        let lowest = self.from.min(self.shown);
        [LIGHT / highest, LIGHT / lowest]
    }
}

/// `Port.1`, or `Port.1, mode 2` where it has several.
fn names(case: &WaveCase, modes: &[Option<PortMode>], waves: &Waves) -> Vec<String> {
    let of_port = waves.ports_of_modes();
    let own = |(i, _): (usize, &Option<PortMode>)| {
        let port = of_port[i];
        let name = &case.ports[port].name;
        let several = of_port.iter().filter(|p| **p == port).count() > 1;
        let before = of_port[..i].iter().filter(|p| **p == port).count();
        match several {
            true => format!("{name}, mode {}", before + 1),
            false => name.clone(),
        }
    };
    modes.iter().enumerate().map(own).collect()
}

/// Which modes are driven how, by `asked.together`: the first of each port.
fn drives(
    case: &WaveCase,
    asked: &PortsAsked,
    waves: &Waves,
    scattering: &Scattering,
) -> Result<Together, AnalysisError> {
    if asked.together.is_empty() {
        return Ok(Vec::new());
    }
    let refuse = |why: String| Err(AnalysisError::Condition(why));
    let whole: f64 = asked.together.iter().map(|t| t[0]).sum();
    if asked.together.len() != case.ports.len() || whole <= 0.0 {
        return refuse("no port is driven: give one of them a part of the power".into());
    }
    let of_port = waves.ports_of_modes();
    let mut out = Vec::new();
    for (port, [part, ahead]) in asked.together.iter().enumerate() {
        let first = of_port.iter().position(|p| *p == port);
        let mode = first.filter(|m| scattering.there[*m]);
        match mode {
            Some(mode) => out.push(TogetherPort {
                mode,
                power: asked.power * part / whole,
                ahead: *ahead,
                back: 0.0,
            }),
            None if *part == 0.0 => {}
            None => {
                let name = &case.ports[port].name;
                return refuse(format!(
                    "no wave goes through {name} at the frequency of the pictures: it cannot be \
                     driven"
                ));
            }
        }
    }
    let wave = |t: &TogetherPort| c64::new(0.0, t.ahead).exp() * t.power.sqrt();
    let waves: Vec<c64> = out.iter().map(wave).collect();
    let backs: Vec<f64> = (out.iter())
        .map(|t| {
            let all = out.iter().zip(&waves);
            let sum = all.map(|(o, a)| scattering.s.at(t.mode, o.mode) * *a);
            sum.fold(c64::new(0.0, 0.0), |s, v| s + v).norm_sqr()
        })
        .collect();
    for (t, back) in out.iter_mut().zip(backs) {
        // Of a port nothing comes to there is no part.
        t.back = if t.power > 0.0 { back / t.power } else { 0.0 };
    }
    Ok(out)
}

/// The part of the power of all ports that comes out of any mode.
fn comes_out(scattering: &Scattering, together: &Together, power: f64) -> f64 {
    let modes = (0..scattering.s.size).filter(|m| scattering.there[*m]);
    let out = modes.map(|m| {
        let sum = together.iter().map(|t| {
            let wave = c64::new(0.0, t.ahead).exp() * t.power.sqrt();
            scattering.s.at(m, t.mode) * wave
        });
        sum.fold(c64::new(0.0, 0.0), |s, v| s + v).norm_sqr()
    });
    out.sum::<f64>() / power
}

/// Where a case is computed.
struct Here<'a> {
    case: &'a WaveCase<'a>,
    asked: &'a PortsAsked,
    laid: Option<&'a Laid>,
}

impl Here<'_> {
    fn space(&self, points: Vec<SizePoint>, watch: &mut Watch) -> Result<WaveSpace, AnalysisError> {
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let fine = Fine {
            length: Some(self.asked.waves()[0]),
            points,
        };
        match self.laid {
            Some(l) => WaveSpace::open(self.case, &l.room, fine, watch),
            None => WaveSpace::closed(self.case, fine, watch),
        }
    }

    fn model<'s>(&self, space: &'s WaveSpace) -> WaveModel<'s> {
        let mut model = space.model(self.case);
        model.ports = space.ports(&self.case.ports);
        if let Some(l) = self.laid {
            l.close(space, &mut model);
        }
        model
    }

    /// The mesh on which the scattering parameters stand still, at the highest
    /// frequency and that of the pictures.
    fn refined(
        &self,
        refine: Refine,
        watch: &mut Watch,
    ) -> Result<(WaveSpace, FieldRounds), AnalysisError> {
        let [short, _] = self.asked.waves();
        let radius = match self.laid {
            Some(l) => l.room.radius,
            None => close_radius(self.case)?,
        };
        let mut study = FieldStudy {
            second_order: self.case.second_order,
            limits: &|_: &()| limits_for(self.case, Some(short), radius),
            make: &|_: Option<&()>, points, watch: &mut Watch| self.space(points, watch),
            run: &mut |space: &WaveSpace, watch: &mut Watch| self.judged(space, watch),
        };
        let found = settle(&mut study, refine, watch)?;
        Ok((found.mesh, found.rounds))
    }

    fn judged(&self, space: &WaveSpace, watch: &mut Watch) -> Result<OnMesh<()>, AnalysisError> {
        let model = self.model(space);
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let stopped = watch.stopped;
        let options = WaveOptions {
            second_order: self.case.second_order,
            stopped: &stopped,
            ..WaveOptions::default()
        };
        let mut waves = Waves::new(&model, options).map_err(wave_error)?;
        let mut numbers = vec![wave_number(self.asked.to), wave_number(self.asked.shown)];
        numbers.dedup();
        let mut mistakes = vec![0.0; space.mesh.tets.len()];
        let mut followed = Vec::new();
        for k in numbers {
            let answer = waves.at(k).map_err(wave_error)?;
            let there = &answer.scattering.there;
            // With as much power into each mode a wave goes through.
            for mode in (0..there.len()).filter(|m| there[*m]) {
                let own = waves.mistakes(&answer.driven(mode, 1.0), k);
                mistakes.iter_mut().zip(own).for_each(|(m, e)| *m += e);
            }
            followed.extend(of_scattering(&answer.scattering));
        }
        Ok(OnMesh {
            result: (),
            // With no wave in any port nothing is known.
            mistakes: (!followed.is_empty()).then_some(mistakes),
            followed,
        })
    }
}

/// `room`: the bodies stand in a room without end, and what is wanted there.
/// With `refine` on finer meshes until the scattering parameters stand still;
/// the range of frequencies is then computed on the last one.
pub fn compute_ports(
    case: &WaveCase,
    asked: &PortsAsked,
    room: Option<(&AntennaRoom, &AntennaWanted)>,
    refine: Option<Refine>,
    watch: &mut Watch,
) -> Result<PortsResult, AnalysisError> {
    asked.check()?;
    let [_, long] = asked.waves();
    let laid = room.map(|(r, _)| r.around(case, long)).transpose()?;
    if let Some((l, (_, wanted))) = laid.as_ref().zip(room) {
        l.takes(wanted)?;
    }
    let here = Here {
        case,
        asked,
        laid: laid.as_ref(),
    };
    let (space, finer) = match refine {
        Some(r) => here.refined(r, watch).map(|(s, f)| (s, Some(f)))?,
        None => (here.space(Vec::new(), watch)?, None),
    };
    let model = here.model(&space);
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let stopped = watch.stopped;
    let options = WaveOptions {
        second_order: case.second_order,
        stopped: &stopped,
        ..WaveOptions::default()
    };
    let mut waves = Waves::new(&model, options).map_err(wave_error)?;
    let of_mode = waves.ports_of_modes();
    asked.seen.check(case, &of_mode)?;
    let mut sweep = waves
        .sweep(&asked.numbers(), asked.accuracy, &mut |_| !stopped())
        .map_err(wave_error)?;
    let k = wave_number(asked.shown);
    let answer = waves.at(k).map_err(wave_error)?;
    let drawing = Drawing::new(&space, case);
    let mut notes = space.notes.clone();
    notes.extend(space.note_if_coarse(case, wave_number(asked.to.max(asked.shown))));
    let mut driven = Vec::new();
    let mut fars = Vec::new();
    // Only what was asked for of tissue keeps the fields.
    let by_mass = room.and_then(|(_, wanted)| wanted.tissue);
    let mut kept = Vec::new();
    let together = drives(case, asked, &waves, &answer.scattering)?;
    let ways: Vec<Option<usize>> = match together.is_empty() {
        true => {
            let all = 0..answer.modes.len();
            all.filter(|m| answer.scattering.there[*m])
                .map(Some)
                .collect()
        }
        false => vec![None],
    };
    for mode in ways {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let (field, back, through) = match mode {
            Some(mode) => {
                let back = answer.scattering.s.at(mode, mode).norm_sqr();
                let through = answer.scattering.comes_out(mode) - back;
                (answer.driven(mode, asked.power), back, through)
            }
            None => {
                let mut strengths = vec![c64::new(0.0, 0.0); answer.modes.len()];
                for t in &together {
                    let ahead = c64::new(0.0, t.ahead).exp();
                    let own = answer.scattering.strengths(t.mode, t.power);
                    for (sum, v) in strengths.iter_mut().zip(own) {
                        *sum += ahead * v;
                    }
                }
                let back = comes_out(&answer.scattering, &together, asked.power);
                (answer.mixed(&strengths), back, 0.0)
            }
        };
        let losses = waves.losses(&field, k);
        let antenna = match laid.as_ref().zip(room) {
            Some((l, (_, wanted))) => {
                let taken = asked.power * (1.0 - back - through);
                let (own, far, grid) = l.sent(&waves, &field, k, asked.power, taken, wanted)?;
                if let Some(mode) = mode {
                    fars.push((mode, far, grid));
                }
                Some(own)
            }
            None => None,
        };
        driven.push(Driven {
            mode,
            power: asked.power,
            back,
            through,
            picture: drawing.picture(&waves, &field, k, asked.phase, &losses),
            antenna,
            tissue: by_mass
                .map(|mass| tissue(&space, case, &losses, mass))
                .transpose()?,
        });
        if by_mass.is_some() {
            kept.push(field);
        }
    }
    let skin_flow = match kept.is_empty() {
        true => None,
        false => Some(skin_flow(&waves, &space, case, &kept, k)?),
    };
    let sent = match laid.as_ref().zip(room) {
        Some((l, (_, wanted))) => match &wanted.emission {
            Some(own) => emission(&mut waves, l, [asked.from, asked.to], own, stopped)?,
            None => Vec::new(),
        },
        None => Vec::new(),
    };
    let mut found = Vec::new();
    for (i, (a, first, grid)) in fars.iter().enumerate() {
        for (b, second, _) in &fars[i + 1..] {
            if stopped() {
                return Err(AnalysisError::Stopped);
            }
            found.push(([*a, *b], alike(first, second, grid)));
        }
    }
    for p in &mut sweep.points {
        p.scattering = asked
            .seen
            .moved(std::mem::take(&mut p.scattering), &p.modes)?;
    }
    let scattering = asked.seen.moved(answer.scattering, &answer.modes)?;
    let names = names(case, &answer.modes, &waves);
    let pairs = (asked.seen).in_pairs(&names, &of_mode, &scattering, &sweep.points)?;
    Ok(PortsResult {
        together,
        alike: found,
        skin_flow,
        emission: sent,
        names,
        pairs,
        elements: waves.elements(),
        unknowns: waves.unknowns(),
        skin: drawing.skin(),
        points: sweep.points,
        solved: sweep.solved,
        error: sweep.error,
        modes: answer.modes,
        scattering,
        driven,
        finer,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_has_both_its_ends() {
        let asked = PortsAsked {
            from: 1e9,
            to: 3e9,
            points: 5,
            accuracy: 1e-3,
            shown: 4e9,
            power: 1.0,
            phase: 0.0,
            together: Vec::new(),
            seen: Seen::default(),
        };
        let all = asked.numbers();
        assert_eq!(all.len(), 5);
        assert!((all[4] - wave_number(3e9)).abs() < 1e-12);
        // The picture lies above the range.
        let [short, long] = asked.waves();
        assert!((short - 74.948).abs() < 1e-3 && (long - 299.79).abs() < 0.01);
        let one = PortsAsked {
            points: 1,
            ..asked.clone()
        };
        assert_eq!(one.numbers().len(), 1);
        assert!(PortsAsked { to: 0.5e9, ..asked }.check().is_err());
    }
}
