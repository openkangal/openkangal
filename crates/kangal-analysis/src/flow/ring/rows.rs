// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of blades one behind the other as one machine: standing and turning ones, any
//! number of them (docs/design/blade-passage.md). What all of them do together: rise or
//! ratio of the pressure, power and efficiency, point by point for the map of the
//! machine.

use super::super::outcome::OnSkin;
use super::super::skins::Skins;
use super::super::{compute::told, PER_MM};
use super::joined::Joining;
use super::march::{Agreed, Duty, March};
use super::moments::{balances, Balance, Moments};
use super::outcome::efficiency;
use super::outline::Way;
use super::spread::Found;
use super::{check, pressed, Leaves, Passage, RingCase, RingPoint, FRONT};
use crate::{AnalysisError, Stage, Watch};
use kangal_field::{RoomGrid, WallState};
use kangal_geom::brep::Solid;

/// All rows at one point. All of the wheels, not of one passage.
#[derive(Clone, Debug)]
pub struct RowsPoint {
    /// Of the speed the rows are given.
    pub part: f64,
    /// m³/s, of a gas as it is at rest in front, and kg/s.
    pub flow: f64,
    pub mass: f64,
    /// Of the total pressure from in front of the first row to behind the last, Pa, and
    /// as a ratio of a gas.
    pub rise: f64,
    pub ratio: Option<f64>,
    /// What the rows give the fluid, W; below 0 they take it.
    pub power: f64,
    pub efficiency: Option<f64>,
    /// By how much neighbours still differ in what passes and in pressures, as a part.
    pub off: f64,
    pub agree: bool,
    /// In the order the fluid meets them. Their pictures are in those of the whole.
    pub rows: Vec<RingPoint>,
    pub on_skin: OnSkin,
    pub room: RoomGrid,
    /// As that of a [`RingPoint`], by the bodies of the outcome.
    pub walls: Option<WallState>,
}

impl RowsPoint {
    /// Of the moments in each row and between them.
    pub fn balances(&self) -> Vec<Balance> {
        let rows: Vec<Moments> = self.rows.iter().map(|r| r.moments).collect();
        balances(&rows)
    }
}

/// A row, the same at every point.
#[derive(Clone, Debug)]
pub struct RowSeen {
    /// Which of the cases it is.
    pub case: usize,
    pub blades: u32,
    /// rad/s.
    pub speed: f64,
    /// mm, and m/s at its own speed.
    pub radius: f64,
    pub tip_speed: f64,
    pub cells: usize,
}

#[derive(Clone, Debug)]
pub struct RowsOutcome<'a> {
    /// First the speeds, then the points of each.
    pub points: Vec<RowsPoint>,
    pub rows: Vec<RowSeen>,
    /// Every body once, in the order of the skins.
    pub bodies: Vec<&'a Solid>,
    pub skins: Skins,
    pub notes: Vec<String>,
}

fn refused(why: String) -> AnalysisError {
    AnalysisError::Condition(why)
}

/// Where the blades of `case` with what turns with them begin and end along the way of
/// the fluid, mm.
fn span(case: &RingCase) -> Result<[f64; 2], AnalysisError> {
    let way = Way::of(case)?;
    let own = case.bodies.iter().zip(&case.still).filter(|b| !b.1);
    let own: Vec<&Solid> = own.map(|b| *b.0).collect();
    let skins = Skins::new(&own, 48, f64::INFINITY, 1).map_err(told)?;
    let along = skins
        .nodes
        .iter()
        .map(|n| way.flat(*n * PER_MM)[0] / PER_MM);
    let ends = along.fold([f64::MAX, f64::MIN], |e, q| [e[0].min(q), e[1].max(q)]);
    if ends[1] > ends[0] {
        Ok(ends)
    } else {
        Err(refused("a row of blades has no body".into()))
    }
}

/// The cases in the order the fluid meets them, each with its room cut halfway to its
/// neighbours, and which it was.
pub(super) fn line_up<'a>(
    cases: &[RingCase<'a>],
) -> Result<Vec<(usize, RingCase<'a>)>, AnalysisError> {
    let spans: Vec<[f64; 2]> = cases.iter().map(span).collect::<Result<_, _>>()?;
    let mut order: Vec<usize> = (0..cases.len()).collect();
    order.sort_by(|a, b| spans[*a][0].total_cmp(&spans[*b][0]));
    let mut cuts = vec![[None; 2]; cases.len()];
    for (n, w) in order.windows(2).enumerate() {
        let (end, begin) = (spans[w[0]][1], spans[w[1]][0]);
        if begin <= end {
            return Err(refused(format!(
                "row {} begins {:.2} mm before row {} ends: between two rows a gap all around is \
                 needed",
                n + 2,
                end - begin,
                n + 1
            )));
        }
        let middle = 0.5 * (end + begin);
        cuts[w[0]][1] = Some(middle);
        cuts[w[1]][0] = Some(middle);
    }
    let last = order.last().copied();
    let with = |i: usize| {
        let own = RingCase {
            cut: cuts[i],
            leaves: match Some(i) == last {
                true => cases[0].leaves,
                false => Leaves::Along,
            },
            ..cases[i].clone()
        };
        (i, own)
    };
    Ok(order.into_iter().map(with).collect())
}

