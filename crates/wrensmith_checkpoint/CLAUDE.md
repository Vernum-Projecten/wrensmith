<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Checkpoints

- A checkpoint lies in the data folder of the app. The project, its Git repository and its history never change by it.
- No program starts here, neither Git nor anything that the project names.
- A restore records the present state first, and never touches what the checkpoint left out.
- A restore can be cut off at every step, and the next start finishes it or takes it back. The tests end the app in the
  middle, so a new step gets such a test.
