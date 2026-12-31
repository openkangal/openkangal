# Studies that answer each other

A current warms a bus bar, the warm copper has more resistance, and so it gets warmer still. A flow cools a wall by how warm the wall is, and
the wall is as warm as the flow lets it be. Such studies need each other's result. The result of the second one is led back into the first,
and Compute runs all of them round by round until what comes back no longer changes.

## The wire back

`Study::inputs` stays a graph without circles, so everything that follows the links still ends. What leads back stands in a list of its own,
`Study::back` (`analysis/back.rs`), and holds only while the study it comes from takes, directly or over others, a result of this one. When
that way is cut or the study removed, the wire back goes too. Studies that need each other are a ring (`Analysis::ring_of`); a study can be
in one ring with several wires back.

Only the temperatures of a Steady Heat study can lead back, into any study that takes temperatures and is not over time: a flow, and an
alternating field. Others are refused. Results over time would need every moment of the other study, and a study whose mesh follows
its result has no nodes to compare.

A film with **Compute the flow again until both agree** is a loop of its own inside the study of heat; a wire back switches it off, or the
same work would be done twice.

## Method

`kangal-loop` has the rounds (`agree.rs`), without knowing what a study is. With `x` what went into a round and `y = g(x)` what came out:

* The difference is `r = y - x`. What counts is the difference itself, never the step taken: with a small part of the change the step is small
  although nothing has settled.
* Its size on a wire is `rms(r) / S`, with `S = rms(y - zero)`. Temperatures are measured from that of the materials, not from 0 K, and
  count for 1 K at least. `S` is never less than a hundredth of the largest one so far.
* All agree when every wire moves by less than its limit (0.1 %). Where the values are taken as they came, or a fixed part of the change, what
  is still to come is judged too: with the rate `q` from one round to the next, `m q / (1 - q)` must be below the limit as well.
* The results kept are those of the last round.
* A difference that is no number, or a million times the first one, runs away. Values that went in before, to a part in a billion, go in
  circles. Both, and reaching the most rounds, are failures of all studies of the ring, with the reason: none of them ever has a result that
  looks finished.

The values of the next round:

| Way | `x` |
|---|---|
| As they came | `y` |
| A part of the change | `x + w r` |
| A part that is found | `w` from the last two differences (Aitken) |
| From all rounds before | below |
| Found when needed | as they came while less than 0.3 of the difference is left each time, else from all rounds before |

### From the rounds before

With `V` the columns `r_k - r_i` and `W` the columns `y_k - y_i`, newest first, `a` makes `|V a + r_k|` smallest and `x = y_k + W a`
(`agree/secants.rs`). Every wire is divided by its size and the root of its length, all columns by the sizes of the same round. The columns
are made orthogonal twice; one of which less than a hundredth is left tells nothing new and is left out with its `W`. 20 rounds are kept
at most, fewer for very many values.

Sources: U. Küttler, W. A. Wall, "Fixed-point fluid-structure interaction solvers with dynamic relaxation", Computational Mechanics 43
(2008); J. Degroote, K.-J. Bathe, J. Vierendeels, Computers & Structures 87 (2009); T. Spenke, N. Hosters, M. Behr, arXiv 2001.07947;
G. Chourdakis and others, arXiv 2109.14470.

## Running

`analysis_rounds.rs` runs a ring. The first round has no values yet: the first study is computed as if nothing came back, at the temperature
of the analysis, or with the temperatures of the last run when all wires back of the ring ask for that. When this leads nowhere, because the
mesh is another one or the values are far off, the rounds begin once more without them.
The progress tells the round and how far it still moves; the notes of every study of the ring tell the rounds, the last change, and what
part of the difference was left each time.

A ring is one job for a worker and one entry of the run list, under the name of its last study. Its stamps hold each other: that of a study
has those of the others as they are without any wire back, and the settings of all wires back of the ring.

## Warm conductors

An Alternating Field study takes temperatures too. Its bodies have one resistance and one magnetic law each, taken at the mean temperature of
the body over its volume (`engines/body_warmth.rs`); a body whose places are more than 20 K apart is named in the notes. That is exact
for thin bars and wrong for a skin that is much hotter than its core: divide such a body.

## In the window

On the study map a wire from the later study to the earlier one leads back; it is drawn like the others and does not count when the cards are
arranged. **Answered by** in the dialog of the earlier study has the same choice, with the limit, the most rounds, the way and the part.

## Not done

Pressure and gaps of contacts with heat, heat of friction, fields with the shape they bend, resistance place by place in a body, studies over
time in both directions, a kept sum on the wire, programs beside this one.

## Tests

`kangal-loop/src/agree/tests.rs`: a straight law with the rounds its rate says; twenty numbers of which three run away; a wire whose
resistance grows with its warmth, under a given current and a given voltage; plates on a spring up to where they snap; a loop with a tiny
part that must not count as settled. `kangal-model/src/analysis/back_tests.rs`: joining, cutting, files.
`kangal-commands/tests/analysis/session_answers_tests.rs`: a copper bar with a current whose temperature is that of a hand calculation.
