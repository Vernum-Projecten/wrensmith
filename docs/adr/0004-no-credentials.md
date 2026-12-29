<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0004: Never handle AI credentials

Status: accepted, 2026-12-29

## Context

Vendor terms restrict plan credentials, and a stored token is something to leak.

## Decision

Wrensmith has no AI login screen and no field for an API key. It does not read
vendor credential files, keychain items or tokens, and does not log terminal
contents. To check whether someone is signed in, it may run a command the vendor
documents for that purpose.

## Consequences

- Sign-in always happens in the vendor's own flow.
- Wrensmith cannot show plan usage unless a CLI reports it openly.
- OpenAI's "Sign in with ChatGPT" for apps is not used, because the app would
  hold tokens. Using it later takes a new record.
