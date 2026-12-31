# The path file of a printer as beads

A printer with a nozzle gets a text file of moves (`.gcode`, `.gco`). File > Open and File > Import
read it as `Mesh.n`: the beads as they are laid, with the volume that came out. The code is
`crates/kangal-exchange/src/import/beads/`; it goes the way of an STL file.

## What is read

| Command | Taken as |
|---|---|
| G0, G1 | straight; E pushes the thread |
| G2, G3 | arc clockwise or the other way, by its centre (I, J) or its radius R; the end at the start is a full turn |
| G4 | waiting: S seconds, P milliseconds |
| G20, G21 | inch, mm |
| G28 | the axes named, or all, go to 0; no time is counted |
| G90, G91 | places absolute or relative, and the thread with them |
| M82, M83 | the thread absolute or relative |
| G92 | other numbers for the same place |
| M200 D | the thread is told by volume |

Every other G command, and M220 and M221 (speed and flow in per cent), are counted and named in the
notice. Other M commands heat, blow or tell, and are passed over. Which thread is used comes from a
remark `filament_diameter`; without it 1.75 mm is taken, and the notice says so.

## Choices

* **Thread drawn back is owed.** What is pushed again after it makes no bead, or each travel would
  leave a drop.
* **G90 and G91 after M82 or M83.** Machines differ in whether they change the thread too. Here they
  do; the notice says so when a bead hangs on it.
* **Height** is the step down to the next lower height at which something was laid, or to the plate.
  A path that rises while it lays keeps the last height found.
* **Section**: a rectangle with two half circles, `w = S/h + h (1 - pi/4)`. Where that is less than
  the height, the bead hangs in the air and is drawn round.
* **The mesh** is one closed skin for each straight bit, scaled so that its area is that of the bead.
  So the volume measured on the mesh is that of the thread, although the bits overlap at corners. It
  is a picture and a measure, not a solid. More than 100 000 bits are not drawn; the notice still
  tells their volume and time.
* **Time** has no speeding up and slowing down in it, which counts on short moves.

## Not there

The heat along the path and stresses bead by bead (a study would have to keep the path), beads as
cubes of a Printing study, tool changes with several materials, writing such files.

## Known answers

`beads/tests.rs`: four beads of 40, 20, 40 and 15.708 mm by hand, 10.823768 mm³ in all as 5.3 mm of
thread, widths 0.523977 and 0.425733 mm, 4.883670 s; the volume of the mesh; arcs by centre and
radius; inches, offsets and remarks.