/// Computes `cases`, one for each row, in whatever order. Fluid, flows or pressures,
/// swirl in front and the way of the fluid are those of the first of them; where it is
/// to leave outwards, it does so from the last row it meets. `speeds`:
/// parts of the speeds of the rows, for each of which all points are computed; flows go
/// down with the part, a pressure behind above that in front with its square.
pub fn compute_rows<'a>(
    cases: &[RingCase<'a>],
    speeds: &[f64],
    watch: &mut Watch,
) -> Result<RowsOutcome<'a>, AnalysisError> {
    let Some(first) = cases.first() else {
        return Err(AnalysisError::BadInput("the rows of blades"));
    };
    if speeds.is_empty() || !speeds.iter().all(|s| s.is_finite() && *s > 0.0) {
        return Err(AnalysisError::BadInput("the speeds"));
    }
    cases.iter().try_for_each(check)?;
    let ordered = line_up(cases)?;
    let which: Vec<usize> = ordered.iter().map(|o| o.0).collect();
    let own: Vec<RingCase> = ordered.into_iter().map(|o| o.1).collect();
    let mut passages = Vec::with_capacity(own.len());
    for case in &own {
        passages.push(Passage::new(case, watch)?);
    }
    let joining = Joining::new(&passages);
    let mut points = Vec::new();
    for part in speeds {
        for p in &mut passages {
            p.speed = part * p.case.speed;
        }
        points.extend(line(first, *part, &passages, &joining, watch)?);
    }
    let mut notes = Vec::new();
    let mut rows = Vec::new();
    for (n, p) in passages.iter().enumerate() {
        notes.extend(p.notes.iter().map(|t| format!("Row {}: {t}", n + 1)));
        rows.push(RowSeen {
            case: which[n],
            blades: p.case.blades,
            speed: p.case.speed,
            radius: p.outline.tip / PER_MM,
            tip_speed: p.outline.tip * p.case.speed.abs(),
            cells: p.region.mesh.fluid,
        });
    }
    Ok(RowsOutcome {
        points,
        rows,
        bodies: (joining.bodies.iter())
            .map(|(row, b)| own[*row].bodies[*b])
            .collect(),
        skins: joining.skins,
        notes,
    })
}

/// The points at one speed, each begun from the one before.
fn line(
    first: &RingCase,
    part: f64,
    passages: &[Passage],
    joining: &Joining,
    watch: &mut Watch,
) -> Result<Vec<RowsPoint>, AnalysisError> {
    let duties: Vec<Duty> = match &first.pressed {
        Some(gas) => {
            let slower = |behind: &f64| {
                let over = behind - gas.pressure;
                gas.pressure + over * if over > 0.0 { part * part } else { 1.0 }
            };
            let all = gas.behind.iter().map(slower);
            all.map(|b| Duty::Against(gas, b)).collect()
        }
        None => {
            let density = first.fluid.density;
            let all = first.flows.iter().map(|q| q * part);
            all.map(|q| Duty::Flow(q, density)).collect()
        }
    };
    let Some(begin) = duties.first() else {
        return Ok(Vec::new());
    };
    let mut march = March::new(passages, begin);
    let mut out = Vec::with_capacity(duties.len());
    for duty in &duties {
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let agreed = march.point(duty, watch)?;
        out.push(whole(first, part, agreed, passages, joining));
    }
    Ok(out)
}

/// All rows at a point as one machine.
pub(super) fn whole(
    first: &RingCase,
    part: f64,
    agreed: Agreed,
    passages: &[Passage],
    joining: &Joining,
) -> RowsPoint {
    let (off, agree) = (agreed.off, agreed.is_good());
    let one = |(p, found): (&Passage, Found)| match found {
        Found::Gas(f, gas) => p.gas_point(&gas, f),
        Found::Liquid(f, _) => {
            let q = f.opening(FRONT).map_or(0.0, |o| o.volume_flow);
            p.liquid_point(q * f64::from(p.case.blades), &f)
        }
    };
    let mut rows: Vec<RingPoint> = passages.iter().zip(agreed.found).map(one).collect();
    // What was given it, not what the first cells made of it.
    for (r, given) in rows.iter_mut().zip(agreed.given) {
        if let Some(turning) = given {
            let hand = first.axis.dot(passages[0].way.on).signum();
            r.moments.comes = hand * turning * first.fluid.density * r.flow;
        }
    }
    let power: f64 = rows.iter().map(|r| r.power).sum();
    let (front, last) = (&rows[0], &rows[rows.len() - 1]);
    let rise = last.total[1] - front.total[0];
    let flow = front.flow;
    let gas = first.pressed.as_ref().zip(front.pressed.zip(last.pressed));
    let (mass, ratio, part_of) = match gas {
        Some((gas, (a, b))) => {
            let ratio = b.total[1][0] / a.total[0][0];
            let work = if a.mass > 0.0 { power / a.mass } else { 0.0 };
            let own = pressed::efficiency(&gas.gas, a.total[0][1], ratio, work);
            (a.mass, Some(ratio), own)
        }
        None => {
            let own = efficiency(power, flow * rise);
            (flow * first.fluid.density, None, own)
        }
    };
    let (on_skin, room) = joining.pictures(&mut rows);
    let walls = joining.walls(passages, &mut rows);
    RowsPoint {
        part,
        flow,
        mass,
        rise,
        ratio,
        power,
        efficiency: part_of,
        off,
        agree,
        rows,
        on_skin,
        room,
        walls,
    }
}
