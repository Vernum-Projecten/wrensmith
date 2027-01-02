<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0061: Small pictures of files come from a second engine

Status: accepted, 2027-01-02.

## Context

The window "Add something" and the panel with the files of a project show what a model or a picture looks like (AST-1,
SCN-22). Only Bevy can draw a model as the game does, and Bevy reads models that come from anywhere. A model can be too
large for the memory, and it can break the driver of the graphics card. Both end the process that loads it
([ADR 0010](0010-gpui-shell.md)).

## Decision

1. **A second engine draws them.** It is the same program as the engine of the view, and a process of its own. When a
   file ends it, the view of the scene goes on, and the person loses nothing. Loading a large model also never holds up
   the view.
2. **It runs only when it has something to draw.** It starts with the first picture that nobody kept, and ends after 30
   seconds without work, and after a file of more than 64 MiB, because Bevy keeps the memory of a large one. It waits
   while the engine of the view starts. When it fails twice in a row, files show their icon until the project opens again.
3. **It makes one picture at a time**, in the order of asking. A list that closes calls off what did not begin yet. One
   that began is finished and kept, because the engine is busy with it anyway.
4. **Nothing of a project is read before the person trusts it**, as for the view.
5. **An empty picture is never kept.** A model fills its picture however large it is and wherever it stands. When fewer
   than 8 pixels show something, the camera looks from behind, and after that the answer is that the model shows nothing.
6. **Pictures stand in the cache folder of the system**, and never in the project. Each one knows all files that belong to
   it, also missing ones, and counts only as long as none of them changed. All together take 64 MiB at most, and those
   that nobody needed for the longest time go first.
7. **A file that ends two engines in a row is remembered** in the same way, and is not tried again until it changes. The
   second engine is a new one, so no file is blamed for the one before it, or for a graphics card that started again. A
   file that takes longer than a minute is left alone until the project opens again, because a busy computer can be the
   reason. When two files in a row do so, the fault is in the computer, such as a broken driver. Then
   nothing is remembered about them, and there are no more pictures until the project opens again.

## What else was possible

- Drawing in the engine of the view. It needs half the memory, and a broken model takes the view with it.
- Drawing in the app. GPUI draws no models.
- Pictures that the person's own tool for models made. Most files have none.

## Consequences

- The second engine takes about 185 MB while it runs, and more with a large model. Both engines count the memory that the
  whole computer has left, so the second one refuses a model for which there is no room.
- On a computer without a graphics card the processor draws the pictures, which is slow. The icons show meanwhile.
- A list of files has to work without pictures, because they come later or never.
