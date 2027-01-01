<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Files, settings and trust

- Everything that reads or writes a file of the person starts here. `save` never leaves half a file, and a `ProjectPath`
  cannot point outside its project.
- Nothing here runs anything of a project. `trust` asks the person first, and a mark of the folder tells when another
  one took its place.
- What a project says is `Foreign`, so a screen cannot show it with signs that mislead.
- The names of settings and of files stay, because people have them on their disks.
- All of it waits for the disk, so it is called from a background task.
- Of our own crates it uses only `wrensmith_place`.
