# Flow over time

The engine: `kangal-flow/src/solve/{marching,pacer}.rs`, `read/means.rs`. The study's side:
`kangal-analysis/src/flow/{course,spectrum,far_noise,told_over_time}.rs`. In the document:
`kinds/{flow_carried,flow_steps}.rs` and `flow_course.rs`; rows in `flow_time_rows.rs`.

## Steps

Even ones, as many as typed; or each as long as its error allows (`FlowPace`).

* The error comes from how far the new velocities and forces lie off the parabola through the last
  three steps (the scheme takes unequal steps by its weights). Nothing is solved twice, and the
  rounds of the new step begin with the velocity on that parabola. The pressure is not carried on:
  the rounds end when the velocity stands, which hardly feels it in short steps, and steps that
  grow by half each time make a fault carried on up to twice as large. After a step that did not
  settle the rounds begin from it as it is.
* Velocities are judged over the cells that have moved since the start alone: a wake in a large
  still room would else count for nothing. Forces are judged by the largest of them.
* A step whose error is too large, or whose rounds do not come to rest, is thrown away. None is
  longer than the typed number of cells crossed, none shorter than a thousandth of the typed step;
  one that would have to be is taken and told.
* The moments of pictures and the end are met to the digit.

Held against known courses: eddies that die away, and the beat of a rod
(`cylinder-shedding-found-steps`).

## Means

From a time that is typed, or over the later half; each step counts with its length. Everywhere:
the mean flow, the root of the mean square of the pressure about it, and how strongly it swings at
one typed frequency (with weights that begin and end with nothing, so that no whole periods are
needed). These pictures stand before those of the moments (`Step::OF_ALL`, `Fields::moments`),
so the last step is still the end, from which other studies begin.

The film at a wall is the mean heat over the mean difference, not the mean of the quotients.

What is told beside: when the start has died, where that is later than the means begin; fewer than
40 steps or ten swings; how far the mean force may be off (means of pieces that grow until they
have nothing in common); which part of the energy of all that swings the cells see.

## Spectrum

Of the force and of the pressure at a place that is followed: even steps by straight lines, pieces
that overlap by half, at least eight, a window of Hann. The strongest tone is that whose lines
stand out of their neighbours; its force is the root of the mean square.

## Noise far away

For a stream around bodies. Curle 1955: a body small beside the wave is as loud as its force that
swings, `p = r·(dF/dt + c F/r) / (4 pi c r²)`. Of a slice of a long body the strips over which the
eddies go alike add their forces, strips with nothing in common their squares. The level, that of
the strongest tone, the power all around, and the frequency up to which the body is small.

## Not built

* Steps that are found, a place, a frequency and noise where walls move; fast gases over time.
* The forces of a flow handed over to the study of sound; walls that throw the noise back;
  large bodies, whose parts are heard one after the other.
* More than one place or frequency at a time.
* A push that makes an even start swing sooner.
