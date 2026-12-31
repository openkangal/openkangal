# Design note: Frame

Bars and round pipes, drawn as solids and computed as beams: struts, racks, frames of
profiles, runs of pipe, piles. The beams themselves, how open sections warp and how bars give way
sideways: [shells-and-beams.md](shells-and-beams.md). How the kind is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

## From a solid to a bar

* A solid is a straight bar when a direction runs along all of its faces but those of two
  flat ends. The directions tried are those of its straight edges, seams
  included; of several the one it is longest in counts. Ends may be cut at an
  angle up to 80 degrees.
* The section is meshed on one end and looked at along the bar. Area and second
  moments are sums over the triangles; twist constant, shear centre, warping
  constant, shear areas and shear stresses come from Saint-Venant's and Vlasov's
  equations on triangles with six nodes, without contraction across the bar
  (`kangal_shell::meshed_section`).
* Largest shear stresses leave out the sharpest twentieth of the outline: in an
  inner corner without a round they have no limit.
* Warping is left out where it dies out over less than the size of the section:
  in solid and closed ones, in angles and tees.

* The bars of a Frame feature are known from node to node: axis and section are taken
  from the uncut bar, whatever its ends look like, and bars that meet are joined
  without a connection ([frame.md](frame.md), "In the frame study").

## Bent and tapered bars

A solid that is no straight bar of one section, or shorter than five widths, is
walked through from each of its flat faces (`thin/bars/way.rs`):

1. Cut square to the way, go to the middle of the cut, turn as on an arc
   (`d' = 2 (t·d) t - d` for the chord `t`), repeat; then on by half the smaller side
   of the section, until another flat face is met. The longest walk counts.
2. The line is cut into 24 even pieces, or 24 for each quarter turn, 96 at most. Its
   points go to the middles of cuts square to it, three times.
3. Each piece is a straight even beam with the section in its middle. Sections that
   agree within 0.5 % are one, that of the first end. `z` of the section is carried
   along without twist.

It is refused when the area changes by more than 20 % from step to step, when it is
shorter than five larger sides, when an end is more than 5 degrees off square to the
line, and when the bar found misses more than 2 % of the volume: then it has holes, lugs
or branches. A small hole across that misses less is not noticed. Sides that slant by
more than 5 degrees are told of.

In a bend with a radius below 20 heights the stress along the bar follows Winkler
(`kangal_shell::Section::bent`); below 1.5 heights it is refused. An open section that
changes or bends along the bar is refused when it is twisted, and for buckling: beams do
not know how it warps there.

## Sections by their sizes

The list Bodies of the study gives a bar another section than the drawn one: I, channel,
tee, angle, box, tube, rectangle, round, all with sharp corners. It is turned about the
line and set beside it. The line stays that of the body, loads act where its faces are.

## End hinges

End Hinge lets the end of a bar turn about one direction, bend both ways, turn every
way, or slide along the bar, freely or against a stiffness. The end keeps its own point;
joints and restraints of its face take a second one there
(`kangal_shell::Hinge`), so it holds at rest, for frequencies and for buckling. A load on
the face of the end acts on the bar.

* A bar whose two ends both turn about its line is refused by name, and an end hinge
  where nothing is joined or held.
* Where all bars at one place let a turn go, the turn of the joint means nothing and is
  held. When their lines do not meet in one place the joint can move, and the study says
  that one bar should stay stiff.

## Pipes and bends

`thin/bars/{stretch,run,corners,pipes}.rs`, `kangal_shell::pipe`.

* A bar whose sides are two cylinders about one line is a pipe. A solid of cylinders and
  rings about one line, with two radii and two flat ends, is a run of pipe: its line is
  followed from end to end, straight stretches and bends. Beams go around a bend by 4
  degrees at most.
* A bent pipe goes oval under a moment and turns `k` times as much. The wall moves by a
  series of 12 terms along the section; its amplitudes follow from the smallest energy of
  stretch along the pipe, bending of the ring and the inner pressure that holds it round:
  three diagonals, solved at once. Straight pipes at both ends keep a short bend rounder:
  `max(1, k min(1, A (R/r)^b h^c))`, `h = t R / r²`, with a table over the arc (Kireev,
  Kireev and Berkovsky, SMiRT-22, 2013). Only the bending stiffness is divided by it
  (`Bar::soft`).
* The stress in a bend is worked out at 72 places around and on both skins, from the moment
  in the plane of the bend, that across it, the pull and the torque, with the `k` of a long
  bend, which is on the safe side for a short one. It is the elastic stress, not that of a
  pipe code with factors of its own.
* Two pipes of the same radii whose ends meet in a corner get a bend of the radius that is
  asked for. A corner that stays stiff is told in one line, with how many times the stress
  of a straight pipe a usual bend there would have: a stiff corner gives too large forces
  on the supports, which is safe, and too small a stress, which is not.
* A pressure on the bore is the pressure of the whole pipe. It gives the hoop stress (thick
  walled in straight pipes, that of a ring in bends), the free strain `-2 nu p ri² / (E (ro²
  - ri²))`, and a push `p Ai` on both ends of every beam: that cancels where the pipe goes
  straight on and is left at closed ends, at branches and around bends. The pull told is
  that of the wall. For buckling the push of what is inside counts with it (`Bar::inner`),
  so a pipe between guides goes sideways under pressure alone.
* Not there: a flange or a clamp near a bend makes it stiffer by an amount no open source
  gives (told); tees and branches are stiff; bellows; supports with a gap or friction; the
  softening of a bend that is closed by a large moment (up to a quarter, told with *Bends
  far*); pressure with *Bends far* is refused.

