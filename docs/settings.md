<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Settings and files

You can change settings in the app or in a text file. The files are
[TOML](https://toml.io), so you can read them, compare them and keep them in Git. This page
says where they are and what you can write in them.

> The code for these files exists and is tested. The settings window is still being built.

## Where the files are

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Settings | `%APPDATA%\Wrensmith` | `~/Library/Application Support/eu.wrensmith.Wrensmith` | `~/.config/wrensmith` |
| Window places and other things the app remembers | `%LOCALAPPDATA%\Wrensmith\data` | `data` in the folder above | `~/.local/share/wrensmith` |
| Cache, which you can delete at any time | `%LOCALAPPDATA%\Wrensmith\cache` | `~/Library/Caches/eu.wrensmith.Wrensmith` | `~/.cache/wrensmith` |
| Logs and crash reports | `%LOCALAPPDATA%\Wrensmith\logs` | `~/Library/Logs/Wrensmith` | `~/.local/state/wrensmith/logs` |

On Linux, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` move
these folders.

If you work on Wrensmith itself, a development build has its own folders beside these. They
are named `Wrensmith Dev` on Windows, `eu.wrensmith.Wrensmith.Dev` on macOS (with the logs in
`Wrensmith Dev`) and `wrensmith-dev` on Linux.

## Four levels

A setting can stand in more than one place. The last one in this list that has it wins.

1. **Default:** the value that comes with the app.
2. **You:** `settings.toml` in your settings folder.
3. **The project, for everyone:** the table `[settings]` in `wrensmith.toml`, which you share
   through Git.
4. **The project, on this computer:** `.wrensmith/settings.toml` in the project, which stays
   out of Git.

Some settings count only in your own file. A project can never choose a program to start, its
arguments or its environment, because a project that you download could then run anything. A
project that tries is reported, and the value does not count.

## The settings

| Name | Values | Default | A project may set it |
| --- | --- | --- | --- |
| `interface.theme` | `"system"`, `"light"`, `"dark"` | `"system"` | Yes |
| `interface.text_size` | A whole number of percent from 75 to 200 | `100` | Yes |
| `interface.language` | `"system"`, or a language tag such as `"en"` or `"pt-BR"` | `"system"` | No |
| `updates.check` | `true`, `false` | `true` | No |

Your own file looks like this:

```toml
version = 1

[interface]
theme = "dark"
text_size = 125

[updates]
check = true
```

In `wrensmith.toml` the same names stand under `settings`:

```toml
version = 1

[settings.interface]
theme = "light"
```

## What the app does with your files

- It changes only the setting that you change. Your comments, the order and settings that it
  does not know stay.
- It reads the file again before each change, so what you just saved in a text editor stays.
- It writes a new file beside the old one and then swaps them. After a crash you have the old
  file or the new one, whole.
- If `settings.toml` is a symbolic link, it stays one.
- A read-only file is not changed.

**A value is wrong.** Only that setting falls back to the next lower level, and the app says
which one it is and why.

**The file is broken.** The app says so, uses the other levels and does not touch the file, so
you can repair it. If you change a setting in the app first, the broken file is copied to
`settings.broken-1.toml` beside it, and a new one is written. A second one gets the number 2.
The app never changes a broken `wrensmith.toml`, because Git may be in the middle of a merge.

**The file is from a newer Wrensmith.** The app says so, does not use it and never writes it.

**The file is from an older Wrensmith.** It is copied to a name such as
`settings.version-1-1.toml` before it is written in the new form.

A file without `version` counts as version 1.

## Logs and crash reports

They stay on your computer, and nothing sends them. All of them together take at most 50 MiB,
one file at most 5 MiB, and the oldest are removed first. Only Wrensmith's own messages are
written, not those of its libraries. They never hold keys, prompts, the contents of your files
or terminal, or environment variables. Your home folder is written as `~`.

A crash report has the version, the system, the place in the code and how the program came
there. It leaves out the text of the error, because that can hold a part of your work.

The names start with the date and time of the start in UTC:

| Name | Holds |
| --- | --- |
| `20261229-101502-123-4711.0001.log` | The first log file of that run |
| `20261229-101502-123-4711.crash-1.txt` | Its first crash report |
