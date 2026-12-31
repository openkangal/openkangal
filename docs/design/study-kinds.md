# Kinds of study

What a kind of study is stands in two places, one file each:

| Where | Holds |
|---|---|
| `kangal-model/src/analysis/kinds/<kind>.rs` | a `Kind`: name, command and icon, texts, the loads and restraints it takes, whether it must be held, the material values it needs, what it can take from other studies, sensors, limits of its settings, what of it goes into the stamp |
| `kangal-cmd-analysis/src/engines/<kind>.rs` | how it is computed: the case for `kangal-analysis`, and its numbers and fields |

Nothing else asks which kind a study is. The states, the tree, the dialogs, Compute and the report read the description.

## A new kind

1. A variant of `StudyKind` with the settings only this kind has, and its file under `kinds/`.
2. Its engine: `Engine::Mesh` when it is computed on a mesh, `Engine::Solutions` when it is made of other solutions alone.
3. The rows of its settings in `commands/study_rows.rs`, which the dialog and the report share.
4. Its command in `modules/analysis.rs` (`StudySetup::new(kind)`), texts, help, icon.
5. When its numbers are not those of an existing kind: a variant of `Values`, its sensors and tables.
6. The format description (`analysis_format.rs`).

## What must not change

A solution is kept with the stamp of what it was computed from. What `Kind::settings` and `Kind::reads_density` write goes into the stamp: a change
in it puts stored solutions out of date. So what a kind writes stays as it is.

## What a kind gives

`Kind::gives` lists the numbers that come out (`Given`: a name for files that never changes, a text, the quantity they are
held in, one or several), the fields a picture can show, and what the steps are at. `Study::number(id)` reads one. A block of a
graph, an agent or a table asks this list and never for the kind.

## Feeds

A study can take results of others: `Study::inputs`, each with the study it comes from, what travels, how often it counts,
which moment of a result over time, and for temperatures the one at which the part is free of stress. What a kind can take is
its list of `Feed`s; `analysis/graph.rs` holds the rules.

- The dialog of a study has a list for each result its kind can take, with the studies that have it. A study that would close
  a circle is not in the list; a file with a circle is refused. None is chosen by itself, not even the only one: the user
  connects studies ([study-map.md](study-map.md), "Open inputs").
- `Study from This Result` starts from the other end: it lists the kinds that can take the result of the current study and
  opens the dialog of the chosen one with the link made.
- The tree has a row below the study for each link, marked while the other result is not up to date. A study that is complete
  and only waits for others says so (`Status::waits`) and is no error.
- Compute takes what goes into the chosen studies along, in order, and leaves out what is up to date.
- The stamp of a study holds the stamps of the solutions that go in, so it goes out of date with them.

The residual stresses of a Printing study (`residual_stress`) go into a Static study and a Fatigue study
([additive.md](additive.md), "Into other cases").

## Under load

Buckling study and Natural Frequencies study can take a static case with its loads (`LOADED`). They do not read its fields: the engine
works the state out again on the same mesh, because it also needs what the joints do. The static case must not be refined, for
its solution then belongs to another mesh.

**Buckling.** The restraints and loads are those of the static case; the study has none of its own. All loads grow together, the
preload of bolts and press fits stays. Results lists the factors with what is left of their equations, and says at which factor
the material yields: when that is the smaller one, it decides. The shape has no size.

**Frequency with loads.** The restraints are the study's own; Study from This Result copies those of the static case.

## Temperatures

Steady Heat study (`StudyKind::HeatSteady`) and Heat over Time (`HeatOverTime`) have loads of their own and no restraints: Fixed
Temperature, Convection, Heat Flow, Radiation, Heat Source. The document keeps °C and W; the engine takes K and mW
(`engines/heat.rs`), pictures and dialogs show the user's unit of `Quantity::Temperature`. Bodies that are joined or touch
have one temperature where they meet, a bolt conducts along itself, a spring passes nothing.

A study without a fixed temperature, convection or radiation has no answer when steady: it is incomplete and says so.

**Into a static case** the temperatures go as strain (`engines/temperatures.rs`): the moment asked for, linear between two
kept ones, is carried to the meshes of the static case, which may differ, and each node gets the free strain of its material
between the temperature without stress (20 °C unless said) and its own. The material's expansion over temperature counts in
the stamp; its stiffness is that of the case's temperature setting. Such a case is computed as a structure, also with one
body. When its mesh is refined, the temperatures are carried to each finer one.

**Behind a static case** they go on into what is about that case (buckling, frequencies and responses under load,
`Analysis::warmth_behind`): the state is worked out with them. In a buckling case the warming grows with the factor like the
other loads, so a part that cannot grow has the factor at which its heat alone bends it.

**Into a study over time** they are the start.

**From a flow** a study of heat takes the films and the temperatures of the fluid at the walls (`film`); heat.md, "With a flow".

## Rotors

Rotor Dynamics study (`StudyKind::Rotor`) takes two restraints of its own: Shaft Bearing on a round seat (N/mm and N·s/mm across, the
same all round; other values at a higher speed are optional, evenly between) and Wheel, whose faces say which bodies are rigid. The axis is that of the first seat; the
others must lie on it. `engines/rotor/mod.rs` has the solids cut into beams (rotor-dynamics.md, "From solids"), follows the
motions from rest to the highest speed in 30 steps and keeps the critical speeds of the first order, the lines, the speed
from which a motion grows, and the shape at each critical speed at one moment of the whirl. The running speed is only
compared with, so it is no part of the stamp. Masses off the axis: [unbalance-case.md](unbalance-case.md). Yielding and
bursting by speed: [burst.md](burst.md).

