<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0045: Many small releases up to a stable 1.0.0

Status: accepted, 2026-12-30. The owner asked for it. [ADR 0052](0052-games-for-web-and-phones.md) added three
releases on 2026-12-31, for the browser, Android, and iPhone and iPad.
[ADR 0058](0058-no-old-versions-before-stable.md) replaced point 4 on 2027-01-01.

## Context

The plan had four releases. The first one had 68 of the 105 open issues, so nobody could try
anything for a long time. The last one was called 0.4.0, and nothing said what stable means.

## Decision

1. There are eighteen releases from 0.1.0 to 1.0.0. Each has one subject that a person can try, and
   the [roadmap](../roadmap.md) names them.
2. An issue stands in the release of its subject, and never before an issue that it waits for. A
   repair of something that is released goes into the next release.
3. Each release can be downloaded, and works on Windows, macOS and Linux. Before 1.0.0 it is called a
   preview.
4. Until 1.0.0 a newer release does not have to read what an older one wrote. From 1.0.0 on people get a way to
   take their projects along ([ADR 0058](0058-no-old-versions-before-stable.md)).
5. **1.0.0 is stable.** Every "Must" and "Should" requirement is built, tested on the three systems
   and described in the guide, and no known fault loses work.
6. Where an older record or document says "public release", it means 1.0.0.

## Consequences

- People can try something soon, and what they say changes what comes next.
- Making a release costs work each time, so the steps have to run by themselves.
- A preview for Windows has no signature until the owner has a certificate, planned for 0.3.0, and Windows warns about it. The page of the
  release says so.
- A subject can move to another release when a spike gives another answer.
