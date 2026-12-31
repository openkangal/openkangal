<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# Design note: Curves of a sketch as features

- **Status:** Output Feature and Profile Feature in the MODIFY group of the
  Sketcher (`kangal-cmd-sketch`, `commands/sketch_output.rs`).

## What they are

An output is a **Join of sketch elements** (`Reference::Element`), named
`Output.n` or `Profile.n`, in the geometrical set in work, the last one, or a
new one. Nothing else is stored, and the curve is
shown, hidden, coloured, edited and deleted like every other curve. For this a
Join takes single sketch elements beside whole features (`operations::input`),
which it also does when it is made in the surface workbench.

- **Output Feature** makes one feature per element.
- **Profile Feature** makes one of all: the picked elements and what they are
  joined to end to end, or only the picked ones. Check connexity (on) and Check
  tangency (off) are those of the Join.
- **Leave them out of the sketch's own profile** (on for an output, off for a
  profile) makes the elements construction elements, which no feature on the
  sketch takes. The output takes them all the same.

Pad, Pocket, Shaft and Groove take a planar curve as their profile already
(part-options.md), so several features can use several parts of one sketch.

## Not built

- Points: every tool that takes a point takes the point of the sketch itself.
- An element deleted in the sketch leaves its output with an error that names
  what is lost; the output is not deleted with it, as other features may use it.
