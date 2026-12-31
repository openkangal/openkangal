# Thread table, concentric holes and the parked positions sketch

Design note for Hole and pattern usability: the thread tables, the concentric
hole, Point Definition by double-click, the object a pattern starts with and
the parked positions sketch.

## Thread standard

A threaded hole picks a size from a thin/thick pitch table: choosing M16
sets the thread diameter, the pitch and the hole (tap drill) diameter.
OpenKangal has the same for the metric, inch and parallel pipe series
([part-options.md](part-options.md) §3). The ISO metric series are shared with
Thread/Tap ([thread_tap.md](thread_tap.md)).

**Source.** The ISO metric coarse series: nominal diameters of ISO 261 and the
coarse pitches of ISO 262, M1.6 to M64 (29 sizes). The tables are data in
`kangal-standard` (`thread`), written from the published standard's values, not copied
from any program, and re-exported by `kangal-model/src/thread.rs`. A new standard is a
new `ThreadStandard` variant and a new table; nothing else changes.

**Rules.**

- Tap drill = nominal diameter - pitch (M8: 6.75, M10: 8.5, M12: 10.25, M16:
  14). It is the minor diameter of the internal thread to within the rounding
  of the drill series. It is the hole's `diameter`, written once when a size is picked.
- The Thread rows are Standard (None or a series), Size (only with a
  standard), then the thread diameter, depth and pitch. Picking the standard
  chooses the size nearest the thread diameter the hole had; picking a size
  fills diameter, pitch and the hole diameter.
- Everything stays editable. Typing the thread diameter or the pitch leaves the
  table (`standard` goes back to `Custom`) because the values no longer name a
  size. Typing the hole diameter or the thread depth does not: the hole
  diameter is a separate row, checked against the thread (below), and the depth
  is not in the table.
- The size list shows the row whose diameter and pitch match the thread; a
  formula that drives the diameter or pitch to a value outside the table shows
  the nearest size.
- The thread is data only: no helical geometry.
- With no standard (None) a new hole's thread follows the hole diameter
  (`thread::custom_default`, the metric coarse size whose tap drill is
  nearest the hole: M10 x 1.5 in an 8.5 mm hole) until the user types its
  diameter or pitch or picks a standard; a redefinition keeps its values.

**A thread belongs to its hole.** `thread::in_hole` judges every thread,
of a table or typed, in the hole it is cut in:

| The hole | What is said |
|---|---|
| as wide as the thread or wider | refused: nothing is left to cut |
| more than a quarter pitch under the internal minor diameter | refused: the lead of the tap does not go in |
| under the internal minor diameter by less | a note, with the diameters that fit |
| over the pitch diameter, so that under 60 % of the thread is cut | a note |

A refusal and the last note name the hole and the tap drill. The Hole and
Thread/Tap refuse at OK. A file, a formula or a parameter may still give
such values: the hole is made and its feature carries the warning
`warn_thread_not_cut` (`build/thread_remarks.rs`; no shape is recomputed for
it), and a drawing leaves the arcs of the thread out. A warning does not
make a part count as not updated for a study.

A new hole starts with the values of the last one. Its thread is kept while
it goes with the diameter, so that several like holes follow each other
quickly. At another diameter (`thread::fitted`) it becomes the size of the
same standard whose tap drill the hole is, to a tenth of a pitch, or
Threaded goes off; the note row says which, and the last thread comes back
with its diameter. Typing a value of the thread, choosing a size or a screw,
or ticking Threaded ends this. Threaded ticked on a hole the kept values do
not go with starts from the hole. The thread depth is no deeper than a
blind hole until it is typed; one typed deeper is noted.

**A size that was chosen stays the size.** M6 may be set as a screw or as a
thread, before or after Threaded. Threaded ticked on a hole for an M6 screw
gives the M6 thread (metric coarse, or the fine one when that is the standard
of the thread) and its tap drill; unticked, the hole is again the one an M6
screw passes through, in the fit it had. A thread of a metric size gives its
name to `Hole::screw`, so this holds after a redefinition as well. A head type
chosen for a tapped hole is that of its screw. Another standard takes its size
nearest to the diameter chosen, and going back finds the first size again. A
diameter that was typed is no size: Threaded then starts from the hole.

**Stored.** `Thread.standard` (`ThreadStandard`), optional, absent for `Custom`.
The size is not stored as a name: `diameter` and `pitch` are always stored, so a
reader needs no table and the table can gain sizes without a format change.

## Concentric to a circular edge

The Hole dialog has a Concentric edge box. A circular edge or arc of the
solid (filter `SelFilter::PlaneOrCircle`: a plane or planar face, or a
circular edge) is accepted in any order with the face; the hole goes to the edge's centre.

The positioning sketch then holds, besides the point, a `Construction` circle
(or arc) linked to the edge by Project 3D Elements' machinery
(`LinkKind::Projection`, `sketch.links`) and a `Coincident` constraint between
the circle's centre and the point. The update recomputes the projected
circle at the sketch's place in the order, and the solver moves the point with
it, so the hole follows the boss when a dimension or parameter moves it.
Nothing about this is stored in the Hole feature: it is ordinary sketch data; the dialog finds the edge again from the link whose
circle centre is coincident with the point.

Limits: the edge must be parallel to the support plane (a tilted circle
projects to an ellipse, which the Sketcher has no element for; the dialog says
so before OK). Clicking a point in the Position box, or emptying the box,
lets go of the edge; the hole stays where it is. An edge made after the hole's
sketch cannot be used (it would depend on the hole).

## Point definition by double-click

Double-clicking a point element in the Sketcher (the hole's positioning point)
opens Point Definition with its H and V, measured from the sketch origin (the
`PointEdit` command, id `point_edit`; session `edit_point`, journal step
`EditPoint`, MCP tool `edit_point`). OK moves the point there, and the
distance dimensions that already hold it to the axes take the new values; a
point held by other constraints returns to where they put it. The create-time
dialog, Point by Using Coordinates, is unchanged.

## The object of a pattern

When a pattern, mirror or user pattern starts with no solid feature selected,
the Object box holds the last active solid feature of the body in work (the
Hole just made, the last pocket), not the whole current solid. Emptying the box
still copies the current solid. Redefining a pattern keeps its own objects.

## The parked positions sketch

User Pattern has an Edit positions sketch button. It returns
`Flow::EditSketch(positions)`: the session parks the dialog (as for the
Hole's positioning sketch, `session_park.rs`), the Sketcher opens on the
positions sketch, and Finish Sketch brings the dialog back with its values
and the new points. Unlike the Hole, the sketch existed before the command and
the pattern may not be complete yet, so nothing is written when parking
(`editing` stays as it was); the whole command, sketch edits included, is one
undo step on OK, and Cancel takes the sketch edits back with the dialog.
