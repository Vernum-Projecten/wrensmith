<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# The link between the app and the engine

- They are two processes, and a game can hold another version of the engine than the app. So a message that exists never
  changes its meaning. A new field has a default.
- The recorded messages in the tests have to come back the same. Change one only together with the number of the protocol.
- The other side can say anything or end at any time: every size has a limit, and every question an end.
- It uses neither GPUI nor Bevy, and of our own crates only `wrensmith_project`.
