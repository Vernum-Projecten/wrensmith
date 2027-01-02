<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Your first scene

On this page you make a new game, put an orange ball beside the cube, and save it. You write no code. First
[install Wrensmith](install.md). You need version 0.2.0 or newer. The page "Setup" in the app shows whether Rust and the other tools are there.

The keys are those of Windows and Linux. On a Mac, press Command in place of Ctrl.

## 1. Make a project

1. Press "New project…".
2. Leave "3D" chosen, and give your game a name.
3. Press "Create project".

![The page for a new project, with 3D chosen and the name My Game](first-scene/new-project.jpg)

Your computer now builds Bevy, the engine of your game, for the first time. That takes some minutes, and on a slow
computer more than half an hour. You do not have to wait for it.

The bottom left corner says "1 running" until the build is done. When it says "1 failed", press it. It tells you what went
wrong, for example that Rust is missing.

## 2. Open the scene

Press "first.bsn" in the list "Scenes" at the left. You see a cube on a floor. The list "In this scene" shows everything
that is there, also the camera of your game and the sun.

![The scene with a cube on a grey floor, and the list of what is in it at the left](first-scene/scene.jpg)

To look around, hold the right mouse button and move the mouse. The wheel brings you nearer. When you are lost, press `F`
in the picture. It shows you what is selected, or the whole scene.

## 3. Add a ball

1. Press `Ctrl+Shift+A`.
2. Type "ball", and press Enter.

![The list of what you can add, with shapes, lights and cameras](first-scene/add.jpg)

The ball comes to the middle of your view, on top of the cube. It is selected, and so it has an orange line around it.

## 4. Move it

1. Press `W`. Three arrows come out of the ball.
2. Drag the red arrow to the right, until the ball is beside the cube.
3. Choose "Put on the ground" in the menu Edit, or press `End`. On a MacBook that is `Fn` and the right arrow. The ball
   falls onto the floor.

![The ball in the air beside the cube, with a red, a green and a blue arrow](first-scene/move.jpg)

The arrow keys move the ball too, half a metre at a time. With `E` you turn something, and with `R` you make it larger or
smaller.

## 5. Give it a colour

1. Press the colour behind "Colour" in the inspector at the right.
2. Press one of the colours. The ball has it at once.

![The ball is orange, and the inspector shows its colour](first-scene/colour.jpg)

## 6. Go back, and forward again

Press `Ctrl+Z`. The colour is gone. Each time that you press it, one more step goes back: the fall, the move, and then the
ball itself. `Ctrl+Shift+Z` brings them back, one by one.

## 7. Save

Press `Ctrl+S`. The dot before "first.bsn" in its tab goes away, and your scene is in the file
`assets/scenes/first.bsn` of your project.

When you forget it, Wrensmith asks before it closes. It also saves every open scene when you start the game.

## 8. Run your game

Press the arrow in the middle of the bar at the top, once the corner no longer says "1 running". Your game opens in a window of its own,
with your ball in it. Close that window to go on with your scene.

## What is next

- Click the cube, and give it a colour too.
- Add a lamp, or some stairs.
- Drop a model with the ending `.glb` into the folder `assets` of your project. Then `Ctrl+Shift+A` shows it under "From
  this project".
