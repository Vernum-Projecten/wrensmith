<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Using your own AI tool

Wrensmith contains no AI. It starts the AI tool that you installed, in a terminal inside the
app. You sign in with the maker of that tool, in their own way.

## Which tools

| Tool | State |
| --- | --- |
| Claude Code | Tested on macOS on 29 December 2026, in a small test program |
| Codex | Planned |
| Antigravity | Planned |
| A model on your own computer, for example with Ollama | Planned |
| Another tool that runs in a terminal | You can add it yourself |

## Add a tool

A tool is a small text file with its name and its command. This worked in our test. Names in
the file can still change until 0.5.0, the first version with a terminal.

```toml
name = "My tool"
command = "my-tool"
args = []
version = ["--version"]
```

A tool that can report what it is doing shows as working, waiting for you, or finished.
Other tools show as running or ended.

## Talk to it

This is planned for 0.5.0. You write in the prompt of the tool itself, in the Agent panel. Wrensmith has no text field of
its own for an AI, and it never presses Enter for you.

- What you selected goes along with your prompt, such as a creature in the scene or three lines of code. A line above the
  tool says what that is, and an x leaves it out. A tool that cannot take it has no such line.
- "Ask about this…" beside an error or in a right-click menu puts a short text into the prompt. You read it, go
  on typing and send it.
- "Stop" ends the access of the tool to your scene and your game at once.

## See what is connected

The planned button at the bottom right of the window shows how many AI tools are connected to
your project. It opens a list with what each one did last, and lets you end a connection. A tool
connects by itself when it starts in your project. The same tool opened twice is two
connections.

## What an AI tool may do

You decide this for each kind of action: look at the project, change the scene, or play the
game. The same rules count for every tool. The tool's own questions stay on too. Claude Code,
for example, asks once per project whether you trust the folder.

## Your account stays yours

Wrensmith never reads, saves or sends the password, key or sign-in of an AI tool. It also
does not log what is in the terminal.

An AI tool sends parts of your project to its maker. What happens there is in the terms of
that maker. With a model on your own computer, the project can stay on it.
