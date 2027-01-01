<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Contributing to Wrensmith

Thank you for helping. Wrensmith is in its design phase, so a good question or a
well-founded objection is worth as much as code. Please follow the
[code of conduct](CODE_OF_CONDUCT.md).

## Where things happen

| You want to | Go to |
| --- | --- |
| Ask a question or share an idea | [Discussions](https://github.com/Vernum-Projecten/wrensmith/discussions) |
| Report a bug or propose a feature | [Issues](https://github.com/Vernum-Projecten/wrensmith/issues/new/choose) |
| Report something you cannot use, for example with a screen reader | [ACCESSIBILITY.md](ACCESSIBILITY.md) |
| Report a security problem | [SECURITY.md](SECURITY.md) |
| Find something to work on | Issues labelled `good first issue` or `help wanted` |

## How work is tracked

- An issue is a Bug, a Feature or a Task, with a priority and an effort.
- A milestone is a release. The [roadmap](docs/roadmap.md) explains the phases.
- Large work is a parent issue with sub-issues. Blocked work shows what blocks
  it.
- The Wrensmith Roadmap board shows all of this in one view.

Comment on an issue before you start, so two people do not do the same work.

## Pull requests

- Branch from `main` as `feat/`, `fix/`, `docs/`, `chore/`, `refactor/`,
  `perf/`, `test/` or `ci/` with a short name.
- Follow the [engineering guide](docs/engineering.md), and the
  [interface guide](docs/interface.md) for screens.
- Sign your commits. GitHub explains
  [how](https://docs.github.com/en/authentication/managing-commit-signature-verification).
- Write `Closes #<n>` for the issue it answers.
- A change of direction adds or updates a [decision record](docs/adr/README.md)
  in the same pull request.
- Facts about other products cite their official documentation and a date.
- Fill in the AI statement, also when you used no AI. The
  [AI policy](AI_POLICY.md) has the format. You are responsible for what you
  submit.
- A change that people notice adds one small file. See [`changelog.d/`](changelog.d/README.md). A check asks for it when
  the type is `feat`, `fix` or `perf`, or has a `!` because something stops working as before.
- The `conclusion` and `ai-statement` checks have to pass. Pull requests are squashed when merged.

To build and start the app, install [Rust](https://rustup.rs) and run
`cargo build -p wrensmith_engine`, which draws the scenes, and then `cargo run`. On Linux it
also needs the libraries named in [`ci.yml`](.github/workflows/ci.yml). On a Mac it needs the Command
Line Tools (`xcode-select --install`), or `SDKROOT` with the path of a macOS SDK, because the crate
`libproc` reads the headers of the system when it is built. These check the code:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --locked --workspace
cargo deny --locked check
```

To run the other checks yourself on macOS or Linux with Homebrew. On Windows, use them inside
WSL:

```sh
brew install shellcheck actionlint zizmor reuse
shellcheck --severity=style $(git ls-files '*.sh')
actionlint
zizmor --min-severity=low .github/
reuse lint
scripts/checks/comment-style.sh --all
scripts/checks/file-length.sh
scripts/checks/bash-compat.sh
scripts/checks/script-modes.sh
scripts/checks/ai-statement.sh --self-test
```

## Add a language

Every text of the app is in `crates/wrensmith/locales`, with one file for each language.

1. Copy `en.yml` to a file with the
   [code of your language](https://www.unicode.org/cldr/charts/latest/supplemental/languages_and_scripts.html),
   such as `nl.yml` or `pt-BR.yml`.
2. Translate the texts between the quotes, and leave the keys before the colon as they are.
   Write what a person expects at that place in your language. A word for word translation is
   often wrong.
3. Keep `%{name}` and other placeholders. You can move them to another place in the sentence.
4. A text with a number has one line for each form of your language. English has `one` and
   `other`, and Polish has `one`, `few`, `many` and `other`. The
   [list of CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html)
   says which forms your language has.
5. You can leave out a text that you are not sure about. The app shows it in English.
6. GPUI Kit brings its own texts, such as those of a calendar in several languages.
   To add or change one, put its key under `gpui_component:` in your file. The keys are in its
   [`ui.yml`](https://github.com/longbridge/gpui-kit/blob/main/crates/component/locales/ui.yml).
7. Run `cargo nextest run -p wrensmith`. It names each key that is wrong, unused or has other
   placeholders than English. The checks of your pull request run it too.

The app has no setting for the language yet.

In code, a text is `Text::new("about.copy")`, with a key that names its purpose. A test fails
when the English file lacks the key, or holds one that no code uses.

The website is in `site/`, and its documentation is made from `docs/` with
[mdBook](https://rust-lang.github.io/mdBook/). The page with the licences of the libraries needs
[cargo-about](https://embarkstudios.github.io/cargo-about/). To look at it:

```sh
scripts/site/build.sh
python3 -m http.server --directory site/dist
```

A new document also goes into `docs/SUMMARY.md`.

## Licence

Wrensmith is licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at
the user's choice. Unless you say otherwise, a contribution you submit is licensed
under both, without extra terms. You keep the copyright of what you write. That is why files
name "Wrensmith contributors" and no company. You sign nothing over to anyone.
