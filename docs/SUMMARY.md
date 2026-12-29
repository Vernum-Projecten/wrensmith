<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Summary

# Start here

- [What Wrensmith is](index.md)
- [How you will work with it](guide/how-you-work.md)
- [Using your own AI tool](guide/your-ai-tool.md)
- [Questions and answers](guide/questions.md)
- [Roadmap](roadmap.md)
- [Compared with other engines](comparison.md)
- [All the screens](design/README.md)

# How it is made

- [Requirements](requirements.md)
- [Architecture](architecture.md)
- [Interface guide](interface.md)
- [Engineering guide](engineering.md)
- [Threat model](threat-model.md)
- [What we reuse](reuse.md)
- [Research and sources](research.md)
- [Decisions](adr/README.md)
  - [0001: A workspace around Bevy, with no new engine](adr/0001-scope.md)
  - [0002: Build the engine process on Jackdaw](adr/0002-build-on-jackdaw.md)
  - [0003: Run the vendors' own CLIs in a terminal](adr/0003-run-vendor-clis.md)
  - [0004: Never handle AI credentials](adr/0004-no-credentials.md)
  - [0005: Offer project tools over MCP](adr/0005-mcp-for-project-tools.md)
  - [0006: Keep Blender a separate program](adr/0006-blender-as-a-separate-process.md)
  - [0007: Store checkpoints in a separate Git store](adr/0007-git-checkpoints.md)
  - [0008: macOS and Linux first, signed releases](adr/0008-platforms-and-signing.md)
  - [0009: MIT licence](adr/0009-licence.md)
  - [0010: Build the interface with GPUI, and run Bevy beside it](adr/0010-gpui-shell.md)
  - [0011: Strict engineering standards from the first line](adr/0011-engineering-standards.md)
  - [0012: A versioned protocol between processes](adr/0012-process-protocol.md)
  - [0013: Our own engine process, with Jackdaw libraries as parts](adr/0013-own-engine.md)
  - [0014: Reuse proven open source code, with its origin recorded](adr/0014-reuse.md)
  - [0015: MIT or Apache-2.0, at your choice](adr/0015-dual-licence.md)
  - [0016: Agent first, with hands-on control beside it](adr/0016-agent-first.md)
  - [0017: A full game editor with the agent inside](adr/0017-full-editor.md)
  - [0018: A small code editor inside Wrensmith](adr/0018-code-editor.md)
  - [0019: A complete editor for other people's games](adr/0019-complete-product.md)
  - [0020: Every edit is a command](adr/0020-commands-and-undo.md)
  - [0021: Plain Bevy files, without hidden ids](adr/0021-project-data.md)
  - [0022: Chosen libraries for physics, controls and more](adr/0022-game-libraries.md)
  - [0023: Extending the editor without foreign code in the app](adr/0023-extending.md)
  - [0024: Use what Bevy already has first](adr/0024-bevy-first.md)
  - [0025: Changes reach the running game as fast as they can](adr/0025-hot-reload.md)
  - [0026: Working together through Git first, live sessions later](adr/0026-working-together.md)
  - [0027: Windows, macOS and Linux are equal](adr/0027-three-systems.md)
  - [0028: wrensmith.eu, and one app id everywhere](adr/0028-domain-and-app-id.md)
  - [0029: Checks on a pull request stay under ten minutes](adr/0029-fast-checks.md)
