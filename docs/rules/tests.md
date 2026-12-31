# Tests: what one is worth, and what a failed one tells

A test holds what somebody may rely on. It is worth as much as what it asks for: in the first full run before
0.1.1 about half of the failed tests asked for the wrong thing, and the others had found faults that
nobody had seen. Both cost the same time. These rules come from that run.

*Where and how:* [DEVELOPING, 5](../DEVELOPING.md#5-tests-where-and-how). *Known answers of studies:* [analysis.md](analysis.md).

## A test is written

1. **It has run before it counts.** A test that nobody has run is a draft, like the code it stands beside; the
   change says so. It is run once without the repair, or with the fault put back, and must fail for the right reason.
2. **The wanted number comes from outside the program:** a formula, a measurement, a count by hand. Its source and what it
   takes for granted stand above it. A number copied from the program's own answer only shows that something changed,
   and is called that (`…_stays`), never a known answer.
3. **The whole of the known answer is worked out**, for the very part that is computed: the loss at the entrance, the weight that is
   pushed along, the corners of a polygon that stands for a circle. Six of our tests had left one such term out.
4. **The bound says why it is so wide:** the error of the mesh, of the measurement, of rounding. It is set before the run.
5. **It asks for what must hold**, not for a place in a list, a count of icons, or the word a rounding decides.
6. **It asks twice where it can:** the balance beside the number, a finer mesh beside the coarse one, half the load beside the
   whole. Two states can agree by chance; three seldom do.
7. **It covers the siblings** of the fault: the other axis, the empty box, the mirrored part, inches.
8. **It looks for the refusal too:** what cannot be right must be refused, and the words are part of the test.

## A test stands alone

9. **No real site, no account, no person's folder, no clock.** Links, stores and folders are stand-ins from the first frame on.
   The time of writing is left out when two documents are compared.
10. **It does not hang on the order** or on what another test of the same program has set.
11. **It has an end.** A usual test takes seconds; one over 20 seconds goes to the slow ones. Every loop of a solver is counted,
    so a test that does not end is a fault of the program and is treated like a crash.
12. **It leaves nothing behind**: files, programs, records of recovery.

## A test fails

13. **First the question, then the repair:** is the program wrong, or the test? Answer it from outside, by hand or by another way of
    computing, not by what is quicker to change. The answer stands in the change.
14. **A wrong number weighs more than a crash.** Results a person relies on come first, then what is lost, then what
    is in the way, then words.
15. **Several failures are looked at together.** One cause behind many is the usual case: a single wrong line at mirror
    planes stood behind friction, channel and drum alike.
16. **A bound is never widened to let a result pass.** It changes only when the reason for it was wrong, and the comment says so.
17. **A test is ignored only with a reason in words**, and with a row in [KNOWN-FAULTS](../KNOWN-FAULTS.md) when the fault is
    the program's. Then the ability is refused, warns with its number, or stays out of the release. An ignored test is
    never the whole answer.
18. **What another change broke is not put right in silence:** a change of numbers stands on top of the changelog.
19. **A failure that comes and goes is a failure.** It is run until it is understood, never until it passes.

## A picture differs

20. Pictures are looked at one by one before they are renewed. "All of them changed" has a reason that is named first, and
    whatever that reason does not explain is a fault until somebody has seen it.

## When what is run

| When | What |
|---|---|
| While working | the tests of the change by name |
| Before a join | the crates it touched, and those that use what it changed |
| After several joins | everything once, on the joined tree: two right changes can be wrong together |
| Before a release | everything, the slow ones too, on the very files that go out; the known answers against the last release |
| Never | a release while a failed test has no answer to rule 13 |

A full run is written down with the version it ran on. "It passed before" counts only for the same files.

A trial by a person is not a test, and no test takes its place: [people.md](people.md).

## Guards

| Rule | Held by |
|---|---|
| 1 | review; the number of tests that ran is part of the note of a release |
| 9, no real site | the link of test builds reaches nothing (`kangal-app/src/site/mod.rs`) |
| 11, slow ones apart | the feature `slow-tests`; nothing stops an endless one yet |
| 17, a reason in words | `every_ignored_test_says_why` in `xtask` |
| all others | review |
