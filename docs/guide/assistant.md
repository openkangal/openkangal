# Work with your AI assistant

You say what you need in your own words. Your assistant draws it in OpenKangal, checks it and shows you a picture. The result
is an ordinary part: you open it, measure it and change it by hand, with or without the assistant.

**What you need:** OpenKangal on your computer, and an AI app *on the same computer* that may start other programs. Such apps
have a setting named "MCP" or "tools"; MCP is the plug between the two. A chat in the browser or on the phone usually cannot do
it, and the browser version of OpenKangal cannot be connected.

## Connect it once

Send this to your assistant, with the place where your OpenKangal lies:

> Add an MCP server named openkangal to your settings. The command is `C:\OpenKangal\openkangal.exe` with the one argument
> `--mcp`. When it is there, call its tool `abilities` and tell me what it can do.

If it cannot change its own settings, paste this entry there. In this form every `\` is written twice; on Linux write the path as
usual, without `.exe`.

```json
{"mcpServers": {"openkangal": {"command": "C:\\OpenKangal\\openkangal.exe", "args": ["--mcp"]}}}
```

Restart the AI app if nothing happens. It is connected when the assistant lists sketches, parts, drawings, strength and more.

**You want to watch?** Start OpenKangal with `openkangal --mcp-port 8765` and give the AI app the address
`http://127.0.0.1:8765/mcp` instead of a command. The assistant then works in the window in front of you, and **Undo** takes
its steps back.

## Ask so that it works

1. **Say what it is for,** not only how it looks: what it holds, what it is fastened to, how it will be made.
2. **Give the sizes that matter, with units,** and add: *ask me when a size is missing, do not guess.*
3. **Go in steps.** The rough shape first, then holes and roundings, then the computation. Look at a picture after each step.
4. **Ask for named sizes:** *make width, thickness and hole distance parameters.* Then you change them later yourself.
5. **Let it check itself:** *show me the part from two sides, tell me its outer size, and name every step that failed.*
6. **Ask what it assumed** when it computes: the loads, what holds the part, the material, and whether a finer mesh gives
   nearly the same number.
7. **Save under a new name** before a large change, and start a new chat for a new part.

## Three to copy

They build on each other. We went through all three with version 0.1.1.

**Draw it**

> Make a clamp that holds a 25 mm tube to a wall, bent from 2 mm aluminum sheet, 30 mm wide, with two holes for M6 screws 70 mm
> apart. Ask me what is missing. Make the tube diameter and the thickness parameters. Run the sheet metal check and tell me
> what it finds. Show the part from two sides and save it as bracket.kpart.

**Find out whether it holds**

> Open bracket.kpart. The tube is pulled away from the wall with 300 N. Compute the largest stress and how far it bends. Say what
> you took as support, load and material, and compute once more with a finer mesh. Which peaks at the edge of a support are not
> real? Would the clamp hold twice the load?

**Give it to a workshop**

> Open bracket.kpart. Make a drawing with three views, the flat sheet and the dimensions a workshop needs, and save it as PDF.
> Write the flat sheet as DXF for the laser cutter.

The check in the first one is worth its line: from 4 mm sheet with the screws 60 mm apart, the same clamp looks just as good, but
its holes lie too close to the bends to be made.

## Keep in mind

- The assistant can be wrong and still sound sure. Before you make or load something, check the sizes and the result yourself:
  [how to judge a result](trust.md).
- What the assistant reads from your files may go to the company behind it. Do not let it open a part that has to stay secret.
- It works with your files on your computer. Keep a copy of what you cannot lose.
- OpenKangal has no AI of its own and needs none. Everything can be done by hand too.

Something did not work? [Tell us](https://github.com/openkangal/openkangal/issues/new/choose), with the words you wrote to the
assistant. How the connection works in detail, for whoever writes a script: [For agents and scripts](agents.md).
