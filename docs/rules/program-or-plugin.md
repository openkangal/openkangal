# Program, table, example, macro, plugin, or no

## The questions

Go down; the first *yes* ends it.

1. **Does it break one of our bounds?** Rights ([VISION.md](../VISION.md)), harm to people, a field with rules only
   licensed persons may work by, reading closed formats of others. **No.**
2. **Is it only data?** A thing on the market, a size of a standard, a material, a profile. **Table**: a row in the
   standard library or the materials when a public standard gives it; else a catalogue the person keeps
   ([market items](../design/market-items.md)). The program ships no data of makers.
3. **Can it be done today with the commands there are, by hand, in a few minutes?** A series of steps somebody repeats:
   **macro**. A good way to show what the program can do: **example** or a recipe of the guide.
4. **Does it serve several trades, or everybody in one trade the program has a workbench for?**
   A sweep, a gear pair, a bladed wheel, a pipe run. **Program**, if the four costs of
   [judging, step 12](judging.md) are bearable.
5. **Does it serve one product, one competition, one firm, one maker, or a trade without a workbench?** **Plugin.**
   In between: a maker of first sizes for a trade whose *studies* are here (motor, choke, antenna). The study is general and stays;
   the maker is a plugin, unless a second trade uses it too. Those in the program today stay until the owner decides on them.
6. **Does it need something a plugin cannot do yet?** The missing ability goes into the **program**, as a general one;
   the special thing stays a plugin. What plugins cannot do: [plugins, "Not built"](../design/plugins.md#not-built).
7. **Still open?** Begin as a macro or a plugin. Moving in later is easy; taking out is not.

## The test of the name

Say what it makes in one sentence without the name of the job. *"Sizes several wheels on one shaft for each other"* is a tool.
*"The dish of a ground station"* stays that dish whatever one says. If the sentence needs the job, it is a plugin.

## Cases from our own past

| Case | Place | Why |
|---|---|---|
| Sweep along any path, tubes and bars | program | every trade |
| Gears by module and teeth, with the distance to the mate | program, as standard parts | machines of all kinds; the sizes are a table |
| Bladed wheel for pump, fan, compressor, turbine | program | four machines, one shape; checked by known flows |
| First sizes of a whole small jet engine | **plugin**; today in `kangal-turbo` | one machine. The wheels it asks for are general and stay |
| Dish antenna, and the wave past an edge for it | plugin, moved out | one thing of one trade; its general half, waves on large bodies, stayed as a study |
| A part for one competition, with its rule book | plugin | the rules change each year and are not ours |
| Screws, bearings, profiles by standard | table | sizes, not behaviour |
| Motors, pumps and tubes of a maker | catalogue of the person | data of others; read from a file they own |
| A hole pattern one firm uses in each housing | macro; plugin when others get it with a dialog | done with commands there are |
| A gear drawn from a catalogue by blocks | example | shows how items drive a shape |
| Schematics and boards | no, for now | a field of its own; the owner decides on new branches |
| Reading the closed part file of another program | no | an open exchange format is the way |

## From plugin into the program

When people of a second trade use it, or three plugins carry the same piece:

1. Take the **general piece**, not the plugin: say its sentence without the job.
2. Write it anew as an operation and a command, with the whole [checklist](fitting-together.md#a-new-command). Code
   from outside needs the rights first.
3. The plugin calls the command and becomes smaller. Its id and its files stay, so parts made with it open and can be edited.
4. Say it in the changelog of both.

## From the program into a plugin

Only while nobody depends on it, or told as [updates.md](updates.md) says (from 1.0.0 on one version before):

1. The plugin is ready and tested before the command goes.
2. Parts made with the command open afterwards with their shape. A stored feature kind is not taken out of the format
   for this; only the dialog goes.
3. Command, words, help, icon, aim, tests, note and guide go in one piece of work, so nothing points to what is gone.

## What a plugin must keep

- **Absent, it breaks nothing.** It makes ordinary features; the document opens with the same shape and says which plugin is missing.
- Opening a document never runs a plugin.
- It asks only for the permissions it needs, and it is off until a person turns it on.
- Its ids begin with `plugin_<id>__`; it never takes the place of a command.
- It carries no data of others without the right to give it on.
- It has an example part, a test of its script and a page that says what it does not do.

Plugins stand in a repository of their own. In this one stand only the two that teach how to write one
([examples](../examples/plugins)).
