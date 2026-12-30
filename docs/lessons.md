<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Lessons from people who use another Bevy editor

[Jackdaw](https://github.com/jbuehler23/jackdaw) is another editor for Bevy games, and 33 people wrote
234 reports about it between March and December 2026. We read all of them with their comments on
30 December 2026, 145 open and 92 closed with three of a robot. The pictures and films in them were not
looked at, and neither were its pull requests. We use no code of it
([ADR 0041](adr/0041-no-jackdaw.md)), and we thank the people who wrote so carefully.

The numbers are the issues there. "Ours" is the issue here that has the lesson as a criterion.

## Work that got lost

| What happened | Numbers | What we do | Ours |
| --- | --- | --- | --- |
| The editor saved a scene that it could not read itself. One value made the whole scene empty, and nothing said so | 635, 333, 334 | Read each scene back before it replaces the old file, and name the line that is wrong | #95 |
| A drag showed a new place, and the file kept the old one | 356 | The scene is the only truth, and the view only shows it | #93 |
| A colour changed in the editor and never reached the file | 777 | Every change of a value ends in the file | #194 |
| Playing changed the open scene, or removed things from it | 778, 281 | Playing touches neither the scene nor its file | #97 |
| One save wrote 1,600 whole copies of a template, from 18,000 lines to 2.7 million | 452 | A copy that nobody changed adds nothing | #193 |

## Undo

This was the subject of 10 reports. Undo took back too much (112, 117, 128, 129), too little (85), the
wrong thing (57, 58, 110) or stopped the editor (134). People also want an earlier selection back,
because two minutes of clicking are gone after one wrong click (109). One action is one step, and a text
field has its own undo. Ours: #95.

## The 3D view

| What happened | Numbers | Ours |
| --- | --- | --- |
| The handles did nothing on macOS, because a pointer cannot be confined to a window there | 17, 296 | #93 |
| The pointer was trapped, or a drag ended at the edge of the window | 61, 63 | #93 |
| Marks and lines were thick and drawn over everything | 64, 75, 78 | #93 |
| The mark of a light or camera was missing, also after a scene was opened again | 43, 80, 852 | #93 |
| Hidden things could still be selected | 173 | #93 |
| The camera did not follow the habits of other programs | 287, 353, 361 | #93 |
| No way to look through a camera of the game | 82, 83, 232 | #184 |

## The window

| What happened | Numbers | Ours |
| --- | --- | --- |
| Undo was on the wrong key of a German keyboard | 374 | #20 |
| One key did two things | 172, 312, 337 | #20 |
| A click in a menu also reached the view below it | 146 | #89 |
| Menus and tips fell off the window, or stood wrong at 150% | 234, 433 | #89 |
| A button did nothing and did not say why | 231, 245, 281 | #89 |
| Keys and the mouse did not work in the assets, or moved the view | 56, 65 to 67, 250 | #96 |
| Rotations stood as x, y, z and w, and typing them broke the thing | 50 | #36 |
| Chinese names were empty boxes | 286 | #56 |

## Building and playing a game

| What happened | Numbers | Ours |
| --- | --- | --- |
| A library of the game did not fit the parts that the editor had built before | 376 | #215 |
| Only the exact toolchain of the editor worked | 349, 589 | #215 |
| Builds failed on Windows only: a path, a command that was too long, two versions of one library | 235, 381, 876 | #151, #215 |
| Playing in the editor was about 10 pictures a second, and 60 without it | 779 | #97 |
| The game kept running after the editor crashed | 342 | #97 |
| A server without a graphics card could not have the ground of the game | 857 | #151, #179, #204 |
| A game with its files in packs could not load its scenes | 854 | #151, #193 |
| Artists had to build the editor themselves | 40 | #223 |

## What people do with it

- **They build rooms from blocks.** 17 reports are about drawing, cutting and painting simple shapes. We
  had no plan for that, so it became SCN-61 (#234).
- **They bring Bevy games that exist already,** with libraries we do not know, for several players and on
  every system. The reports about Windows came from people outside, because the maker has no such
  computer. We test on all three each time ([ADR 0027](adr/0027-three-systems.md)).
- **They compare with Blender, Unity and Hammer,** and say which habit they miss.
