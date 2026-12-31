# Design note: several holes, both ends, play, own threads, the list

- **Code:** `crates/kangal-model/src/doc/hole_more.rs` (`HoleMore`,
  `HoleRules`), `crates/kangal-model/src/hole/more.rs`,
  `crates/kangal-model/src/{hole_list,thread/own,thread_tap/more}.rs`,
  `crates/kangal-standard/src/thread/taper.rs`,
  `crates/kangal-cmd-part/src/commands/{hole_more,hole_places,hole_list}.rs`.
- **Builds on:** [part-options.md](part-options.md) §3,
  [thread_tap.md](thread_tap.md).

## 1. Several holes by clicks

One Hole has a hole at every point of its positioning sketch
(`Hole.all_points`). While **Several holes by clicks** is on, a click on the
face adds a point and a click into a hole removes it. Element numbers of a
sketch are never used again, so what later features took of one hole stays
with it when another goes. A click on another face is refused: a feature
stands on one face, and a second Hole says so in the tree.

## 2. Ground, head, far end

- **Clear the Ground Flat** (`more.flat`): a cylinder of that diameter is cut
  down to the lowest place of the ground within it, square to the hole; the
  hole and its head count from this flat. On a plane leaning by b the flat of
  radius R lies R tan b under the point and takes pi R^3 tan b. On the crown of
  a tube of radius A it lies A - sqrt(A^2 - R^2) deep. The ground is tried
  at 64 places of the rim, and the lowest is searched on to 1e-9 of a turn.
  A hole that runs out of the material at its point is refused: the next
  ground that way is the far side of the part.
- **Head under the Face by** (`more.under`): added to the depth of the head; a
  countersink gets a cylinder above its cone.
- **Recess at the Far End** (`more.far`): a counterbore or countersink where
  the axis leaves the material. It is refused for a blind hole and when it
  meets the head. Where the far face is not square to the axis the recess runs
  out by its own radius, so no lip stays.

## 3. The play of printed holes

A printer makes round holes too small, by about the same amount whatever their
size. `DocState.hole_rules.play` is that amount for the whole part. It widens
the cut hole and every recess; the values stay as typed, and the dialog says
"5.5 + 0.3 = 5.8 mm". A thread, a tolerance and a taper are made to size.
Every Hole's update key holds the play, and the session compares it beside the
features (`Session::built_play`), so a change cuts all of them again.

## 4. Threads

- **Taper pipe thread** (`ThreadStandard::PipeTaper`): 1 in 16 on the
  diameter, 55 degrees. The table holds the gauge length; the dialog says where
  the thread has its size and the diameter at the end. The hole is drilled
  round.
- **Threads of the part** (`hole_rules.threads`): name; diameter; pitch; drill;
  angle, one to a line. Without a drill it is the diameter less the pitch.
  The hole keeps the values beside the name, so a file reads without the table.

## 5. One thread on several faces

`ThreadTap.more` holds more cylinders, all holes or all shafts, within 0.01 mm
of the first one's radius. Each starts at a flat end of its own face, the one
that looks as the first thread's end does when both ends are flat. `Build::
threads` holds one entry per face under the feature's number. A face the
thread does not fit is left out with a note.

## 6. The list

`hole_list::hole_list` reads the finished bodies, so copies of patterns count.
Cylinder faces about one axis with one radius that touch each other are one
opening; three quarters of the round must be there, else it is a rounded
corner. An opening whose face a Hole made takes what was chosen there, any
other what is measured. Equal ones (1e-3 mm) stand in one row.

## 7. Tests

`crates/kangal-commands/tests/part/session_hole_extras_tests.rs`, and the
tests in the files above.

## 8. Not built

- The turns of a thread as faces of the solid, and threads of several starts.
- A thread on a cone's face.
- Holes at many points of a round face.
- A warning for a wall that is too thin beside a thread.
