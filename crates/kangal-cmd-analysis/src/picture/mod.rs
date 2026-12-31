// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture of a result (docs/design/analysis-results-kept.md,
//! "Pictures"): from a solved study and what is to be shown
//! (`analysis::Picture`) to coloured triangles. The window, the report and
//! an agent all see what [`draw`] makes.
//!
//! `solved.rs` gathers what is known of a study's solution, `values.rs`
//! works out the value at every node, `surface.rs` cuts and divides
//! triangles, `colours.rs` holds the scale, `marks.rs` the labels,
//! `arrows.rs` the arrows, `room.rs` the inside of a flow, `conditions.rs` what holds and loads a part,
//! `scene.rs` the picture before and after it moves. `own.rs` works out a value
//! of one's own, `apart.rs` the difference to another mesh, `still.rs` takes the
//! movement as a whole away, `sums.rs` adds up over planes and bodies.

mod apart;
mod arrows;
mod colours;
mod conditions;
pub(crate) mod inside;
mod marks;
mod own;
mod probe;
mod room;
mod scene;
mod solved;
mod still;
mod sums;
mod surface;
#[cfg(test)]
mod tests;
mod values;
mod ways;

pub(crate) use apart::apart;
use apart::Theirs;
pub(crate) use arrows::Ground;
use arrows::Pointers;
pub(crate) use colours::Scale;
pub(crate) use conditions::{conditions, Conditions};
pub(crate) use marks::{peaks_of, Peak};
pub(crate) use own::{fault as own_fault, names as own_names};
pub(crate) use probe::Probe;
pub(crate) use scene::{Mark, Scene};
pub(crate) use solved::{warmed, Part, Solved};
pub(crate) use still::turned;
pub(crate) use sums::sums;
pub(crate) use values::{has_values, of_stress, values, Frame, Values};

use crate::analysis::{Against, AgainstHow, Arrows, CutAt, OwnValue, Picture, Shown, Support};
use crate::analysis_fields::Step;
use crate::analysis_state::face_of;
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use surface::Surface;

/// The colour of what is shown without a value.
const PLAIN: [u8; 3] = [176, 182, 192];
/// Two parts beside each other are this part of their size apart.
const APART: f64 = 0.25;

/// What the texts on a picture need.
pub(crate) struct Words<'a> {
    pub(crate) lang: Lang,
    pub(crate) format: &'a NumberFormat,
}

/// The text key of what is shown.
pub(crate) fn name_of(shown: Shown, own_axes: bool) -> &'static str {
    const STRESS: [&str; 6] = [
        "ana_show_xx",
        "ana_show_yy",
        "ana_show_zz",
        "ana_show_yz",
        "ana_show_xz",
        "ana_show_xy",
    ];
    const OWN_STRESS: [&str; 6] = [
        "ana_show_11",
        "ana_show_22",
        "ana_show_33",
        "ana_show_23",
        "ana_show_13",
        "ana_show_12",
    ];
    const GASES: [&str; 3] = ["ana_show_gas_1", "ana_show_gas_2", "ana_show_gas_3"];
    const ALONG: [&str; 3] = ["ana_show_x", "ana_show_y", "ana_show_z"];
    const OWN_ALONG: [&str; 3] = ["ana_show_1", "ana_show_2", "ana_show_3"];
    match shown {
        Shown::VonMises => "ana_show_von_mises",
        Shown::Tresca => "ana_show_tresca",
        Shown::PrincipalMax => "ana_show_principal_max",
        Shown::PrincipalMid => "ana_show_principal_mid",
        Shown::PrincipalMin => "ana_show_principal_min",
        Shown::Stress(i) if own_axes => OWN_STRESS[usize::from(i.min(5))],
        Shown::Stress(i) => STRESS[usize::from(i.min(5))],
        Shown::Safety => "ana_show_safety",
        Shown::Displacement => "ana_show_displacement",
        Shown::Along(i) if own_axes => OWN_ALONG[usize::from(i.min(2))],
        Shown::Along(i) => ALONG[usize::from(i.min(2))],
        Shown::Temperature => "ana_show_temperature",
        Shown::HeatFlux => "ana_show_heat_flux",
        Shown::Voltage => "ana_show_voltage",
        Shown::Current => "ana_show_current",
        Shown::Life => "ana_life",
        Shown::Damage => "ana_damage",
        Shown::FatigueSafety => "ana_fatigue_safety",
        Shown::PlasticStrain => "ana_plastic_strain",
        Shown::Speed => "ana_show_speed",
        Shown::Share => "ana_show_share",
        Shown::Mach => "ana_show_mach",
        Shown::Unburnt => "ana_show_unburnt",
        Shown::Gas(i) => GASES[usize::from(i.min(2))],
        Shown::Age => "ana_show_age",
        Shown::Felt => "ana_show_felt",
        Shown::FlowPressure => "ana_show_flow_pressure",
        Shown::WallShear => "ana_show_wall_shear",
        Shown::Film => "ana_show_film",
        Shown::CreepStrain => "ana_creep_strain",
        Shown::ContactPressure => "ana_contact_pressure",
        Shown::WornDepth => "ana_worn_depth",
        Shown::Form(f) => f.0.name,
        Shown::Own => "ana_show_own",
        Shown::Mesh => "ana_show_mesh",
        Shown::Part => "ana_show_none",
    }
}

