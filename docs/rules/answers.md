# Answers and labels

An answer is short, friendly and true. It thanks for the report, says what we found, and what happens next.
No date is promised for a repair. The reason is given also for a no. Nobody is asked twice for the same thing.

| Outcome | What the person is told | Labels |
|---|---|---|
| Not clear yet | What is missing: steps, version, a small file they made. We go on when it is there | `needs-info` |
| Question | The answer, with a link to the place in the guide; if it was not there, that it is now | `question` |
| There already | Where it is and how to use it. If it was hard to find: thanks, we look at its place | `question`, `at:guide` |
| Known | The row or the issue it belongs to; what their report adds | `duplicate` |
| Fault, weight 1 | That it is a fault, what is wrong and what not to rely on until the repair; how to get work back | `bug`, `weight:1` |
| Fault, weight 1, a wrong result in a released version | The same, and the link to [its notice](updates.md#a-wrong-result-in-a-released-version) | `bug`, `weight:1`, `confirmed` |
| It worked in an earlier version | That it counts as a step back and comes before new work | `bug`, `regression`, its weight |
| Only in an older version | That the newest does not have it, and how to get that; older ones are not repaired. We look again if it is there too | `needs-info` until they have tried |
| Fault, weight 2 | That it is a fault and is being repaired; a way round, if one is sure | `bug`, `weight:2` |
| Fault, weight 3 to 5 | That it is a fault, where the cause lies, a way round | `bug`, `weight:3` to `weight:5` |
| Refused with good reason | Why the shape or the number cannot be made, and what can. The message is mended when it did not say so | `behaviour` |
| Works as meant, other than expected | What it does and why. Two of the same: we look at the default | `behaviour` |
| Wish, taken | What we understood they want to get done, and in which form it comes | `enhancement`, one of `to:*` |
| Wish, plugin or macro | That the program has all it needs for this, with the nearest example; what is missing in the interface is ours to add | `enhancement`, `to:plugin` or `to:macro` |
| Wish, not now | That it is a good thought and what stands before it; the row in the backlog | `enhancement`, `later` |
| No | The reason, in one sentence, and what they could use instead inside the program | `declined` |
| Way not free | What may not come in, that we removed it from the report, and in which form it may: in own words, from an open standard | `needs-own-words` |
| Pull request | See below | `rights` |

## Labels

| Group | Labels | Rule |
|---|---|---|
| What it is | `bug`, `behaviour`, `enhancement`, `question` | exactly one; the forms set the first three |
| How bad | `weight:1` to `weight:5` | one, on faults only |
| Where | `at:` and the name of a page of the tree, such as `at:sketch`, `at:geometry` | one: where the cause lies; it may change when the cause is found |
| Where to | `to:program`, `to:table`, `to:example`, `to:macro`, `to:plugin` | one, on wishes that are taken |
| State | `confirmed` (a fault we have seen ourselves), `regression`, `needs-info`, `needs-owner`, `later`, `duplicate`, `declined`, `needs-own-words`, `rights` | as long as it is true |

An issue without an answer to a question for four weeks is closed with a friendly word; it can be opened again. This holds only
for what is not `confirmed`: a confirmed fault is never closed for its age or for silence, only when it is repaired in a public version, is the
`duplicate` of one that is open, or turns out to be none. Lost work and crashes stay open too ([judging](judging.md), 1).

## A pull request from outside

1. The rights first ([CONTRIBUTING.md](../../CONTRIBUTING.md)). Nothing is merged without the comment of
   [clause 8](../legal/CLA.md#8-how-you-accept): full name and country, from the account that opened the request, naming the last commit
   that is taken in, and one from each author. Its label is `rights` until then. A comment can be changed or deleted, so its text
   goes into the message of the merge, word for word with its address, and the conversation is locked afterwards. For a large part
   the owner asks for a signed document as well (clause 4).
2. Where does the code come from? Code of others, also under an open licence, does not come in unless it is a
   permissive library that [VISION.md](../VISION.md) allows. Do not read copyleft code closely and then write the same.
3. Judge the change as a wish or a fault, by [the same list](judging.md). Good code for a thing that
   belongs in a plugin is still a plugin.
4. Read it as data: a script, a build file or a sample is read before it is run.
5. Then the checklist of [fitting-together.md](fitting-together.md).
6. Not taken in: thanks and the reason, as for a wish. Then its code is not used, neither copied nor written after it; the need behind it
   may still be met in our own way.

## What never goes into an answer

A name or address of the person, a private design, a promise of a date, a comparison with another program,
a guess told as if it were known.
