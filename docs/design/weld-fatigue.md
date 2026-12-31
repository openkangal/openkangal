# Design note: Weld Fatigue

How many loads a weld stands until it cracks at its toe or from its root. A described kind
([../patterns/study-kinds.md](../patterns/study-kinds.md)) on `kangal_fatigue::weld`, from the
stresses of a static or combined case; nothing is solved again.

## Method

- **Structural stress.** Right at a toe the stress of a mesh has no limit. It is read on the plate beside
  it and carried on to the toe: at 0.4 and 1.0 of the thickness, at 0.4, 0.9 and 1.4, at 0.5 and 1.5 for
  coarse elements, or at 4, 8 and 12 mm on the edge of a plate (`HotSpot`).
- **Classes.** 100 MPa for steel plates welded through and 90 for fillet welds that carry load, slope 3, at two
  million cycles, up to 25 mm: read in TNO 2025 R12616, tables 2.1 and 2.2, which quote Niemi,
  Fricke and Maddox (2018) and Hobbacher. They hold a stress raised by 1.05 through misalignment. Other
  metals: a class of one's own. The class of shear (80, slope 5 to 1e8) stands in EN 1993-1-9, table 8.5,
  and in the IIW recommendations of 2008, table 3.2-2 (100 welded through; aluminium 36 and 28). The exponent for thicker
  plates is that of their table 3.5-1: 0.3 beside plates welded on, 0.2 with the toe ground and for butt welds, as in
  EN 1993-1-9, table 8.3. On the edge of a plate they ask for 0.1; the study leaves the thickness out there.
- **Curve** after EN 1993-1-9 or the International Institute of Welding (`Weld`); with a table of loads the one for
  loads that vary. The mean stress does not count.
- **Two shares, one sum:** the normal stress across the weld and the shear along it, each by its own curve.
- **The reserve** is the least of all places of all toes and roots, wherever most of the life is used: across and along a weld have other
  slopes, so the two can stand apart, and then the line is named. Where nothing is damaged the place with the least reserve is the weakest.

## Roots

A Weld Root (`forms/weld_root.rs`, `kangal_fatigue::weld::Root`) is a seam that is not welded through.

- **Force, not stress.** Each mm of the seam carries a force and a bending about its line. They come from the pieces of a weld between
  bodies (`JointDetail::Weld`), so never from the peak of the mesh; or a force is typed for each mm of the plate and shared by its seams.
- **Throat.** The shortest way from the root to the face of a seam with equal legs `h = a sqrt 2`: `a + w / sqrt 2` with the depth `w`
  welded through on its side while `w <= h`, else `sqrt(h² + w²)` (J. Maljaars and others, International Journal of Fatigue 175, 2023). Of
  two seams each has half of what is welded through.
- **Stress** (EN 1993-1-9, chapter 5): the size of the force across the seam over the throat, plus `6 m / a²` from bending, which is taken
  to add; and the shear along it. Classes 36 and 80 (table 8.5, details 3 and 8), slopes 3 and 5. With two cases the range is that of the
  vector of the force across, whatever way it turns.
- **The way a seam runs** is taken from the pieces beside each one, since a stored solution does not hold it. Round a sharp corner the piece
  there runs half way between.
- The picture does not show roots; they stand in the table and the chart.

The judgement of a Connection itself (its Repeats) stays: even loads from nothing to full, no safety. This study adds tables of loads, a second
case, safety, rules and what is welded through.

## Decisions

- **The toe is a line of the mesh.** A Weld Toe stands on two faces or more: the first is the plate, the others the weld
  or what is welded on. The sides of the skin triangles they share make the toe (`Plate::toes`), so nothing
  depends on how an edge was drawn. They must be faces of one body.
- **Each node of the toe** is judged with its own direction across. A place counts as on the plate while it is
  no further from it than a fifth of its distance to the toe; else the node is left out and counted.
- **The picture** shows each value on the plate as far beside the toe as it was read.
- **Elements** larger than the way of reading allows are said, with their size.

## Limits

- A result that judges only toes, or only roots, says so.
- A bonded connection that is no weld gives no force for each mm: type it. Typed forces hold no bending, and belong to one case.
- Between two cases the loads only go there and back.
- The classes are those at room temperature. A note says so when a case that goes in is known to be warmer than 70 °C (`warm.rs`).

## Tests

`kangal-fatigue` (`weld/toe_tests.rs`): the toe between a plate and a wall, a straight stress carried on, life, shear and reserve by
hand. Through the window (`session_weld_fatigue_tests.rs`): a pulled plate with a block across it.