## In the ground

`thin/bars/ground.rs`. The soil beside a bar is a load of this kind on one of its sides.

* Every point under the surface has a spring across the bar for half of both its beams, and
  one along it. Beams are at most a tenth of `1/beta` long, `beta = (k / (4 E I))^(1/4)`.
* An even bed is linear and goes with everything the study looks for. Clay follows `p = 0.5
  pu (y / y50)^n`: soft clay in water `n` 1/3 up to 8 `y50`, stiff clay 1/4 up to 16, then
  `pu`; `y50 = 2.5 e50 D`, `pu = min(3 + w z / c + J z / D, 9) c D` (Matlock; Reese; as
  given by G. Kouretzis, Fundamentals of Foundation Engineering, 6.27). Below 0.01 `y50` the
  curve is straight.
* Rounds: the slopes of the curves are springs, their rest a force; a step is halved until
  the forces off balance along it fall to 0.8. The curves never fall, so there is one state.
  Settled at 1e-6 of the largest force. Without rest after 40 rounds the study says how much
  of the loads the ground holds.
* The turn of a bar about itself is held at one point under the surface.
* Not there: sand, layers, groups of piles, soil that only pushes, loads that come again.

## Joints, restraints, loads

* Bonds of the analysis join bars stiffly: the end of one to the place of the
  other's line across from it; two that lie along each other all along, so that strips of
  two materials bend as one; others where their lines come nearest. The way between is a stiff arm. Other connections are refused.
* A restraint holds an end as it would hold its face: `d · (u + θ × r) = v` for
  every `r` in it. Elastic supports may lie on any face. Two bars that are both
  held right where they are joined are refused, unless both are clamped.
* Loads stand on any face. They are cut into small pieces and put on the two
  points beside each, with the moment about the line. A bar has 16 beams or more,
  so an even load is met to about half a percent.
* Whether held ends keep an open section flat is asked, because no face says it.

## Sea Waves

`kangal_float::train` has the water under an even low wave (Airy) in water of any depth, and what
it does to a metre of a round bar (Morison): `d/2 Cd D |v| v + d Cm pi D^2/4 a`, with the parts of
speed `v` and change `a` across the bar, so that bars may stand, lean or lie. `thin/bars/waves.rs`
cuts the bars between the ground and the still water into 400 stretches each and puts the pushes
on their beams.

One wave meets all bars at one moment. `SeaWaves::settle` tries 360 places of the crest over the
length of the wave and comes nearer to the best by thirds: that of the largest push along the wave,
or of the largest moment about the ground; or the crest is typed. It is sought on the lines as
drawn, before bends are laid into the corners of pipes.

Refused: a wave that breaks (higher than 0.78 of the depth or 0.14 of its length), a bar in the
water that is not round or wider than a fifth of the wave, a rope. Left out: current, growth,
slamming, what steep waves do above the still water, bars that shelter each other, and the swing of
the frame. Known answers: the closed form of an upright pile (`kangal_float::pile`), push and moment.

## Bent far

With *Bends far* the loads grow in steps and the bars are followed
([shells-and-beams.md](shells-and-beams.md), "Bent far"). They stay elastic. Table and line of the
way are those of a thin part.

## Ropes

A list has the bodies; each is a bar or a rope. A rope is one element from joint to joint,
bends freely, never presses and hangs through under its weight. *Longer than drawn* is in
percent of the drawn length; below 0 the rope is tight before there is a load.

* It is held at its ends and loaded there, by its weight and by heat. A load or an elastic
  support on its side, a moment and the pull of a turn are refused with the reason. A body
  that hangs on it is joined by a bond, or the rope is cut there.
* Its table has the length without a pull, the pull at both ends and the sag off the straight
  line between two joints.
* Without *Bends far* a rope is refused: its stiffness is that of its sag. With it ends that are
  let go (End Hinge) are refused, and a rope is a straight body of one section.

## Pressed bars

The stresses of a study say nothing of buckling. `forms/frame/pressed.rs` compares the largest push in each bar with `pi² E I / L²` about its
weakest axis, and the study names the worst bar from 5 % of that on, with the advice to compute the buckling factors.

## Limits

* Bars of two materials are two bodies. The stress that peels the end of their bond is not
  computed.
* Joints have no size: where bars overlap their mass counts twice, and the stress
  in the joint itself is not computed.
* The picture shows the stress along the bars; tables and charts have the shear
  with it, as if the largest of both met at one place.
* The bearing load is refused; a side of a bar cannot be clamped.
* Frequencies and factors whose shape has more than eight half waves on one bar
  are less exact.

## Tests

`crates/kangal-shell/src/pipe_tests.rs` (softness, peaks, pressure, an L of pipe, a pipe
that goes sideways), `crates/kangal-analysis/tests/pipes.rs` (drawn bends and corners,
pressure, a pile), `crates/kangal-analysis/src/thin/bars/ground_tests.rs` (piles).

`crates/kangal-shell/src/meshed.rs` (square, channel, box against formulas),
`crates/kangal-analysis/tests/bars.rs` (cantilever, pressure, frequency, buckling,
joined bars, a post on a beam, a bar bent far, a rope), `tests/bars_in_full.rs` there (a quarter circle, a taper,
hinges and soft joints, two metals, an angle), `crates/kangal-shell/tests/hinges.rs`,
`crates/kangal-shell/src/bend.rs`, window:
`crates/kangal-commands/tests/analysis/session_frame_tests.rs`.
