# Design note: blades in the stream

What a stream past the blades does to a wheel that swings
([wheel-response.md](wheel-response.md)): it damps each wave by its own part, may feed
some until the blades break (flutter), and carries the wakes of the vanes before it onto
the blades. Two loads of the Wheel Response study: **Blade Stream** estimates it from
strips of thin plates, **Wave Damping** takes a table from a test or another computation.

| Layer | Where |
|---|---|
| thin plates, rows of them, wakes, ringing | `kangal-response/src/stream/` |
| free motions with a stream | `kangal-response/src/round/own.rs`, `RoundModel::stream` |
| strips of the blade, its waves in the stream | `kangal-analysis/src/structure/wheel_response/{blade,stream}.rs` |
| loads, window, words | `blade_stream.rs` in the forms of `kangal-model`, `forms/wheel_response/stream.rs` in `kangal-cmd-analysis` |

## From force to damping

Everything goes with `exp(i w t)`. Blades count **against** the turning, each ahead of the
one before by the step `sg = 2 pi d / N`: above zero for a wave that runs with the turning,
below for one against it. Swapped, the waves that are fed would be told as safe.

`A_ab = u_aᴴ f_b` is the work on motion `a` of the forces that motion `b` causes, shapes
scaled to the modal mass 1. It goes into the equations of the wheel as `- A`. For one
motion the stream adds the part `-Im A / (2 w0²)` of the critical damping and moves the
frequency to `w0 (1 - Re A / (2 w0²))`. The damping of the study stays; that of the stream
comes on top. The table of Wave Damping stands in place of the damping of the study and
goes the same way: `A = -2 i (z_typed - z) w0²`.

The damping told is that of the free motions of the whole block of a wave, with the forces
of the turning: the zeros of the determinant of the equations, all drawn near at once and
kept apart (Ehrlich, Aberth), so that motions that lie close are not taken for one. Below
zero at any wave the swing grows by itself: this is said, and no peak is given at that
speed. The mean over all waves is what a blade does to itself; unequal sectors draw the
damping of all waves towards it.

## Thin plates

A strip is a plate along the stream, lengths in **half** chords `b`, `k = w b / W`. One
plate has the closed forms of Theodorsen (NACA report 496) and Sears. In a row the load
`g` over the chord solves

`-int g(xi) H(x - xi) dxi = v(x)`, `H(x) = K(x) - i k exp(-i k x) int_-inf^x K(t) exp(i k t) dt`

with `K` the sum of the whirls of all blades in closed form; the second part is their wakes
(the problem of Whitehead, R&M 3254). The part of the own whirl is integrated by hand, the
rest by 200 places; 24 functions carry the load, which holds to 1e-4 up to `k = 3` and well
enough to `k = 10`, where it is refused. The integral up to the plate is a sum of waves that
die out, so it needs no far limit. A step of 0 has no sum and is taken as 1 degree: a real
wheel then moves the whole stream in its pipe, which is not in it.

## From the blade to strips

The faces picked are cut at the middle radius of each strip, on the triangles of the mesh.
The main direction of the cut is the chord, its ends are front and back; down the stream is
front to back. The motion of the cut square to the chord is brought to a straight line:
sinking and turning. The speed is that through the wheel (which goes with the turning) and
`r W` less the turn of the stream ahead. A stream that meets the chord at more than 20
degrees does not stay on the blade and is refused, as is one faster than sound.

`A` is worked out at the frequency the motion has in the stream, by repeating; a motion
that falls below 0.3 of its frequency turns away without swinging (divergence).

**Wakes.** Behind `n` vanes a dent `u0 exp(-y² / (2 d²))` comes back every `t = 2 pi r / n`.
Its harmonic `m` is `2 u0 d sqrt(2 pi) / t exp(-2 (pi m d / t)²)`; square to the blade it is
a gust times `sin(a2 + b1)`, `a2` the angle of the stream ahead with the turning and `b1`
that of the chord against it. The dents lie along the stream ahead, which gives each strip
its phase. The forces go to the waves like those of Loads Around.

**Ringing.** In a gas a row rings at the steps `-w s / (r + Wt)` and `w s / (r - Wt)`,
`r = sqrt(a² - Wx²)`; close to them thin plates of an even stream say nothing. They are told
above 0.3 of the speed of sound.

## What the tests hold it against

* Theodorsen's and Sears' functions at `k` 0.1, 0.5 and 1; a row with 199 chords between
  its blades against one plate; the known lift of a steady row, `tanh(pi / 2) / (pi / 2)`
  of that of one plate at one chord (`kangal-response/tests/response/stream.rs`).
* An endless row at one chord and 45 degrees, nine cases, and what each blade does on the
  first: numbers of a program in another language, met there by a row of 15 plates solved
  without the sum.
* The two steps at which the tenth public cascade rings (NASA CR-4677): -26.93 and 117.12
  degrees.
* One motion with a given force: decay and frequency of the exact root.
* On a mesh: a flat blade by hand, twice the density, and the peak over the damping
  (`kangal-analysis/tests/structure/wheel_stream.rs`).

The tables of Whitehead himself were not compared.

## Limits

* Thin blades with little load, no bend, no gaps at the tip, a stream that stays on them and
  below about 0.3 of the speed of sound. It is called an estimate everywhere and never makes a verdict "safe".
* Flutter near stall and the friction in roots and shrouds are not in it; nor is the damping of a
  whole wheel in depth proven against a measured one.
* Wakes: only the part of the gust square to the chord; the vanes' own pressure field
  (gaps below half a chord) and the bend of loaded blades are not in it.
* One blade per sector. The flow of the gas itself with moving walls, and rows with one
  passage each, are not coded.
