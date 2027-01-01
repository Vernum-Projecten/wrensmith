# Changes for the next version

A change that people notice adds one file here. Its name is the number of the issue and the kind, such as
`91.added.md`. The kind says what it means for them:

| Kind | When |
|---|---|
| `added` | Something new |
| `changed` | Something works in another way |
| `deprecated` | Something that goes away in a later version |
| `removed` | Something is gone |
| `fixed` | A fault is repaired |
| `security` | A hole is closed |

When the file of your issue and kind is there already, leave it as it is and add a number to yours, such as
`91.added.1.md`. What stands in the other one belongs to the next version too.

Write one or two sentences for a person who uses the app:

```markdown
See all work in the background in one list, and stop it from there
```

[towncrier](https://towncrier.readthedocs.io) gathers the files into [`CHANGELOG.md`](../CHANGELOG.md) at a release, and
removes them. Look at the result before that with `pipx run towncrier==26.9.0 build --draft --version next`.
