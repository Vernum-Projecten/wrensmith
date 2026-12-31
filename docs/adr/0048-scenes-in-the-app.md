<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0048: The app holds the open scenes, and the engine follows

Status: proposed, 2026-12-30. The desk and the copy in the engine are built, and the app does not use them yet.
Changes point 2 of [ADR 0020](0020-commands-and-undo.md), and fills in point 10 of ADR 0046.

## Context

The engine holds the open scenes and their undo lists today. Soon it also runs code of the game (ADR 0046). A
crash of that code would take the scene along, up to five seconds of edits, and two engines would have to hand
the list to each other. `wrensmith_scene` has no Bevy, so it can work in the app.

A drag is the hard part. In a scene of 5,000 things, dragging all of them takes about 50 ms for each picture
today ([#230](https://github.com/Vernum-Projecten/wrensmith/issues/230)): 29 in the command, 13 in the view that
follows it, 3.5 in making the edits. A way to the app and back for each picture would come on top.

## Decision

1. **A new crate, `wrensmith_desk`, holds the open scenes in the app.** It has no GPUI and no Bevy. It takes
   over opening, commands, undo, saving, the watch of the files, the recovery data and the refusal to close.
   It works on a thread of its own, so a large scene never holds up the window. The interface and the MCP server call the
   same functions, and nothing else changes a scene. Three rules came out of the reviews:
   - A question about a scene goes through the project that opened. So it never reaches a scene with the same name in the
     next project.
   - Closing the desk itself has no time limit, because that would decide about work of a person. The desk says which
     scenes are still to be written, and which edits could not be. The app goes on waiting or asks.
   - Closing throws away only the edits that the person was asked about. The desk names the scenes with their version,
     and asks again about anything newer, such as an edit of an agent in the meantime.
2. **The engine holds a copy without a list of undo.** Its view goes on reading a `Document`, as now.

   | From the app | What is in it |
   | --- | --- |
   | The whole scene | The text and the number of each thing, in numbered pieces of 1 MiB, because a scene of 16 MiB does not fit one message. An engine that misses one refuses the scene, and gets all of it again. For the start, another scene in front, and a new engine |
   | A change | The pieces of the document that differ, from version 7 to 8. It is the form in which a step of undo is kept, so a command, undo, redo and a file that changed all go the same way |

   | From the engine | What is in it |
   | --- | --- |
   | It shows version 8 | The app knows what the picture shows |
   | It does not have version 7 | The app sends the whole scene. A copy never guesses |
   | Problems, and what was clicked | As now |
   | The state of a drag, or a wish such as "copy these" | See points 3 and 5 |

3. **While you drag, the engine moves the things in its view only.** No command runs then. After each picture
   it may send the state of the drag: the numbers of the things with their place, turn and size. The desk asks for it
   with one question for each press in the view, and asks again when it has the answer, so nothing piles up. For 5,000
   things that is about 275 kB by calculation. The app only keeps the newest one, and the inspector shows its values.
   The state holds what the tool worked out, and never what the world holds afterwards. Time stands still in
   the edit view (ADR 0046, point 9), so a system that moves things by the clock does nothing there. One that moves
   them anyway changes only the picture.
4. **When you let go, the app makes one command of the last state.** That is one step of undo. Escape sends
   nothing and the things go back. Copies of the drag go too. The engine keeps its preview until the app
   says that the drag is over. That comes behind the edit, so nothing jumps, and it comes also without an edit. When an agent or a file changes the scene during a drag, that change goes into both at once, and
   the drag goes on with the things that are left.
5. **The app decides about every wish.** A drag counts only between a press and a release that the app itself passed
   on, because only the desk asks for one. It can set `translation`, `rotation` and `scale` of things in the scene in
   front, and nothing else.
   - A drag with Shift moves copies. The app says with the press whether Shift was down, and the engine goes by that and
     never by its own keys. Only then the desk takes a wish for copies, once in the drag. It makes them itself, in the
     same step of undo.
   - The engine has no message for "save this" or "change this file", so a system of a game cannot reach the file
     through the world. Hostile code in the engine can at most move or copy things during your own drag, and undo
     takes that back.
6. **When the engine ends in the middle of a drag, the app makes the command of the newest state it has.** The new
   engine gets the scene with it. You see the things where they were a picture or two before, the drag is over,
   and one undo takes it back. We do not go on with the drag, because the new view may stand elsewhere and the
   things would jump.

   **An engine that hangs counts as ended two seconds after you let go.** While the button is down, a missing answer says
   nothing, because the mouse may rest. When you let go, the app tells the desk, and the engine has two seconds for
   the end of the drag. After that the desk makes the command of the newest state and takes no later answer for this
   drag. When the engine wakes up, it gets the command as every other change, and shows what the scene has. When it does
   not, the app ends it as it does with every silent engine.

   **What the person asks after the release waits for the end of the drag.** Undo, redo, a save and every other question
   come after the step of that drag, also when they are here before the engine said where the things are. While the
   button is still down, they end the drag first. An edit does not, so an agent can work during a drag.
7. **A value inside a value that the file leaves out needs the engine.** For `translation.x` in a
   file without `translation`, somebody has to know the other two, and only Bevy's types do. The desk finds out before
   it runs the command, asks the engine for these values, and keeps later commands of that scene waiting.
   The question has a time limit, so an engine that hangs does not hold up the scene. Without an engine, or after
   that time, the command is refused with a code of its own, and the scene stays as it is. The app can then say "The 3D
   view has to run for this", and an agent can try again. A drag sets whole
   values, so it never asks.

## When something ends

| What ends | What is lost |
| --- | --- |
| The engine, at any time | Nothing of the scene and its undo list. In a drag, the movement since the last state |
| The app | At most the edits of the last five seconds, as now, and a drag that goes on |
| The connection, or a change that does not fit | Nothing. The engine gets the whole scene again |

## What it costs, and how we know

- The first step is the measurement of today, in a release build: 1, 1,000 and 5,000 things dragged. The same
  after the change, for Q-6 (60 pictures a second) and Q-10 (100 ms). It becomes a test at night.
- A drag no longer pays the 29 ms and most of the 13 ms for each picture. The command runs once, at the end. That we
  reach 60 with 5,000 things is an expectation until it is measured.
- The scene is in memory twice.
- A single edit gets one way over the socket more, for an agent and for the inspector alike.

## What happens to the code of today

- `wrensmith_scene` stays, and gets a way to hand on a change and to follow one.
- `disk` of the engine moves to `wrensmith_desk` with its tests: saving, watching, recovery, waiting for saves,
  and the refusal to close.
- `EditScene`, `Undo`, `Redo`, `SaveScene`, `KeepWork`, `ListThings` and the others about the document leave the
  protocol and become functions of the desk. The two messages of point 2 take their place.
- The tools in the view (#93) keep their arithmetic and stop running commands.

## Tests that decide

- The engine is ended before, during and right after a drag, in the middle of a save and while a scene is sent.
  Each time the text, the steps and the numbers in the app are the same as without the crash, apart from the end of the
  drag.
- For random edits, undo and files that change, the copy in the engine equals the document after each version.
- A system in the engine moves and removes things while a scene is saved and during a drag. The file has none of it.
- An engine that hangs gets the question of point 7. The command is refused in time, and the next one runs.
- An engine that hangs in a drag. The newest state is the command two seconds after the release, and a late answer
  changes nothing.
- An engine asks for copies in a drag without Shift, or twice, and gets none.
- An agent and a person edit in turn, and one list has both.

## Reasons not to take other ways

- **A command for each picture of a drag:** it is what we have, and it is too slow with 5,000 things.
- **Only the end of a drag goes to the app:** simpler, but a crash then loses the whole drag.
- **The app works out the movement:** it would need the place of each thing in the world, with parents and the camera,
  and that is Bevy's work.
- **The engine makes the document from its world:** then a system of the game could write to the file.
- **Descriptions of all types in the app, for point 7:** the app would have to fill in values as Bevy does, a second
  time. ADR 0046 keeps descriptions for the inspector. When they are there, we look at this again.
