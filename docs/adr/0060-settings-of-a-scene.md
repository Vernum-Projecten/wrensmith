<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0060: The settings of a scene stand in its file, and go with it

Status: accepted, 2027-01-02, on a trial with Bevy 0.20.1 and a game without a window. It adds to
[ADR 0049](0049-scenes-in-games.md), and is decided again when Bevy loads `.bsn` files itself.

## Context

The background, the light from everywhere, the speed of time and gravity belong to no single thing. Bevy calls such values
resources, and a game has one of each. People want other ones in a cave than on an island.

Bevy 0.20.1 keeps a resource as a component of an entity of its own. When it comes on a second entity, Bevy takes it away there,
warns, and the old value stays ([`resource.rs`](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/resource.rs)).
So a resource in a `.bsn` file does nothing. `main` of Bevy is the same on 2027-01-01 (`2ff3ec1f6`), and we found no plan for
resources in `.bsn`. The older format `DynamicWorld` has a list of resources. It writes over what is there, and its code puts
nothing back. A [draft](https://github.com/bevyengine/bevy/pull/22968) wants to drop that list, and asks itself what loading one twice should do.

Other editors have such settings too. Unreal calls them
[World Settings](https://dev.epicgames.com/documentation/en-us/unreal-engine/world-settings-in-unreal-engine), for each level. Godot has
one [WorldEnvironment](https://docs.godotengine.org/en/stable/classes/class_worldenvironment.html) for a scene. Unity takes the lighting from the
[active scene](https://docs.unity.com/en-us/engine/current/script-reference/unityengine/scenemanagement/scenemanager/setactivescene).

## Decision

1. **The settings stand in the scene file.** One thing in it has the component `wrensmith_loader::SceneSettings`, and the
   resources stand beside it under their names in Bevy. A resource of the game itself works the same way, when it has
   `#[derive(Reflect)]` and `#[reflect(Resource)]`. Without the component, a resource is left out as before, and the log says why.

   ```text
   #Settings wrensmith_loader::SceneSettings
     bevy_light::ambient_light::GlobalAmbientLight { brightness: 20.0 }
   ```

2. **Only the values that the file names are set.** A resource can hold more than settings. `Time<Virtual>` has its speed, and also
   the time that went by. What no scene names stays as the game has it.
3. **A setting belongs to its scene and goes with it.** When the scene goes, each value is as it was before. That is also so when the
   game changed it in the meantime, such as for the night. A game that wants a value for what comes next sets it after
   the scene went. Set just before, nobody can tell it from the night. A resource that only the scene brought stays, with its start
   values, because a system of the game can need it by then. One without start values keeps what the scene said.
4. **With several scenes, each value counts by itself.** The last scene that names a value wins. When it goes, the value goes back to
   the scene before it that names it, with what the game did to it there, or to what the game had. Several things of one scene can have
   settings too, and then the last one in the file wins.
5. **A scene inside another one sets nothing,** because a house in a village does not decide about the sky. Its settings count when the
   game spawns it itself. The log notes it, and it is no mistake.
6. **A saved scene changes a value in the running game only when the file says something else about it.** So a saved house does not
   end the night. This is finer than for components, where one changed value writes the whole component again. When a later
   scene names the value too, the new one shows once that scene goes.
7. **The view uses the same code as the game.** The scene that is open sets the values of the view, and the next one starts without them.

An immutable resource cannot be a setting, because Bevy panics when something changes it. A negative or endless speed of time, fixed
steps shorter than a tenth of a millisecond and a time that starts again after nothing are left out too, because the game would stop or
hang with them. The log names all of these. Other values that a resource checks only in its
own functions go past that check.

The view draws shadows with at most 4096 pixels for each side, and for a lamp with 2048, because it has six such pictures. The game takes what the
file says.

## What belongs to a scene, and what to the whole game

A scene has what makes its place: background, light from everywhere, sharpness of shadows, speed of time, gravity, and the resources of the
game itself. Volume, size of the menus, mouse and touch are the choice of the player, and a scene that goes would put them back.
How often the game draws, its fixed steps and the number for DLSS are for the whole game. They fit the project settings. The design still shows
some of them in the scene, and the owner decides before they move.

Fog, and another background or light for one camera, are values of the camera in Bevy. They stay there, and win over the scene.

## Alternatives

- **In the code of the game,** with `insert_resource` in `main`. It is plain Bevy and still works, as the value before any scene. By itself
  each change needs a build, and two scenes cannot differ.
- **On the camera only,** with its own `clear_color` and `AmbientLight`. That is the way of Bevy for these two. It has nothing for time, for
  gravity or for the game's own resources, and a scene with three cameras says it three times.
- **The list of `DynamicWorld`.** A scene would need a second file in another format
  ([ADR 0039](0039-scene-files.md)).

## Consequences

- The rule is ours. Bevy can choose another one for its loader, and then the component goes or gets a new meaning.
- A game without `wrensmith_loader` does not know the component.