/// What the scale of `picture` is called; a value of one's own as its owner
/// calls it, with its unit.
pub(crate) fn title_of(picture: &Picture, lang: Lang) -> String {
    let own = picture.own.as_ref().filter(|_| picture.shown == Shown::Own);
    let own_axes = picture.has_own_axes() && picture.shown.is_component();
    own.map_or_else(
        || tr(lang, name_of(picture.shown, own_axes)).to_owned(),
        OwnValue::title,
    )
}

/// The values `picture` shows at the nodes, before it is cut or held against
/// another study.
pub(crate) fn values_of(solved: &Solved, picture: &Picture) -> Option<Values> {
    let step = solved.fields.steps.get(picture.step)?;
    if picture.shown == Shown::Own {
        let on_nodes = own::on_nodes(solved, step, picture.own.as_ref()?).ok()?;
        return Some(Values {
            on_nodes,
            corners: None,
            what: Q::Real,
            is_size: false,
            small_is_bad: false,
        });
    }
    let frame = solved.frame(picture.axes.as_ref(), picture.system);
    values(solved, step, picture.shown, &frame, picture.each_element)
}

/// Is what `picture` shows known in the room of a flow alone?
fn is_in_room(solved: &Solved, picture: &Picture) -> bool {
    let has_room = || {
        let step = solved.fields.steps.get(picture.step);
        step.is_some_and(|s| s.room.is_some())
    };
    picture.shown.is_of_room() || picture.shown == Shown::Own && has_room()
}

/// Draws `picture` of `solved`; `other` is the study it is held against.
/// `None` when the solution has no such step or value.
pub(crate) fn draw(
    solved: &Solved,
    picture: &Picture,
    other: Option<&Solved>,
    words: &Words,
    on: Ground,
) -> Option<Scene> {
    let against = picture.against.zip(other);
    let still = |s: &Solved, step| picture.still.then(|| s.still(step)).flatten();
    let own_still = still(solved, picture.step);
    let solved = own_still.as_ref().unwrap_or(solved);
    let mut own = Layer::of(solved, picture)?;
    if let Some((held, other)) = against {
        let other_still = still(other, held.step);
        let other = other_still.as_ref().unwrap_or(other);
        match held.how {
            AgainstHow::Difference => own.subtract(solved, picture, other, held)?,
            AgainstHow::Beside => {
                let mut theirs = picture.clone();
                (theirs.step, theirs.against) = (held.step, None);
                let beside = Layer::of(other, &theirs)?;
                return Some(side_by_side(solved, own, beside, picture, words, on));
            }
        }
    }
    let scale = own.scale(picture);
    Some(own.finish(solved, picture, scale, words, on))
}

