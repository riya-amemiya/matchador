# AI Assistant Guide for matchador

## Project Overview

`matchador` is a Rust library that searches byte haystacks with regular
expressions. It takes the syntax of the `regex` crate, returns the same
leftmost-first matches, and searches several patterns in one scan with
`RegexSet`.

| Path | Contents |
| --- | --- |
| `src/lib.rs` | `Regex`, `RegexBuilder`, `Match`, `Error`, and the order in which the searches run |
| `src/parse.rs`, `src/hir.rs`, `src/unicode.rs` | The parser, the tree of a pattern, and its Unicode classes |
| `src/tables.rs` | The Unicode data that `runicode` does not hold |
| `src/nfa.rs`, `src/utf8.rs` | The compiler from the tree to an NFA over bytes |
| `src/dfa.rs`, `src/pike.rs`, `src/sparse.rs` | The lazy DFA, the PikeVM, and their sets of states |
| `src/backtrack.rs` | The search for the groups of a match whose span is known |
| `src/captures.rs`, `src/replace.rs` | `Captures`, `Replacer`, and the templates of a replacement |
| `src/prefilter.rs`, `src/columns.rs`, `src/split.rs` | The searches for literals |
| `src/set.rs` | `RegexSet`, `RegexSetBuilder`, and `SetMatches` |
| `src/tests.rs` | The unit tests |
| `benches/speed.rs` | The rates next to those of the `regex` crate |
| `fuzz/` | The fuzz target `compare`, a workspace of its own |

Read [`docs/architecture.md`](docs/architecture.md) before changing how a
pattern is compiled or searched, and update it in the same change. Read
[`docs/claude/ci.md`](docs/claude/ci.md) before changing a workflow, Dependabot,
or the Mergify rules, or when a CI job fails.

## Commands

```sh
cargo test
cargo +nightly fmt
cargo +nightly clippy --all-targets -- -D warnings
cargo bench
cargo +nightly fuzz run compare -- -runs=100000
```

## Code Conventions

- The crate has no `unsafe` and calls no C code. `haymdall` and `runicode` are
  its only dependencies, and `regex` is a dev-dependency for the tests and the
  benchmark. A new dependency needs the approval of the maintainer and an exact
  version when it is a dev-dependency.
- The matches, the counts, the groups, and the patterns that are refused stay
  those of the `regex` crate.
- One search runs in time linear in the haystack. A path that runs a lazy DFA
  keeps a fallback to the PikeVM or to `find_unanchored` for `dfa::GaveUp`.
- A new search path gets cases in `check` of `src/tests.rs`, including lengths
  around the thresholds that it adds.
- Do not add comments beyond the ones that the sources hold. Add one only when
  the maintainer asks for it.
- Clippy pedantic passes with `-D warnings`. The lints that are off stand in
  `[lints.clippy]` of `Cargo.toml`, and no file adds an `#[allow]`.
- Code, tests, commits, and documentation are in English. Characters outside
  ASCII in tests are written as escapes.
- A test checks one behavior and is named as a sentence.

## Pull Requests

- Commit messages and pull request titles follow Conventional Commits and are a
  single line.
- Put `!` before the colon of the title of a pull request that breaks the public
  API on purpose, such as `feat!: ...`. Without it the job `semver` fails.
- Open a pull request as soon as the change is written, formatted, and linted.
  CI runs the tests, the fuzzing, and CodeQL.
- Put the `benchmark` label on a pull request that changes a search or the
  compiler, and compare the head with the base. No pattern gets slower.
- Describe a change by what it does for this crate. No file, commit, or pull
  request names a project that depends on the crate.
- Only the maintainer pushes a version tag, because the tag publishes the crate.
