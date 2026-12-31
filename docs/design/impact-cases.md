# Drop Test and Impact

Two study kinds on the engine of [impact.md](impact.md): `StudyKind::Drop(Fall)`
and `StudyKind::Impact(Hit)`, with a common `Blow` (way, friction, yielding,
breaking, time, moments kept).

* **Drop Test**: everything falls onto a hard floor. The computation starts just
  above it with the speed of the fall. It takes no restraints.
* **Impact**: one body flies against the others, which can be held, or
  everything flies against a hard wall that stands just in front of it, or
  against the bodies that are named as shields.
* Metals yield as in the [nonlinear case](nonlinear-case.md)
  (`engines/behaviour.rs`), always with balance on the deformed shape.
* Time without a number: a drop, or a flight against a wall, ends when it is
  clear of it for two passes of a wave, after forty at the latest; a body
  against others is followed for forty.
* Bodies are solids. Sheets and tubes that fold: the Thin Part Blow study
  ([walls-in-a-blow.md](walls-in-a-blow.md)).

* **Friction may fall with speed** (`Blow::sliding`): the number for fast sliding, and how
  soon it is reached. Both come from tests; none is proposed.
* **Bodies touch themselves** (`Blow::itself`): for folding tubes and sheets.

## Results

A step is a moment, `at` in ms: seconds would show as zeros. Results and the card
begin with the moment of the largest stress (`Values::telling_step`). The largest
stress is that over all steps in time, not only the kept ones; the force is the
mean between two of 400 points of the history. The chart shows the energy of the
motion, of elastic strain, and what was taken for good.

The verdict of the engine and the energy that is off are kept (`BlowQuality`) and
shown in Results and in the report: always as an amount, as a part of what was
given, and when. The reasons are in impact.md, "Quality".

## Checked against

* A steel bar that falls on its end: the front of the wave carries density times
  speed of sound times speed of the bar, times the area; it leaves the floor after
  the wave ran up and down.

## Ways, turning, loads

* The way is an axis or three numbers (`Blow::along`), for a fall on an edge or a
  corner. The floor is square to it, or slanted (`Fall::floor`, the way out of it).
* `turns` about an axis through the centre of mass of all that flies.
* An Impact study takes loads and the weight. Without a table they act from the start at once, so
  a load that would rest on the part counts nearly twice at its first swing. A
  load of turning is not taken: it is meant for a body whose turning is held up.
  A Drop Test has the weight and nothing else.

## Loads and supports over the time

`Item::over_time` of a load is here a table of factors on it, by the second
(`engines/impact/courses.rs`); two rows with one time are a jump. A Displacement takes
such a table too, which begins with 0: its faces go there and may pull or press. One
without a table that asks for a displacement is refused, since it does not say when.
Loads of strength show the table only in a blow: other studies have steps with a
course of their own.

## Rigid bodies and heavier elements

`Blow::rigid` lists bodies by id, chosen in the study and not at the body: a body that
is rigid here may be the one that is looked at in the next study. All rigid is refused.
`Blow::added` is the part of mass small elements may get; the notes say what each body
got.

## The force through a filter

Curves of measured blows are read through the filters of channel classes, and a
computed force has peaks between two points of the history that no gauge shows.
`Blow::filter` tells the force also through the filter of class 60, 180, 600 or 1000
(`kangal_response::channel`: twice through a filter of second order, forwards and
backwards, so nothing is shifted). The history then has ten points in each period of
the class, and is thinned to 400 afterwards: the plain force by means, so its push
stays, the filtered one by its largest. The plain force is always drawn beside it.

## Let go from a turning body

`Hit::thrown` (`Thrown`: way of the axis, a point of it, turns a minute) takes the
place of speed, way and own turning: what flies turned about that axis until the
start. The engine gives every node `w x r`, so a piece leaves with the speed of its
place and goes on turning, as it does in truth. The stress it had from turning comes
with the state it starts from (below). A tool out of its chuck and a guard that comes
loose are bodies that are not joined to anything. A piece *of* a body, such as a blade
of a fan or a third of a grinding wheel, need not be a body of its own: see below.

