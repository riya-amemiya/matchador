# matchador

Regular expression engine for byte haystacks. It takes the syntax of the [`regex`](https://crates.io/crates/regex) crate and returns the same leftmost-first matches, with the character data of Unicode 17.0.0. The crate has no `unsafe`, and its two dependencies are [`haymdall`](https://crates.io/crates/haymdall), which searches bytes and substrings, and [`runicode`](https://crates.io/crates/runicode), which holds the Unicode data.

## Installation

```bash
cargo add matchador
```

## Usage

```rust
use matchador::{Error, Regex, RegexBuilder, RegexSetBuilder};

fn main() -> Result<(), Error> {
    let log = b"user=ctf\nflag{h3ll0} flag{w0rld}\n";
    let re = Regex::new(r"(?P<key>\w+)\{(?P<value>[^}]+)\}")?;
    assert!(re.is_match(log));
    let found: Vec<&[u8]> = re.find_iter(log).map(|m| m.as_bytes()).collect();
    assert_eq!(found, [&b"flag{h3ll0}"[..], b"flag{w0rld}"]);

    let mut groups = re.capture_locations();
    re.captures_read(&mut groups, log);
    assert_eq!(groups.get(2), Some((14, 19)));

    let re = RegexBuilder::new("^FLAG")
        .case_insensitive(true)
        .multi_line(true)
        .build()?;
    assert_eq!(re.find(log).map(|m| m.range()), Some(9..13));

    let set = RegexSetBuilder::new([r"\.rs$", r"^src/", r"\.md$"]).build()?;
    let matched: Vec<usize> = set.matches(b"src/lib.rs").iter().collect();
    assert_eq!(matched, [0, 1]);
    Ok(())
}
```

## Contents

| Item | Contents |
| --- | --- |
| `Regex` | A compiled pattern with `is_match`, `find`, `find_iter`, `shortest_match`, `captures_read`, the names of its groups, and `_at` forms that start at an offset and still see the bytes before it |
| `RegexBuilder` | The flags `i`, `m`, `s`, `U`, `u`, `x`, and `R`, octal escapes, the line terminator, and the limits of the nesting, the compiled size, and the memory of a lazy DFA |
| `Match`, `Matches` | A match with its offsets and bytes, and the iterator of `find_iter` |
| `CaptureLocations` | The offsets of the groups of one match, which `captures_read` fills and a caller can use again |
| `RegexSet`, `RegexSetBuilder` | Several patterns searched in one scan |
| `SetMatches`, `SetMatchesIter` | The indexes of the patterns that match, in ascending order |
| `Error` | A syntax error, whose message shows the place in the pattern, or a pattern over the size limit |
| `escape` | A text with the characters escaped that have a meaning in a pattern |

One search runs in time linear in the haystack. It uses lazy DFAs and, for capture groups and for the searches that a DFA gives up, a PikeVM. Literals in a pattern let it skip the parts of the haystack where no match can start. Backreferences and look-around are not supported. [docs/architecture.md](https://github.com/riya-amemiya/matchador/blob/main/docs/architecture.md) explains how the engine works.

`\p{...}` takes the names and the properties of the `regex` crate. The tables hold Unicode 17.0.0, so a class such as `\w` can hold characters that a `regex` with Unicode 16.0.0 does not know.

## Tests

`cargo test` compares the matches, the counts, and the capture groups with those of the `regex` crate, on fixed patterns and on patterns and haystacks from a generator with a fixed seed.

## Benchmark

```bash
cargo bench
```

It prints the rates and times of this crate next to those of the `regex` crate. The `benchmark` label on a pull request runs the same benchmark on its base and its head.

## Fuzzing

```bash
cargo +nightly install cargo-fuzz --locked
cargo +nightly fuzz run compare
```

The target builds a pattern and a haystack from the input, searches with this crate and with the `regex` crate, and stops when the answers differ.

## License

The code is under the [MIT license](LICENSE). The tables in `src/tables.rs` are made from Unicode data files, which are under the [Unicode License v3](LICENSE-UNICODE).
