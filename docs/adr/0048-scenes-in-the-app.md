<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0048: The app holds the open scenes, and the engine follows

Status: accepted, 2026-12-31. The desk and the copy in the engine are built, and the app opens,
shows, edits and saves every scene with them. The engine has no edits, no undo and no saves any more.
Changes point 2 of [ADR 0020](0020-commands-and-undo.md), and fills in point 10 of ADR 0046.

## Context

When this was decided, the engine held the open scenes and their undo lists. Soon it also runs code of the game (ADR 0046). A
crash of that code would take the scene along, up to five seconds of edits, and two engines would have to hand
the list to each other. `wrensmith_scene` has no Bevy, so it can work in the app.

A drag is the hard part. In a scene of 5,000 things, dragging all of them takes about 50 ms for each picture
that way ([#230](https://github.com/Vernum-Projecten/wrensmith/issues/230)): 29 in the command, 13 in the view that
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
     and asks again about anything newer, such as an edit that came just before.
   - While the person is asked about unsaved edits, agents wait with everything that changes a scene or a file. After
     two seconds they get the answer that the person is asked, and that they can ask again. So "do not save" keeps its
     meaning. Every window that asks says so to the desk, from before the question until its answer is carried out.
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
   things one answer has about 190 kB when they move and 340 kB when they turn, by calculation. The app only keeps
   the newest one, and the inspector shows its values.
   The state holds what the tool worked out, and never what the world holds. The view remembers the
   place and the parent that the scene gives each thing. The handles stand there, a drag starts there, and the places
   for a move that an agent asks for start there too. A press first puts the things and what they are in back there,
   and makes nothing again. So what a system of a game moved, before a drag or during it, never reaches the file. After
   a drag the things that it moved stand again where the scene has them. Time stands still in
   the edit view (ADR 0046, point 19), so a system that moves things by the clock does nothing there. One that moves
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
     same step of undo. Escape takes the copies away again. A copy into which an agent put something in the meantime
     stays, with that in it, because it is work of somebody else.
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
   come after the step of that drag, also when they are here before the engine said where the things are. When the person
   saves, takes something back or repeats it while the button is still down, the drag ends first, as if they let go. An
   edit does not end it. Closing the app waits for the end of the drag, and for every question that came before.

   **A half drag belongs to the person alone.** An agent can edit during a drag. What would write the half drag or take it
   back waits until the person lets go: a save, undo, redo, a step of the list, an answer about a file that changed,
   closing the scene, and opening another one in front. The later questions of that agent wait behind it, and nobody else
   does. After two seconds the agent gets the answer that a person is moving something and that it can ask again. Nothing
   happened then, and the drag goes on.
7. **A value inside a value that the file leaves out needs the engine.** For `translation.x` in a
   file without `translation`, somebody has to know the other two, and only Bevy's types do. The desk finds out before
   it runs the command, asks the engine for these values, and keeps later commands of that scene waiting.
   The question has a time limit, so an engine that hangs does not hold up the scene. Without an engine, or after
   that time, the command is refused with a code of its own, and the scene stays as it is. The app can then say "The 3D
   view has to run for this", and an agent can try again. A drag sets whole
   values, so it never asks. A step with a key asks where things come to stand. It waits up to ten seconds, and those
   behind it do not begin to wait anew. When the app ends, two seconds count for all of them together.
8. **No edit brings a scene into itself.** Before an edit that brings another scene, the desk follows all scenes from
   there: the open ones as they are now, and the others as their files are. That counts for the person and for agents.
9. **Another name, a copy and the trash are no steps of undo.** Point 5 of ADR 0020 plans a list of steps for files, and no
   part of the app has one yet. Until then each of them has a plain way back that a person knows: a scene gets its old
   name again in the same way, and a deleted one comes back from the trash of the system. They never go into the list of
   a scene, as point 7 of ADR 0020 says. The desk gives a scene its new name, so an open one keeps its steps and its
   unsaved edits. The scenes that use it follow: in an open one that is a step, and a closed one is written. Before that
   the desk checks that each of them can be written. When one fails all the same, the others get their text from before
   back and the scene keeps its name. One that another program changed in between keeps that. When the computer stops in
   the middle, some of them can have the new name already, and the same rename once more repairs that. Nothing is
   deleted for good: a system without a trash for the file deletes nothing, and the app says so.

## When something ends

| What ends | What is lost |
| --- | --- |
| The engine, at any time | Nothing of the scene and its undo list. In a drag, the movement since the last state |
| The app | At most the edits of the last five seconds, as now, and a drag that goes on |
| The connection, or a change that does not fit | Nothing. The engine gets the whole scene again |

## What it costs, and how we know

- Measured on 2026-12-31 on an Apple M5 Pro with macOS, in release builds, with a view of 2560 by 1600 in a scene of 5,000
  things. Each drag took five seconds, with 120 places of the pointer a second. Both programs ran twice, in the order
  before, after, after, before, with three drags each time. The load of one minute was between 5 and 9.

  | Things that move | Pictures a second, before | After | Pointer to picture, before | After |
  | --- | --- | --- | --- | --- |
  | 1 | 113 to 116 | 114 to 116 | 14 to 19 ms | 16 to 17 ms |
  | 1,000 | 63 to 80 | 104 to 115 | 27 to 33 ms | 17 to 23 ms |
  | 5,000 | 20 to 23 | 74 to 102 | 75 to 86 ms | 23 to 29 ms |

  The time is the middle one of a drag, from sending a place to the first picture that has it. With 5,000 things the
  slowest picture came after 96 ms, and before the change after 244 ms. Letting go of them takes 49 to 63 ms until the desk
  has the edit. The window of the app and the inspector are not in these numbers.
- "Before" is commit 1e91b0f, and "after" is 46082c57. For "before" the same drag ran against the old commands of the
  engine, which are gone, so nobody can run it again on a newer commit. The times of letting go and of undo end at another place in the two programs, so they are not compared.
- Q-6 asks for 60 pictures a second on an M1. Nobody measured one, so that is open.
- Somebody starts the measurement by hand (`drag_speed` in the tests of the engine). It judges nothing, because the numbers
  belong to the computer and to what else runs on it.
- Putting the things back happens once at the press and once at the end. In a release build at a load of 33 to 38, an
  earlier and slower way of it took 14 to 21 ms at the press and 15 ms at the end with 5,000 things.
- A drag no longer runs a command for each picture. The command runs once, at the end.
- The scene is in memory twice.
- A single edit gets one way over the socket more, for an agent and for the inspector alike.

## What happens to the code of today

- `wrensmith_scene` stays, and gets a way to hand on a change and to follow one.
- `disk` of the engine moves to `wrensmith_desk` with its tests: saving, watching, recovery, waiting for saves,
  and the refusal to close. Done. The engine has no code any more that opens, keeps, watches or writes such a scene.
- `EditScene`, `Undo`, `Redo`, `SaveScene`, `KeepWork`, `ListThings` and the others about the document leave the
  protocol and become questions to the desk. The messages of point 2 take their place. Done with version 2 of the
  protocol. An engine that speaks another version is not let in, and the app says so. Their types stay in
  `wrensmith_link`, because an agent asks the desk the same things.
- The tools in the view (#93) keep their arithmetic and stop running commands. Done.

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

- **A command for each picture of a drag:** it is what we had, and it was too slow with 5,000 things.
- **Only the end of a drag goes to the app:** simpler, but a crash then loses the whole drag.
- **The app works out the movement:** it would need the place of each thing in the world, with parents and the camera,
  and that is Bevy's work.
- **The engine makes the document from its world:** then a system of the game could write to the file.
- **Descriptions of all types in the app, for point 7:** the app would have to fill in values as Bevy does, a second
  time. ADR 0046 keeps descriptions for the inspector. When they are there, we look at this again.
