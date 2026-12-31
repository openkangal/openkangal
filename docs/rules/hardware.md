# Fit for the hardware

New code is judged by the computers it runs on as well: a small laptop, many cores, a graphics card of any maker, or
none. And **the person says where a long computation runs; the program only advises.**

*How the card is used today:* [solving on the graphics card](../design/card.md). *Limits of time:* [people.md](people.md).

## Before the code is written

1. **Ask what kind of work it is**, and write the answer into the design note:

   | Work | Suits |
   |---|---|
   | The same few steps on very many cells, each reading only its neighbours: waves over time, grids, pictures | The card |
   | Large equations solved by iteration: strength, vibration, heat, pressure of a flow | The card from some size on |
   | Many jobs that do not need each other: load cases, faces, designs | All cores |
   | Much deciding and little counting: solids, sketches, files | One core, done well |

2. **Keep the numbers apart from the place that computes them.** A solver knows no card; it hands its work to
   `kangal_linsolve::place`, and only `kangal-card` speaks to one. So a new place can come without a new solver.
3. **No maker is asked for.** Nothing that runs on the cards of one firm only, and nothing that needs a card at all.

## The person chooses

4. **Every computation that can run in more than one place lets the person choose** the processor or the card, before it starts and
   where it is started, not only deep in the options. An agent and a macro set the same row.
5. **Our proposal stands beside the choice and gives its reason**: the size of the task, the memory it needs and that there is, the
   time expected in each place. It is marked as a proposal. What nobody has measured is said to be a guess.
6. **The proposal never decides against the person**, and what they chose is kept for the next time. Who does not want to be
   asked chooses "as proposed" once.
7. **A place that cannot do it is still shown**, with the reason: no card, too little memory, not built for this study.
8. **No silent change of place.** When the card fails, the result is still computed on the processor, and both the
   message and the result say so, with the reason. The result always says where it was computed and how long it took.
9. **The person's computer stays usable:** cores and memory have a limit they can set, and Cancel works in every place.

## Before it counts as done

10. **The same answer in every place**, within the bound told for the study, held by a test that runs without a card too.
    The card counts with fewer digits; what makes up for that stands in the design note.
11. **Room is asked for first**, then taken. Too little ends in a sentence or in the slower way, never in a crash.
12. **It is measured, small and large, on a quiet computer**, with the opening of the card counted in. The note names the computer.
    A card that is slower than the processor for a size is not proposed for it.
13. **It is tried once each** without a card, with a built-in one, and with a card whose memory is too small. What we have no
    computer for is said in the note and in the [known faults](../KNOWN-FAULTS.md).
