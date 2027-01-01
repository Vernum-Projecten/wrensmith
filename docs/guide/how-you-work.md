<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# How you will work with it

This page follows one small change from start to end. It describes the plan. The pictures
are drawings.

## 1. Open a project

Choose a template, or open a Bevy project that you have. Wrensmith checks whether Rust is
installed. For someone else's project it first asks whether you trust it, because building
a project can run its code.

![Drawing of the home screen with projects](../design/home.jpg)

## 2. Build your scene

Add shapes, lights and models, and drag them to their place. Every value of the selected
thing is in the inspector. Each step can be undone.

![Drawing of the main window with an island, and a bar with the places at the left](../design/scene.jpg)

## 3. Play

Press play. The game runs inside the 3D view. You can change a value while it runs, and
choose afterwards whether to keep it.

![Drawing of the running game](../design/play.jpg)

## 4. Ask for a change, if you like

Select something and write in the prompt of your AI tool what should change, such as "make this one run away from the red
ones". The tool knows what you selected. A checkpoint is made before its first change.

![Drawing of the AI tool in its own terminal beside the scene](../design/agent.jpg)

## 5. Look at the proof

The AI tool plays the game and shows pictures, values and the changed files. It says how it
measured them, and what it did not check. What the app measured itself is marked apart from
what the AI says.

![Drawing of the review screen](../design/review-pictures.jpg)

## 6. Keep it, or go back

Accept the change, ask for another one in the prompt, or go back to the checkpoint. Only you can go back.
An AI tool can only suggest it.
