<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0032: Names, folders and formats that are fixed from the first release

Status: accepted, 2026-12-29. The answers under point 10 are from 2026-12-31, and point 6 from
2027-01-01. [ADR 0058](0058-no-old-versions-before-stable.md) changes point 1: old names and formats count from
1.0.0 on.

## Context

Some choices end up on the computers and in the projects of users. After the first release,
changing them breaks someone's work or loses their settings. Reading all of GPUI Kit's guides
and comparing with Unity, Unreal Engine, Godot and VS Code showed which ones were still open.

## Decision

### Names

1. Actions, key contexts, panels and settings have permanent names, such as
   `scene::Duplicate`. A shortcut file and a saved layout refer to them. From 1.0.0 on a new name
   keeps the old one working.
2. A project gets an id in `wrensmith.toml`. Together with the folder it finds the layout,
   checkpoints and trust of that project. A copy or a clone in another folder has to be
   trusted again. [ADR 0038](0038-open-trust-and-create.md) says which changes ask again.

### Folders

| | Windows | macOS | Linux |
|---|---|---|---|
| Settings | `%APPDATA%\Wrensmith` | `~/Library/Application Support/eu.wrensmith.Wrensmith` | `$XDG_CONFIG_HOME/wrensmith` |
| Layouts, recovery, checkpoints | `%LOCALAPPDATA%\Wrensmith\data` | the same folder, in `data` | `$XDG_DATA_HOME/wrensmith` |
| Cache | `%LOCALAPPDATA%\Wrensmith\cache` | `~/Library/Caches/eu.wrensmith.Wrensmith` | `$XDG_CACHE_HOME/wrensmith` |
| Logs | `%LOCALAPPDATA%\Wrensmith\logs` | `~/Library/Logs/Wrensmith` | `$XDG_STATE_HOME/wrensmith/logs` |

A development build has its own app id (ADR 0028) and its own folders. The cache can be
deleted at any time.

### Settings

3. A setting has up to four levels, and the last one wins: the default, the user, the
   project as shared in Git, and the project on this computer. The interface calls the level of
   the user "Editor settings" and the levels of a project "Project settings".
4. **A project never names a program to start**, its arguments or its environment. Only the
   editor settings do. A downloaded project could otherwise run anything. The one
   exception is an adapter for an AI tool, which counts only after the trust prompt has shown
   its command (threat T-16).

The theme, the contrast, the text size, the language, the check for updates, the places of Git and Cargo
and the shortcuts are editor settings.
They never count in a project, and all windows have one look. The owner decided this on 2026-12-30.
No setting of today can stand in a project, so the app reads the editor settings only, and says
nothing about a value in a project. `wrensmith_project` reads, checks and reports all four levels.
The first setting that a project may decide connects that to the app (DSK-13, PRJ-6), with one
reading for each project, so that a disk that is away holds up nothing else.

Godot has "Editor Settings" and "Project Settings". Unreal Engine and Unity have "Project Settings"
too, and call the other kind "Editor Preferences" and "Preferences"
([sources](../research.md#names-for-settings)). The menu item for the editor settings is "Settings…"
with `Mod+,`, as Apple asks, and "Project settings…" is an item of its own.

The settings of a project on this computer stand in the settings folder of the user, as
`projects/<name of the folder>-<hash of the full path>.toml`, with the path inside. They do not
stand in `.wrensmith/`. A person wrote them, and that folder can be deleted without a loss
([ADR 0021](0021-project-data.md)). A downloaded project could also bring such a file along.
When a project moves to another folder, it starts without them, as with trust (point 2). The old
file stays, and the app can list the files whose project is gone.

### Scenes and assets

5. **What the engine does not understand stays in the file.** A value of an unknown type is
   shown as unknown, and saving writes it back unchanged. Types become unknown when the game
   does not compile, an add-on is gone or a type got a new name.
6. A type that got a new name is repaired in the scenes themselves
   ([#467](https://github.com/Vernum-Projecten/wrensmith/issues/467)): the person says what the unknown part is called
   now, and every scene with the old name gets the new one. A scene has no list of old names, because a `.bsn` file is
   Bevy's own format, and the game would still lack the part.
7. Bevy's own `.meta` files are allowed beside assets, because the game reads them itself.
   They hold how an asset is loaded and processed. Processed assets are a cache, and Git
   ignores them.

### Programs and closing

8. One function starts every other program: the AI tools, Cargo, `rust-analyzer`, Blender and
   the engine. It finds the user's own `PATH`, also when the app starts from Finder or a
   Linux launcher. A web page and a folder open through GPUI, which starts the program of the desktop on
   Linux. `wrensmith_ui_open` is the one place that asks GPUI for it, and a lint refuses every other one.
   A browser has to stay when the app ends, and only GPUI can bring it to the front on Wayland.
9. Recovery data is written while someone works. macOS and Windows can end the app without
   letting it ask anything, for example at shutdown.
10. A second start hands its project to the app that already runs, and ends. The first app opens the project
    and asks to come to the front. A lock on a file in the data folder says who is first. The system frees it
    when a process ends, so a crash never blocks the next start, and two starts at once give one app.
    - **Who may ask:** only programs of the same user. The first app listens on a socket in a folder that only
      the user can open, or on a pipe with rights for this user.
    - **What it may ask:** to open a path, and nothing else. The path is no proof of trust. The app asks about
      trust as it does for every folder.
    - **Two versions of the app:** the one that runs opens the project, also when the second one is newer. When
      the two do not understand each other, the second says that the person has to end the first.
    - **Several packages of one user,** such as a `.deb` and an AppImage, have the same data folder. So they are
      one app here.
    - **A build from source** has a data folder of its own. It runs beside the installed app, and neither one
      hears of the other.
    - **Coming to the front on Wayland is a limit.** The desktop gives a token to the second start. GPUI 0.3.0
      uses a token only for the first window of a process, so the desktop may only mark the window of the app.

### Installing

11. On Windows the installer works for one user and needs no administrator.
12. The app offers its newest version, and says what changed
    ([ADR 0054](0054-releases-and-updates-the-github-way.md)). An update never moves a project to another Bevy version.

## Consequences

- Each point gets a test before the first release. Issues carry the work.
- Point 5 holds because `wrensmith_bsn` keeps the text of everything in a file, and an edit changes only its own
  piece. Bevy's own reader of worlds refuses a whole file for one unknown type.

## Sources

Read on 2026-12-29:
[Bevy's type reader](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_reflect/src/serde/de/registrations.rs),
[Bevy asset metadata](https://docs.rs/bevy_asset/0.20.1/bevy_asset/meta/struct.AssetMeta.html),
[Godot's MissingNode](https://docs.godotengine.org/en/stable/classes/class_missingnode.html),
[the theme of GPUI Kit](https://docs.rs/gpui-component/1.2.0/gpui_component/theme/struct.Theme.html),
[levels of settings in VS Code](https://code.visualstudio.com/docs/configure/settings),
[shutdown on Windows](https://learn.microsoft.com/en-us/windows/win32/shutdown/shutdown-changes-for-windows-vista),
[folders on Linux](https://specifications.freedesktop.org/basedir/latest/).
