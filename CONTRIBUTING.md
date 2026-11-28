# Contributing to Reingkas

Thanks for helping. This project values small, focused, well tested changes
over large ones. A reviewer should be able to read a whole pull request in
one sitting.

## Ground rules

- One logical change per pull request. Do not mix refactors with features.
- Keep pull requests small. Target under 300 changed lines and never exceed
  400, excluding tests, docs, and generated files. If a change is bigger,
  split it into a sequence of pull requests.
- Every behavior change needs tests, including the relevant edge cases from
  [docs/design/testing.md](docs/design/testing.md).
- Every format change needs a spec update and a golden fixture.
- Do not reformat or refactor unrelated code in the same pull request.
- Do not delete or rewrite existing tests to make a change pass.
- Do not add dependencies without asking first in an issue.
- All CI checks must pass before review.

## Setup

Requirements:

- Rust stable (MSRV is defined in `Cargo.toml` once the workspace exists)
- `cargo fmt`, `cargo clippy`, and `cargo test` available

Commands once code exists:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Commit convention

Commits and pull request titles follow Conventional Commits:

```text
<type>(<scope>): <summary>
<type>: <summary>
```

Allowed types:

| Type | Use for |
| --- | --- |
| feat | new user visible behavior |
| fix | bug fix |
| docs | documentation only |
| test | tests only |
| perf | performance improvement without behavior change |
| refactor | code change without behavior change |
| build | build system or dependency changes |
| ci | CI configuration |
| chore | maintenance that fits nowhere else |
| revert | reverting a previous commit |

Common scopes:

| Scope | Area |
| --- | --- |
| codec | compression and entropy coding |
| format | `.rgk` container and metadata |
| cli | command line interface |
| core | shared library plumbing |
| crypto | encryption and key derivation |
| safety | extraction limits and path handling |
| bench | benchmarks and corpus |
| deps | dependency updates |
| ci | workflows |

Examples:

```text
feat(codec): add optimal parser
feat: add extract command
fix(format): reject truncated index
fix: handle empty input
docs(design): document block layout
docs: fix typo in README
test(codec): cover empty and random blocks
perf(match): speed up hash chain lookup
refactor(cli): split argument parsing
chore(ci): cache cargo registry
ci: add Windows test job
```

Rules:

- Summary in imperative mood, lowercase, no trailing period, 72 characters
  or less.
- Body explains why, not what. Wrap at 72 characters.
- Breaking changes use `!` before the colon and a `BREAKING CHANGE:` footer.

## Branch naming

```text
feat/codec-optimal-parser
fix/format-truncated-index
docs/testing-edge-cases
test/cli-exit-codes
```

## Workflow

1. Open an issue for anything non trivial before writing code.
2. Fork and create a branch from `main`.
3. Make the smallest change that solves the issue.
4. Add or update tests.
5. Run fmt, clippy, and tests locally.
6. Commit with a conventional message and sign off (`git commit -s`).
7. Open a pull request using the template.
8. Address review comments with new commits, do not force push during review.
9. Pull requests are squash merged. The pull request title becomes the commit
   subject and must follow the convention.

## Pull request checklist

- [ ] Title follows the commit convention
- [ ] One logical change, within the size limit
- [ ] Tests added or updated for new behavior
- [ ] Edge cases covered where relevant
- [ ] Documentation updated
- [ ] Format changes include spec and golden fixture updates
- [ ] `cargo fmt`, `cargo clippy`, and `cargo test` pass
- [ ] No unrelated changes, no secrets, no debug output

## Definition of done

A change is done when it is merged, not when it is written. That means:

- behavior is tested, including failure paths
- errors are typed and have actionable messages
- public API changes are documented
- format changes are reflected in `docs/design/format.md`
- the README TODO list is updated if a milestone item is completed

## Testing expectations

- Unit tests live next to the module they test.
- Property tests cover encode and decode round trips on arbitrary bytes.
- Golden fixtures lock the byte layout of the format.
- CLI tests use real files in temporary directories.
- Parser and decoder changes must pass a short fuzz smoke run.
- Codec changes should include benchmark numbers in the pull request body.

## Code style

- `rustfmt` with default settings.
- `clippy` with `-D warnings`.
- No `unsafe` unless unavoidable. Isolate it in a small module and include a
  `// SAFETY:` comment explaining the invariants.
- No explanatory comments. Use `// TODO: <what is needed>` for follow up work.
- Functions do one job, under 30 lines, at most 4 parameters.
- Prefer pure functions and push I/O to the edges.
- Errors are explicit. No empty catch blocks, no swallowed results.

## Format and API stability

- The `.rgk` format version is independent from the crate version.
- Before 1.0, the format may change, but every change needs a spec update,
  a golden fixture update, and a note in the changelog.
- After 1.0, breaking format changes require a new major format version and a
  migration note.
- Public library APIs follow SemVer.

## Security

Do not open a public issue for a vulnerability. Use a private GitHub security
advisory for this repository. Include a reproducer if possible.

## Licensing of contributions

Contributions are accepted under the project license once chosen. Sign off
your commits with `git commit -s` to certify the Developer Certificate of
Origin.
