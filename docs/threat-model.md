<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# Threat model

Wrensmith starts programs that can run any code as the signed-in user: Cargo
build scripts, the game, Blender and AI tools. The design limits surprises. It
cannot make untrusted code safe.

## What is protected

- The user's files outside the project
- Credentials of AI vendors, Git hosts and the operating system
- The user's work inside the project
- The release and update channel

## Threats and defences

| Id | Threat | Planned defence |
| --- | --- | --- |
| T-1 | Opening a downloaded project runs its `build.rs` or macros. | Trust prompt before the first build. An untrusted project opens as files only. |
| T-2 | A project ships an MCP file or AI instructions that attack the user. | The trust prompt lists these files. Vendor approval prompts stay on. |
| T-3 | Text in an asset, log or web page steers the AI. | Tool results are marked as data. Risky actions keep the vendor's approval step. |
| T-4 | A web page or other local program calls the control endpoint. | Wrensmith's endpoint is a socket or named pipe that only the user can open. |
| T-5 | The same attack reaches Jackdaw's loopback port. | Open: see below. |
| T-6 | The AI deletes or breaks work. | Checkpoint before each session. Restoring first records the current state. |
| T-7 | A `.blend` file runs embedded Python. | Background exports start with automatic scripts disabled. |
| T-8 | Wrensmith leaks a vendor credential. | No code reads vendor credential files or keychain items. Terminal contents are never logged. |
| T-9 | A tampered update is installed. | Signed releases, verified before installation. The key stays out of the repository. |
| T-10 | A path given to a tool leaves the project. | Paths are resolved, including symbolic links, and checked against the project root. |

## Open question: Jackdaw's loopback port

Jackdaw's editor listens on `127.0.0.1` and sends no cross-origin headers, which
stops a web page from reading answers. A first reading of the source found no
access token. Any local program could then call it, and requests a browser sends
without needing the answer have to be tested. Spike S1 tests this. If it is
confirmed, the fix is offered to Jackdaw first, following its security contact.

## Accepted risk

An AI tool the user approves has the rights that tool asks for. Wrensmith does
not sandbox it. Vendor sandboxes, where they exist, remain under the user's
control.
