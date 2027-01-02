<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# The link between the app and the engine

- They are two processes, and a game can hold another version of the engine than the app. Both have to have the same
  number of the protocol, and otherwise say that they do not fit together (ADR 0058). Only 0.1.0 cannot say it, because
  it greets in another form.
- The recorded messages in the tests have to come back the same. Change one only together with that number.
- The other side can say anything or end at any time: every size has a limit, and every question an end.
- It uses neither GPUI nor Bevy, and of our own crates only `wrensmith_place`. Its tests may use
  `wrensmith_project`.