/// The two parts next to each other, in the colours of both ranges.
fn side_by_side(
    solved: &Solved,
    own: Layer,
    theirs: Layer,
    picture: &Picture,
    words: &Words,
    on: Ground,
) -> Scene {
    let mut scale = own.scale(picture);
    if picture.colours.range.is_none() {
        scale.widen(&theirs.scale(picture));
    }
    let (lo, hi) = solved.fields.skin.bounds();
    let size = hi - lo;
    // Along the shorter of the two horizontal sides, so both stay large.
    let along = if size.x <= size.y { DVec3::X } else { DVec3::Y };
    let shift = along * (size.dot(along) + APART * size.max_element());
    let mut scene = own.finish(solved, picture, scale, words, on);
    scene.join(theirs.finish(solved, picture, scale, words, on), shift);
    scene
}

/// The plane that cuts `picture` open. Speeds are seen on none but one, and
/// arrows and lines inside a body not without one.
fn cut_of(solved: &Solved, picture: &Picture) -> Option<CutAt> {
    let usual = || room::usual_cut(solved, picture.step);
    let followed =
        picture.arrows == Some(Arrows::Velocity) || picture.flow_lines > 0 || picture.grains;
    let needed = is_in_room(solved, picture) || followed && room::is_inside(solved, picture.step);
    picture.cut.or_else(|| needed.then(usual).flatten())
}

/// The faces of the skin of one study with their values, before colours.
struct Layer {
    /// What has a value.
    surface: Surface,
    /// What is shown without one.
    plain: Surface,
    values: Option<Values>,
    /// Is the whole part shown, so that its extremes are those of all nodes?
    whole: bool,
    /// Is there something without a value, which is left out? A value that is
    /// not a number stands for none: grains have a speed, the walls beside
    /// them have not.
    gaps: bool,
    /// Why something asked for is not in the picture.
    notes: Vec<&'static str>,
}

impl Layer {
    fn of(solved: &Solved, picture: &Picture) -> Option<Layer> {
        let step = solved.fields.steps.get(picture.step)?;
        let values = values_of(solved, picture);
        if picture.shown.has_values() && values.is_none() {
            return None;
        }
        let mut notes = Vec::new();
        if picture.each_element && values.as_ref().is_some_and(|v| v.corners.is_none()) {
            notes.push(solved.means_alone.unwrap_or("ana_note_averaged"));
        }
        let mut out = Layer {
            surface: Surface::default(),
            plain: Surface::default(),
            values,
            whole: picture.faces.is_empty()
                && picture.beyond.is_none()
                && picture.bodies.is_empty()
                && step.hidden.is_empty(),
            gaps: false,
            notes,
        };
        // The mesh still has the elements that broke.
        let broke = !step.hidden.is_empty();
        if broke && (picture.cut.is_some() || picture.beyond.is_some()) {
            out.notes.push("ana_note_broken_inside");
        }
        let cut = cut_of(solved, picture).filter(|_| !broke);
        match cut.map(|cut| out.cut_open(solved, picture, cut)) {
            Some(Some(())) => {}
            missing => {
                if missing.is_some() {
                    out.notes.push("ana_note_no_section");
                }
                out.skin(solved, step, picture);
            }
        }
        out.leave_gaps();
        out.limit(solved, step, picture);
        Some(out)
    }

    /// Leaves out the triangles without a value.
    fn leave_gaps(&mut self) {
        let own = &self.surface;
        let lacks = |t: usize| {
            let mut values = own.triangles[t].iter().map(|n| own.values.get(*n as usize));
            values.any(|v| v.is_some_and(|v| !v.is_finite()))
        };
        if (0..own.triangles.len()).any(lacks) {
            self.surface = own.only(&|t| !lacks(t));
            self.gaps = true;
        }
    }

    /// The skin of the part; only `faces` get values, when there are some.
    fn skin(&mut self, solved: &Solved, step: &Step, picture: &Picture) {
        let skin = &solved.fields.skin;
        let faces = &picture.faces;
        let all = Surface::of_skin(skin, step, self.values.as_ref());
        let shown = solved.parts.iter().filter(|p| p.is_among(&picture.bodies));
        let shown: Vec<_> = shown.map(|p| p.skin[0]..p.skin[1]).collect();
        let every = picture.bodies.is_empty();
        let seen = |t: usize| !step.hides(t) && (every || shown.iter().any(|r| r.contains(&t)));
        let taken = |all: Surface| {
            if every && step.hidden.is_empty() {
                all
            } else {
                all.only(&seen)
            }
        };
        let wanted = solved.faces(faces);
        if faces.is_empty() || self.values.is_none() {
            self.surface = taken(all);
            return;
        }
        if skin.faces.is_empty() {
            self.notes.push("ana_note_no_faces");
            self.surface = taken(all);
            return;
        }
        // Faces are numbered in each solid anew.
        let on = |t: usize| {
            let own = |(range, face): &(std::ops::Range<usize>, u32)| {
                range.contains(&t) && skin.faces[t] == *face
            };
            wanted.iter().any(own)
        };
        self.surface = all.only(&|t| seen(t) && on(t));
        self.plain = all.only(&|t| seen(t) && !on(t));
    }