* The axis is typed, or taken from the design (`commands/thrown_axis.rs`): a straight
  or round edge or a round face that is clicked, or an axis of an axis system or a
  reference line from a list, since the view of an analysis does not draw those. It
  is copied into the typed rows, the way round kept, and does not follow a later
  change: a kind of study is copied freely and holds no names.
* Against a wall the wall stands across the way of all of them together. What turns
  about its own middle goes nowhere and is refused: it needs a shield, or pieces.
* `ImpactValues::left`: mass and distance from the axis of the middle of all that
  was let go. Their product is the unbalance left behind (g mm, as an Unbalance Response study
  takes it) and `m r w^2` the force that turns with it. The body is taken to have
  been in balance. An [Unbalance Response](unbalance-case.md) can take it.
  Equal pieces all round leave nothing, which is right.
* There is no rebound: what flies has no one way back.

## A piece that breaks off

`Thrown::piece` (`Piece`: a point, a direction, and for a piece said by its faces a
place on it). The body that turned is in one piece until the start; then what lies
beyond the plane is let go and the rest turns on. `ana_case_containment` is the same
Impact study, opened with half of a body breaking off (`StudySetup::containment`): a
click on a round face names the body and its axis (that of most of its round faces
until another is clicked), and of two bodies the other one becomes the shield.

* The plane is clicked, chosen from the axis systems or typed. For a piece said by
  its faces `commands/piece_rims.rs` finds where these faces end; of several ends the
  one nearest to the axis is where it breaks, so a blade clicked without its tip will
  do. Only what hangs together with the faces flies (`Meshed::beyond`). Like the axis,
  all of it is copied and does not follow a later change of the part.
* `engines/impact/apart.rs` takes the mesh apart along the sides of the elements and
  makes the piece the last body. Its mass is what was computed and stands in Results;
  smaller elements there bring it nearer to the plane.
* All that joints keep together with the body turned with it, up to a shield. Supports
  and joints that would stop what turns do not act, and a note names them.
* The state it starts from is that of the whole body. Without one the pieces start free
  of stress and then stretch by what the turning pulls: start fast wheels from a Static
  study with the turning in it.
* It breaks at once and in one place. How the crack ran, and whether more pieces come
  off by themselves, is not found; what breaks later is only what passes the strain
  given.
* Refused: a piece without a shield, a plane that leaves nothing on one side, faces
  without an end, and in the command a wall without a strain it breaks at.

## Bearings

A Shaft Bearing in an Impact study is a spring square to the axis of its seat, between
the seat and the ground, that lets it turn (`engines/impact/bearings.rs`). It holds the
place on the axis beside the middle of the seat, also when only a part of the seat is left:
the middle of half a bore goes round, and a spring there would push what is left far harder
than it turns. Its stiffness
is that at the speed of turning, its damping is not counted. `ImpactValues::bearings`
has the hardest push on each and when: that of the first moments, from the balance that
is gone and from the blow. How the shaft runs on afterwards is the
[Unbalance Response](unbalance-case.md). Without bearings what is left is free.

## Starting from a loaded state

A Drop Test and an Impact study take the state of a Static study on the same mesh
(`STARTED_FEED`; `engines/impact/before.rs`), worked out again as for the other
cases under load. Its displacements are those of every node at the start, and the
engine finds the stress from them. So a piece brings the stress of its turning, and
what a bolt holds together is tight.

* Only the state goes in. What holds and loads the bodies from then on is what stands
  in the blow: a piece that hung on its wheel in the static case is free here.
* A bolt pulls with its tension of the static case at the start (`Link::tension`) and
  gives way as its ends come together.
* The faces it presses together touch at the start without a push, since the static
  case has them just meet; the springs of the contact take it up in the first steps.
  The joint swings a little from that, and the bolts lose the little that the springs
  give way.
* A state with warmth is refused: the blow would take the lengthening for strain.
* The static case is linear: where it is above the yield strength, the blow starts by
  yielding.

## Shields

`Hit::shields` names up to eight bodies that should hold what flies, such as a liner
and the casing around it. With nothing named under Flies, everything but the shields
does. Each has its verdict; all together are through only when each is, else as the
worst of those that held. `engines/impact/shield.rs` reads the last
moment:

