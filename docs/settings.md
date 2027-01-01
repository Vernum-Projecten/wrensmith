<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Settings and files

You can change settings in the app or in a text file. The files are
[TOML](https://toml.io), so you can read them, compare them and keep them in Git. This page
says where they are and what you can write in them.

> The app reads and writes your editor settings and the places of its windows and panels. There are no
> project settings yet.

## Where the files are

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Editor settings | `%APPDATA%\Wrensmith` | `~/Library/Application Support/eu.wrensmith.Wrensmith` | `~/.config/wrensmith` |
| Window places, layouts and other things the app remembers | `%LOCALAPPDATA%\Wrensmith\data` | `data` in the folder above | `~/.local/share/wrensmith` |
| Cache, which you can delete at any time | `%LOCALAPPDATA%\Wrensmith\cache` | `~/Library/Caches/eu.wrensmith.Wrensmith` | `~/.cache/wrensmith` |
| Logs and crash reports | `%LOCALAPPDATA%\Wrensmith\logs` | `~/Library/Logs/Wrensmith` | `~/.local/state/wrensmith/logs` |

On Linux, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` move
these folders.

If you work on Wrensmith itself, a development build has its own folders beside these. They
are named `Wrensmith Dev` on Windows, `eu.wrensmith.Wrensmith.Dev` on macOS (with the logs in
`Wrensmith Dev`) and `wrensmith-dev` on Linux.

## Editor settings and project settings

**Editor settings** belong to you: the theme, the text size, the language. They count in every
window, whatever project it shows. "Settings…" in the menu opens them, and a choice in the View
menu changes them. They stand in `settings.toml` in your settings folder.

**Project settings** belong to one project. They can stand in two places:

- **For everyone:** the table `[settings]` in `wrensmith.toml`, which you share through Git.
- **On this computer:** a file for the project in `projects` in your settings folder, such as
  `projects/my-game-d6e09fab3644c562.toml`.

A setting that may stand in more than one place has the value of the last one that has it: the
default of the app, your editor settings, the project for everyone, the project on this computer.
The two places of a project will count when you trust it.

**No setting can stand in a project yet.** Every setting of today is an editor setting. The app does
not read settings from a project, so one that stands there changes nothing, and the app says
nothing about it.

A project can never choose a program to start, its arguments or its environment, because
a project that you download could then run anything.

## The settings

| Name | Values | Default | May stand in |
| --- | --- | --- | --- |
| `interface.theme` | `"system"`, `"light"`, `"dark"` | `"system"` | Editor settings |
| `interface.contrast` | `"system"`, `"normal"`, `"strong"` | `"system"` | Editor settings |
| `interface.text_size` | A whole number of percent from 75 to 200 | `100` | Editor settings |
| `interface.language` | `"system"`, or a language tag such as `"en"` or `"pt-BR"` | `"system"` | Editor settings |
| `interface.bar_names` | `true`, `false` | `false` | Editor settings |
| `updates.check` | `true`, `false` | `true` | Editor settings |
| `updates.test_versions` | `true`, `false` | `false` | Editor settings |
| `programs.git` | `"system"`, or the full path of a file | `"system"` | Editor settings |
| `programs.cargo` | `"system"`, or the full path of a file | `"system"` | Editor settings |
| `view.snap` | A table: `on` is `true` or `false`, and `centimetres`, `degrees` and `percent` are whole numbers from 1 | `{ on = false, centimetres = 50, degrees = 15, percent = 10 }` | Editor settings |
| `view.show` | A table: `grid`, `lights`, `cameras`, `empty` and `sky` are `true` or `false` | `{ grid = true, lights = true, cameras = true, empty = true, sky = true }` | Editor settings |
| `view.up_is_down` | `true`, `false` | `false` | Editor settings |
| `shortcuts` | A table, see below | The keys of the app | Editor settings |

Your editor settings look like this:

```toml
version = 1

[interface]
theme = "dark"
text_size = 125

[updates]
check = true
```

**The places of programs.** `"system"` stands for the one that a terminal finds. A path on Windows is
easiest between single quotes: `git = 'C:\Tools\git.exe'`. A change counts from the next start of the
program. When your file is not there or does not start, the app says which file it is and starts no
other one. When it is another program, the page says so, and a build with it makes no game. If you choose a Cargo, the `rustc` beside it is used too.

**Shortcuts** stand in the table `[shortcuts]`, by the name of the command:

```toml
[shortcuts]
"wrensmith::Larger" = "ctrl-="
"wrensmith::Smaller" = ["ctrl--", "ctrl-k ctrl-m"]
"wrensmith::Quit" = []
```

A command that is not in the table has the keys of the app. An empty list means that it has none. The
menus show the first keys of a list. The names stand between quotes. Only the commands that the settings
window lists can have other keys. Another name changes nothing, also with good keys. The page Shortcuts
shows its line and can take it out of the file. A command that only macOS has stays in the file, and the
page says so on other systems.

A setting or a shortcut that goes out of the file leaves every comment in its place.

Keys that no keyboard has do not count, and neither do keys that type something, such as `a` or
`shift-a`. On a Mac that includes `alt-l` and every other sign with Option alone, because Option types
signs there, such as `@` on a German keyboard. On Windows and Linux `alt-l` counts. On Windows AltGr is the
same as Control with Alt. The window refuses such a press when it types a sign, and the file cannot know
that: a shortcut such as `ctrl-alt-q` does not work in a text field on a keyboard that types `@` with it.

When keys do not count, the command has those of the app, and the settings window shows what stands in the
file. When two commands have the same keys, only one of them works, and the window says which two. A text
field has keys of its own, such as Option with an arrow. The window says so before you use them.
A command for one thing out of several, such as a panel or a recent project, has no keys of its own.

A file for a project on this computer says which project it belongs to:

```toml
version = 1
project = "/home/ann/My Game"
```

Its name has the name of the folder in simple letters, and a short code that follows from the
full path. It does not stand in the project, so nobody can send you such a file with a project,
and you can delete the `.wrensmith` folder of a project without losing a setting.

**When you move or rename the folder of a project,** the project starts without these settings.
The old file stays where it is, and the app can show you the files whose project is gone. A
project on a disk that is not connected looks the same, so nothing is removed by itself.

## The id of a project

A project that you make with Wrensmith has an id in its `wrensmith.toml`. Another project gets one
when you save a project setting for everyone, and trusting it writes nothing:

```toml
version = 1

[project]
id = "3f0c6b1e9a7d4c52b8e1f6a09d3c7e45"
```

Leave it as it is, and keep it in Git. With the folder it finds what the app remembers about the
project on this computer.

## What the app remembers

These files stand in the folder for window places and other things. You can delete them.

| File | Holds | Without it |
| --- | --- | --- |
| `windows.toml` | Where your windows were | They open where they like |
| `recent.toml` | The last 100 projects that you opened, and for each the version of our library that you did not want | The list starts empty |
| `scenes.toml` | The scenes that stay closed because they ended the 3D view, and what you hid or locked in each scene | The scenes open again with their project, with everything to see |
| `trust.toml` | The projects that you trust | The app asks again for each one |

`trust.toml` has the folder and the id of each project, the number that the disk gave to the folder,
and the names of its files for AI tools. It also has a code that follows from the settings files of
Cargo, `rustup` and `rust-analyzer`, and one for the settings and hooks of Git. It keeps the last ten
of each, so going back to another branch asks nothing. When such a file is new to you, or another
folder stands in the place, the app asks again. That also happens after a restore from a backup.

Some disks say too little about themselves to be recognised again on macOS and Linux: those with FAT or
exFAT, such as most USB sticks, and drives of a network. Your answer about a project there is in no file. It
counts until you close the app or remove the disk.

## What the app does with your files

- It changes only the setting that you change. Your comments, the order and settings that it
  does not know stay.
- It reads the file again before each change, so what you just saved in a text editor stays.
- Two windows, or two apps at the same time, wait for each other before they change a file.
- It writes a new file beside the old one and then swaps them. After a crash you have the old
  file or the new one, whole.
- If `settings.toml` is a symbolic link, it stays one.
- A read-only file is not changed.
- When you save one of the files in a text editor, the app shows the change within about two seconds
  while one of its windows is in front, and otherwise when you return to a window. While the computer
  is very busy it takes longer.

**A choice cannot be saved.** The app says why and what you can do, and offers to try again. What
you chose counts until you quit, or until the file gets another value for that setting.

**A value is wrong.** Only that setting gets its default, and the app says which one it is and why.

**The file cannot be read.** The app says what stands in the way, such as a missing permission, a
folder with that name or a file of more than 4 MB. The settings that it read before keep
counting, and what you chose in the meantime stays.

**The file is broken.** The app says so, uses the defaults and does not touch the file, so you can repair it. If you change a setting in the app first, the broken file is copied to
`settings.broken-1.toml` beside it, and a new one is written. A second one gets the number 2.
The app never changes a broken `wrensmith.toml`, because Git may be in the middle of a merge.

**The file is from a newer Wrensmith.** The app says so, does not use it and never writes it.

**The file is from an older Wrensmith and has another form.** Until 1.0.0 the app does not read it, and treats it
as a broken file: it uses the defaults, and your old file stays ([ADR 0058](adr/0058-no-old-versions-before-stable.md)).

A file without `version` counts as one of the Wrensmith that reads it. The version in `wrensmith.toml` belongs to the
whole file, and not only to the settings in it.

## Window places

The first time, the main window opens in the middle of the main screen and fits on it. On
Linux with Wayland, the system decides both, because apps cannot ask it for the main screen. After
that, the main window, the About window and the editor settings open where they were, with the same size, also when they
were maximised or in full screen. If the screen is gone or became smaller, the window opens on
a screen that is there and fits on it. The old place stays in the file until you move the window,
so it counts again when the screen is back. The app writes the place half a second after you stop
moving the window, and when the window closes.

- **macOS** does not tell the app that a window is zoomed. It opens with the same size as a
  normal window.
- **Linux with Wayland** does not tell an app where its windows are, so only the size and the
  screen are kept, and the system chooses the place.

## Layouts of the panels

The app keeps where your panels are, for each project apart. It writes that half a second after
you change something, and when the window closes. The files are in the folder for what the app
remembers:

| File | Holds |
| --- | --- |
| `layouts/<project>-<code>.toml` | The panels of one project. The name is made like that of the settings of a project |
| `layouts/app.toml` | The panels of the window without a project |
| `layouts.toml` | The layouts that you saved under a name. You can use them in every project |

- A panel that this version does not have keeps its place in the file, and the others are shown.
  A new panel gets its usual place.
- A layout with a name that cannot be read is not offered. It stays in the file, and the log says
  so. The file is copied beside itself before you replace that layout. You cannot use the name of
  the layout of the app. When a layout is deleted, a project that used it keeps its panels and
  loses the name. It keeps the name when the file with the names cannot be read.
- When the panels of a window cannot be written, the app tries again with the next change and when
  it ends.
- A file that is broken or from a newer Wrensmith is not used. The panels then stand where they
  usually do, and the log says why. A newer file is never written. A broken one is copied beside
  itself first, and also one that is empty or has no panels that the app can read.
- Sizes are kept for a text size of 100% and a window with enough room. In a small window the
  sides get smaller or close, and that does not change the file.

## Opening the app twice

There is one Wrensmith at a time for each person, so two of them can never change the same file.
Starting it again brings the open one to the front. On Wayland the system may only mark the
window, because the app cannot pass on the permission to come forward. If the open app does not
answer within five seconds, a small window says so and how to end it. When the open app is just
ending, the new one waits for that and then opens.

## When the window cannot open

This can happen with a broken driver of the graphics card. macOS and Windows show a message box,
and Linux shows a notification. It also says when a log was saved. The next start that works
says it once more and offers that log.

## Logs and crash reports

They stay on your computer, and nothing sends them. All of them together take at most 50 MiB,
one file at most 5 MiB. The oldest are removed first, and those of the running app last. Only Wrensmith's own messages are
written, not those of its libraries. They never hold keys, prompts, the contents of your files
or terminal, or environment variables. Your home folder is written as `~`, also when it is a
link or is written with other capitals.

A crash report has the version, the system, the place in the code and how the program came
there. It leaves out the text of the error, because that can hold a part of your work.

**After a crash** the next start says so once, also when there were more crashes. The message can
show the report in your file manager, or the log if there is no report. It comes back at the next
start until you close it.

**When only a part stops** and the app goes on, a message says so at once, with the report. If you
quit without closing it, the next start says it.

**`nohup`** works on macOS and Linux: an app that you start with it goes on when the terminal
closes.

The names start with the date and time of the start in UTC:

| Name | Holds |
| --- | --- |
| `20261229-101502-123-4711.0001.log` | The first log file of that run |
| `20261229-101502-123-4711.crash-1.txt` | Its first crash report |