    /// The part behind the plane of `cut`; `None` without the mesh.
    fn cut_open(&mut self, solved: &Solved, picture: &Picture, cut: CutAt) -> Option<()> {
        let (step, bodies) = (solved.fields.steps.get(picture.step)?, &picture.bodies);
        if step.room.is_some() {
            return self.open_room(solved, picture, cut);
        }
        self.surface = solved.behind(bodies, step, self.values.as_ref(), cut.plane())?;
        self.whole = false;
        Some(())
    }

    /// The bodies of a flow behind the plane of `cut`, and the fluid on it.
    fn open_room(&mut self, solved: &Solved, picture: &Picture, cut: CutAt) -> Option<()> {
        self.skin(solved, solved.fields.steps.get(picture.step)?, picture);
        self.surface = self.surface.behind(cut.plane());
        self.plain = self.plain.behind(cut.plane());
        self.whole = false;
        if is_in_room(solved, picture) {
            // Walls have no speed: they are only there to be seen.
            self.surface.values.clear();
            self.plain.append(std::mem::take(&mut self.surface));
        }
        if let Some(own) = room::section(solved, picture, cut) {
            self.surface.append(own);
        }
        Some(())
    }

    /// Takes away what is not beyond the limit, and closes what is left
    /// with the surface of the limit inside the part.
    fn limit(&mut self, solved: &Solved, step: &Step, picture: &Picture) {
        let (Some(beyond), Some(values)) = (picture.beyond, &self.values) else {
            return;
        };
        self.surface = self.surface.beyond(beyond.value, beyond.above);
        self.plain = Surface::default();
        if !step.hidden.is_empty() {
            return;
        }
        let Some(mut inside) = solved.level(&picture.bodies, step, values, beyond.value) else {
            self.notes.push("ana_note_no_inside");
            return;
        };
        if let Some(cut) = picture.cut {
            inside = inside.behind(cut.plane());
        }
        self.surface.append(inside);
    }

    /// Takes the values of the other study away.
    fn subtract(
        &mut self,
        solved: &Solved,
        picture: &Picture,
        other: &Solved,
        held: Against,
    ) -> Option<()> {
        let mut theirs = picture.clone();
        (theirs.step, theirs.against) = (held.step, None);
        let own_skin = &solved.fields.skin;
        let at_nodes = values_of(other, &theirs)?.on_nodes;
        let in_room = is_in_room(solved, picture);
        let known = Theirs::new(own_skin, other, at_nodes).filter(|_| !in_room);
        if let Some(known) = known.filter(|t| !t.is_same_mesh()) {
            // Another mesh: read between its nodes.
            let own = self.values.as_mut()?;
            known.take_from(&mut own.on_nodes, &own_skin.nodes);
            if !own.on_nodes.iter().any(|v| v.is_finite()) {
                // Nowhere on each other, or all in one plane.
                return None;
            }
            known.take_from(&mut self.surface.values, &self.surface.at);
            (own.is_size, own.small_is_bad) = (false, false);
            own.corners = None;
            self.leave_gaps();
            self.notes.push("ana_note_other_mesh");
            return Some(());
        }
        let theirs = Layer::of(other, &theirs)?;
        let (own, from) = (self.values.as_mut()?, theirs.values.as_ref()?);
        let same = self.surface.same_places(&theirs.surface);
        if !same || own.on_nodes.len() != from.on_nodes.len() {
            return None;
        }
        for (v, w) in own.on_nodes.iter_mut().zip(&from.on_nodes) {
            *v -= w;
        }
        for (v, w) in self.surface.values.iter_mut().zip(&theirs.surface.values) {
            *v -= w;
        }
        own.is_size = false;
        own.small_is_bad = false;
        Some(())
    }