| Verdict | When |
|---|---|
| through | at least half of the places of a body that flew are on the other side |
| torn | an element of the shield broke |
| bulged | more than 0.2 % plastic strain is left somewhere in it |
| held | none of these |

A place is on the other side when its way crossed the shield as it was and nothing
of the shield as it is now lies ahead of it. This holds for a sheet, a ring and a
hood alike, and a dent is not taken for a hole. Of a shield that came apart only the
largest piece counts here: a plug is pushed along in front of what goes through.

* When more than 1 % of the energy at the start was taken for good in the last tenth
  of the time, the blow is not over, and the verdict says "so far".
* With nothing that breaks the shield can only bulge; a note says so.
* A shield whose stress never rose above that of the start was not reached: it has no
  verdict, and a note says why.

## Runs that broke down

An element pressed to nothing, or a motion without bound (`Ending::broke_down`), ends the
run with bodies that are anywhere. So nothing is judged by it: no shield, no rebound, no
unbalance left behind, no push on bearings or joints, and it gives no numbers to other
studies and design loops. Results and the report say that it is not usable, why, and
what may help (`ImpactValues::broke_down`). A run
that ends where a curve does (`BeyondCurve`) is right up to there and keeps its verdict,
"so far".

## What a shield tells beside its verdict

Each shield also has its largest plastic strain, the energy that took (J) and, once
elements broke, the largest opening: its area along the wall and its longest way across
(`kangal_analysis::Opening`). It is what is open from one side to the other, not the
elements that broke on one side alone.

How much energy went where is in the chart, as for every blow. For a first number
without a mesh there are the piece that flies against a sheet and the piece of a
turning body against a ring in the [hand calculations](hand-calculation.md).

## Welds, joints and glue

Results tells what each connection carried at the moment when that was most, in the
tables of a static case (`fastener_values` in `joint_rating.rs`). Welds are judged by
the same rules, against strengths under slow loads: most metals stand more under a
blow, so this is on the safe side. Bolts are not judged; their largest tension is
there. Glue says what is left of it, and the notes when it began to give way.

## Yielding and breaking

`engines/impact/strength.rs`. Each body breaks at the breaking strain of its material
(`Property::BreakingStrain`, true plastic strain), else at the one typed in the case. The
library has none: it depends on the size of the elements, so it is the user's.

Before both goes how the material breaks by the state of stress (`engines/breaking.rs`,
special-laws.md). A pull at which brittle parts break and the least step an element may ask for are
typed for all (`Blow::breaks_pull`, `Blow::breaks_step`). Bolts and welds break by the limits in their
connection (`BreakValues`, `engines/impact/breaks.rs`).

The result says what is off, and which way:

* one typed strain for several materials: the tougher breaks too soon, the more brittle too late;
* a material that does not yield here never reaches its breaking strain;
* the yield stress of a material without `Property::FastFlow` does not rise with the speed of strain:
  lasting strain too large, force too low;
* a curve that ends before the breaking strain: its last stress was held, force and energy too low.
  Without a breaking strain the run ends where the curve does (impact.md, "Failure");
* a body that went through itself or another one (impact.md, "Bodies in each other");
* the damping of a Shaft Bearing does not act. That of a strut or a damper is refused before
  the meshes are made.

## Pictures

The bodies are drawn as far as they moved (`Solved::flies`): with an amplified
deformation the flight would be amplified too. The user may type another number.

### Breaking

`engines/impact/broken.rs`: the skin of the solution has the triangles of all
moments, body after body; those that come up when an element breaks lie on no
face. Each step says which triangles are not there in it (`Step::hidden`), and the
pictures, the marks and the arrows leave them out. Largest values are those of
nodes that still have an element. A section or a surface inside is not drawn once
something broke, because the mesh still has the elements; a note says so.

* A place let go at a turning body has the speed `w r` across the arm
  (`flight.rs`); energy, unbalance and force of a bar let go are held against
  `m v^2 / 2 + J w^2 / 2` and `m r w^2` in `session_thrown_tests.rs`, and a sheet hit
  by a block slowly and fast is held and gone through.

## Not built

* A connector that is driven: it does not say how fast.
* A start that is first let settle: begin from a Static study instead.
* Friction by pairs of bodies: one number holds for all.