**Driven more often** (`Speeds::also`): one more order besides once a turn. Its critical speeds stand in the table with it; the
first and the nearest critical speed stay those of unbalance. Bearings whose stiffness differs across and down, or that push
sideways as oil films do, are in the engine only.

## Flow

Flow through a Part and Flow around a Part make cells of their own (`Basis::Own`): they need no mesh of the analysis and no
material of the part unless heat runs through it. Their walls carry pressure and heat to other studies. See
[flow-case.md](flow-case.md).

## Fatigue

Fatigue study (`StudyKind::Fatigue`) is computed from the stresses of a static or combined case alone (`Basis::Solutions`), also a
refined one: it shares that one's skin and has no mesh. The factor of its link multiplies the loads. Each body gets the curve of its
own material at the temperature of the analysis: the S-N curve, or strain life with the cyclic curve. The mean stress is corrected
by the material's own data ([fatigue.md](fatigue.md), "Mean stress"), and a remark for each body says how. A
value the material lacks is named in the reason of the failure; nothing is estimated in silence. A study from solutions has no
input for a material: it has the one of the study its first solution comes from (`kangal-model/src/analysis/material.rs`), and
Analysis Material used on it gives it to that study. The file keeps the worst place
and, when the static case knows its error, the lives with stresses that much larger and smaller; if those lie on both sides of
the wanted life the result is called uncertain. Endless lives are stored as absent and drawn as 10¹², safeties end at 100.

How the loads come (`Repeats`): from nothing, reversed, to a part of them, as a **load spectrum** or a **history**, or on to a second
case. Spectrum and history use the table of the study (`Study::curve`): pairs of size and cycles per repeat in any order, or of
moment and factor, counted by rainflow; the step from one size of a spectrum to the next is not counted. Two more links are
optional: `second`, the other end of the cycle, and `constant`, stresses that are always there and are not multiplied when the
safety is asked for. All of them must stand on the same skin as the first case; else the case fails and names the one that does not.

**Load events** (`Repeats::Events`): loads of the form `load_event` stand in the study, each a table of states: how many times each of
up to four cases (`solution`, `second`, `third`, `fourth`) acts, and how often the event comes in one repeat. `EventsMeet` says what
they do to each other ([fatigue.md](fatigue.md), "Events"); a remark names the two that do the most at the worst place. A case an
event asks for and nobody chose is refused. All four, and `constant`, also take the stresses of thin parts that are not of plies and
of frames, on their skin.

**Notches** (`NotchRule`): the peak, or the stress a little below the skin ([fatigue.md](fatigue.md), "Notches"), with the length of
the material or a typed one. The remarks tell the length and where it comes from, how much of the peak counts at the worst place, the
life by the peak, and where the mesh is too coarse.

**Judged faces** (`judged_faces`, `engines/fatigue_places.rs`): the verdict goes by some faces only or leaves some out, with a
reach around them. It acts on the worst place, not on the pictures, and the lowest safety and life of the places left out are always told.

`Repeating::clean` leaves small turns out of a history; the remark says how many values are left and what share of the damage went.

`AsMade` lowers the curve by surface, size and the share of parts that reach the life (`kangal_fatigue::Factors`, the rules of
[fatigue.md](fatigue.md)); with strain life it lowers the elastic part only. The usual settings change nothing.

`AsMade::factor` is a factor of one's own on the endurance limit, above 0 up to 3: treatment, corrosion.

`Judging` holds the rules: the stress that counts, the mean stress, what holds below the last point of the curve, and what the
safety is a factor on. Usual is **by the material** (`engines/fatigue_rules.rs`): one that is brittle (`Material::is_brittle`,
[material-data.md](material-data.md)) goes by the largest principal stress, between two cases by the pull on the worst plane; every
other one by von Mises with a sign, between two cases by the shear on the worst plane, and by local strains by the pull on it. A
rule without an effect beside the others has no row and is refused in a file (`Judging::fitting`). A remark names what was used for each
body, what holds below the curve and beyond its tests, that alloys of aluminium, copper and magnesium have no endurance limit,
that a material with directions is counted as alike in all of them, and that one curve was used far from its temperature.

**Temperatures by place** (`warmth`, as in a Burst Speed study): places within 10 K are judged together at the temperature of the
hottest; the material gives its curve for each. Without them the temperature of the analysis holds everywhere.

The solution also keeps, for the worst place: the life over the loads; of a spectrum or a history the cycles with their share of
the damage (at most 40 rows, else sorted by size and mean), not on searched planes; and where two cases or a constant stress make the
directions turn, by how much (`LIFE_TURN`, a picture; `kangal_fatigue::turning`). Above 10 degrees at places loaded within twice the
worst one, a remark proposes a searched plane when von Mises or the largest principal stress counts.



Not built: welds by their notch class (the class curve of the material is used), creep together with fatigue.

## The window

A button of a load or a restraint is grey when no case of the analysis can take one, and names the case that is missing
(`Analysis::no_use_for`). With one that can, its dialog goes to that case.

The ribbon shows the groups of loads and restraints the current case can take: heat for a heat case, flow for a flow case. A group
of which it can take nothing stands behind the dots at the right end (`Session::ribbon_sets_aside`), where its commands work as
before. A tool among the loads that is none itself (Test Strip, Join Conductors) goes with its group; a group without loads or
restraints (Model, Mesh, Solution) always stands. Without a study the ribbon is that of a static one. Groups the user made are never
set aside.