    /// The scale of its colours.
    fn scale(&self, picture: &Picture) -> Scale {
        let Some(values) = &self.values else {
            return Scale::default();
        };
        let shown = if self.whole {
            &values.on_nodes
        } else {
            &self.surface.values
        };
        // Values of single elements reach beyond those of the nodes.
        let all = shown.iter().chain(&self.surface.values).copied();
        Scale::over(all, values, &picture.colours)
    }

    /// Adds arrows and the lines of a flow.
    fn follow(
        &self,
        scene: &mut Scene,
        solved: &Solved,
        picture: &Picture,
        scale: &Scale,
        on: Ground,
    ) {
        let step = &solved.fields.steps[picture.step];
        let ink = on.inks().moved;
        match picture.arrows {
            Some(Arrows::Velocity) => {
                let cut = cut_of(solved, picture);
                let cut = cut.or_else(|| room::usual_cut(solved, picture.step));
                if let Some(cut) = cut {
                    room::add_arrows(scene, solved, picture.step, cut, ink);
                }
            }
            Some(what) => {
                let pointers = Pointers {
                    what,
                    shown: picture.shown,
                };
                arrows::add(scene, solved, step, pointers, on);
            }
            None => {}
        }
        if picture.flow_lines > 0 {
            let of_speed = (picture.shown == Shown::Speed).then_some(scale);
            let count = picture.flow_lines;
            if picture.dye {
                room::add_dye(scene, solved, picture.step, count, of_speed, ink);
            } else {
                room::add_lines(scene, solved, picture.step, count, of_speed, ink);
            }
        }
        if picture.grains {
            room::add_grains(scene, solved, picture.step, ink);
        }
        ways::add(scene, solved, step);
    }

    fn finish(
        self,
        solved: &Solved,
        picture: &Picture,
        scale: Scale,
        words: &Words,
        on: Ground,
    ) -> Scene {
        let step = &solved.fields.steps[picture.step];
        // Light goes through the inside of bodies: without a value they are
        // drawn as edges, so that it is seen there.
        let see_through = picture.shown == Shown::Part && !step.ways.is_empty();
        let mut scene = Scene::default();
        scene.notes = self.notes.clone();
        if let Some(values) = &self.values {
            let places = marks::Places {
                skin: &solved.fields.skin,
                step,
                nodes: self.whole.then_some(&values.on_nodes),
                surface: &self.surface,
                high: solved.high.as_ref().filter(|_| {
                    matches!(picture.shown, Shown::VonMises | Shown::Safety)
                        && picture.against.is_none()
                }),
            };
            marks::add(&mut scene, &places, picture, values, words);
            let mut title = title_of(picture, words.lang);
            let how = picture.against.map(|a| a.how);
            if how == Some(AgainstHow::Difference) {
                title = tr(words.lang, "ana_difference_of").replacen("{}", &title, 1);
            }
            scene.legend = Some(scale.legend(&title, values.what, words.format));
            scene.scale = scale;
            if let Some(target) = picture.target.filter(|_| picture.shown == Shown::Safety) {
                scene.add_lines(&self.surface.line_at(target));
            }
            scene.paint(&self.surface, &scale);
        } else if !see_through {
            scene.cover(&self.surface);
        }
        scene.fill(&self.plain, PLAIN);
        if picture.shown == Shown::Mesh {
            scene.add_edges(&solved.fields.skin_at(step), step);
        }
        self.follow(&mut scene, solved, picture, &scale, on);
        if picture.outline || picture.beyond.is_some() || self.gaps || see_through {
            scene.outline = solved.outline(&picture.bodies);
        }
        scene
    }
}

impl Solved {
    /// The faces `on` stands on: the skin triangles of the body, and the
    /// number of the face in its solid.
    fn faces(&self, on: &[Support]) -> Vec<(std::ops::Range<usize>, u32)> {
        let of = |s: &Support| {
            let part = self.part_of(s)?;
            let face = face_of(part.solid.as_ref()?, s)?;
            Some((part.skin[0]..part.skin[1], face as u32))
        };
        on.iter().filter_map(of).collect()
    }
}
