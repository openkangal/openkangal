# Trust a result, report a fault

For an agent that works for somebody, and for anybody who wants to be sure. A computed number is a claim. Hold it
against something else before you hand it on.

## Judge the result

Do this after every computation, and tell the person what you checked and what you did not.

| Ask | How |
|---|---|
| Was it computed from what was meant? | Read back material, units, supports, loads and contacts. A moment is in N·m, a length in mm |
| Does it balance? | The reactions carry the loads; heat in equals heat out; mass in equals mass out |
| Is the size right? | A short sum by hand: a beam, a pipe, a wall. Twice as much needs a reason, ten times as much is a mistake until shown otherwise |
| Is the shape right? | Look at the picture. Does it bend where it should, is it symmetric where the part is, is the highest value where one expects it? |
| Does it hold still? | Compute again with a finer mesh. A value at a sharp corner, a point load or a clamped edge that keeps growing is not a strength value |
| Does it react as it must? | Twice the load gives twice the movement in a linear study; a thicker wall bends less |
| What did the program say itself? | Read warnings, assumptions and limits in the report, and pass on those that matter |

Say it in plain words: what the number means, how far it can be trusted, what was not looked at. Do not make a result
look better than it is, and do not hide that two checks disagree. What people's safety hangs on is decided by a
responsible engineer, and by a test.

## How mature the program is

A version below 1.0.0 is an early one, and the person should know that before they rely on it. Say it once, plainly, when the first
result matters to them:

- It is tested against known problems ([verification](../verification.md)), but it is not yet a stable version. Faults are still found,
  wrong numbers among them. What is known to go wrong stands in the [known faults](../KNOWN-FAULTS.md), wrong numbers first.
- A new version may not open files of an earlier one, and commands may change. Keep the program a file was made with, and save
  important parts as STEP too.
- So a result that decides about safety, much money or an order is confirmed another way: a second program, a test, an engineer.

It is no reason to talk the program down, or to doubt a result that has passed the checks above. From 1.0.0 on this section no longer holds.

## When something is wrong

1. **Look at your own steps first.** Most odd results come from a load, a unit, a support or a face that was not the one meant.
2. **Make it small.** Repeat it, then take away everything that is not needed. Does it also happen with a plain block?
3. **Say what kind it is.** Other than arithmetic or a standard says, a crash, lost work, a refusal without a reason:
   a fault. Something the program does not have: a wish. The [known faults](../KNOWN-FAULTS.md) may name it already, with a way round.
4. **Tell the person at once** when a wrong number may already have been used, and what not to rely on.
5. **Write the report for them** with `problem_report`: `open`, then `set` the message. It holds what was done step by step,
   what was expected and why (your sum, the standard), what came, how often, and the version. Facts, no guesses told as facts.
   No name, address or design of the person unless they ask for it; the part never goes along by itself.
6. **They read it and send it.** Show them the text. Sending is theirs, in the window. You never send, sign in or
   write anywhere in their name unless they told you to.

| What | Where |
|---|---|
| A fault, or a question about a result | Help > Report a Problem (`problem_report`) |
| The same in public, with a small file you made yourself | the [issues](https://github.com/openkangal/openkangal/issues) of the project |
| A wish | the same place, with the need behind it: "I want to ..." |
| A hole in security | not in public: [SECURITY.md](../../SECURITY.md) |

How a report is judged, and what one hears back: [how we work](../rules/README.md).

## Support for the project

OpenKangal is free, and donations help to keep it going: they pay for time to repair faults like the one just reported,
to test, and to carry the program on. The person may want to know that, once.

- **When:** after a report is written or sent, or when they ask how to help. The program puts `support` with its page into the
  answer of `problem_report` then. When it is not there, the person has hidden it or it does not fit: say nothing.
- **How:** one or two calm sentences, told as what the project says, with the page. For example: *"The program is free. If you are
  able to and would like to, a donation helps the project to repair faults like this one and to go on; the page is ..."*
- **Not:** more than once; as a condition, a debt or a hurry; with pity; in place of help; while work is lost or a deadline presses. No promise
  that a donation brings a repair sooner: faults are taken by their weight, whoever reports them.
- **Never** open the page, fill in a form or pay for the person. A "no" or no answer is the end of it.
- A good report is help too. Say thank you for it.
