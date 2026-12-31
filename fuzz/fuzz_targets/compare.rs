#![no_main]

use libfuzzer_sys::fuzz_target;
use matchador::{Error, Regex, RegexBuilder, RegexSetBuilder};
use regex::bytes;

const PIECES: [&[u8]; 16] = [
    "\u{e9}".as_bytes(),
    "\u{c9}".as_bytes(),
    "\u{df}".as_bytes(),
    "\u{3c3}".as_bytes(),
    "\u{3c2}".as_bytes(),
    "\u{17f}".as_bytes(),
    "\u{212a}".as_bytes(),
    "\u{301}".as_bytes(),
    "\u{2028}".as_bytes(),
    "\u{65e5}".as_bytes(),
    "\u{1f600}".as_bytes(),
    b"\xff",
    b"\xc3",
    b"\xe2\x84",
    b"\xf0\x9f",
    b"\x85",
];

const REPEATS: [usize; 16] = [0, 1, 1, 1, 1, 1, 1, 1, 2, 4, 8, 16, 64, 256, 4096, 65536];
const MAX_PATTERN: usize = 128;
const MAX_HAYSTACK: usize = 1 << 16;
const MAX_SCANNED: usize = 1 << 20;
const MAX_REPLACED: usize = 1 << 12;
const SIZE_LIMIT: usize = 1 << 19;
const DFA_SIZE_LIMIT: usize = 1 << 21;

struct Options {
    flags: u8,
    lead: u8,
}

impl Options {
    fn flag(&self, bit: u8) -> bool {
        self.flags >> bit & 1 == 1
    }

    fn terminator(&self) -> u8 {
        if self.lead & 0x20 == 0 { b'\n' } else { 0 }
    }

    fn dfa_size_limit(&self) -> usize {
        if self.flag(7) { 0 } else { DFA_SIZE_LIMIT }
    }

    fn ours(&self, pattern: &str) -> Result<Regex, Error> {
        RegexBuilder::new(pattern)
            .case_insensitive(self.flag(0))
            .multi_line(self.flag(1))
            .dot_matches_new_line(self.flag(2))
            .swap_greed(self.flag(3))
            .ignore_whitespace(self.flag(4))
            .unicode(!self.flag(5))
            .crlf(self.flag(6))
            .octal(self.lead & 0x10 != 0)
            .line_terminator(self.terminator())
            .size_limit(SIZE_LIMIT)
            .dfa_size_limit(self.dfa_size_limit())
            .build()
    }

    fn theirs(&self, pattern: &str) -> Result<bytes::Regex, regex::Error> {
        bytes::RegexBuilder::new(pattern)
            .case_insensitive(self.flag(0))
            .multi_line(self.flag(1))
            .dot_matches_new_line(self.flag(2))
            .swap_greed(self.flag(3))
            .ignore_whitespace(self.flag(4))
            .unicode(!self.flag(5))
            .crlf(self.flag(6))
            .octal(self.lead & 0x10 != 0)
            .line_terminator(self.terminator())
            .size_limit(SIZE_LIMIT)
            .dfa_size_limit(self.dfa_size_limit())
            .build()
    }
}

fn expand(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .flat_map(|byte| {
            if byte.is_ascii() {
                std::slice::from_ref(byte)
            } else {
                PIECES[usize::from(byte & 0xf)]
            }
        })
        .copied()
        .collect()
}

fn haystack(bytes: &[u8], lead: u8) -> Vec<u8> {
    let (head, tail) = bytes
        .iter()
        .position(|byte| *byte == 1)
        .map_or((&[][..], bytes), |at| (&bytes[..at], &bytes[at + 1..]));
    let head = expand(head);
    let times = REPEATS[usize::from(lead & 0xf)].min(MAX_HAYSTACK / head.len().max(1));
    let mut haystack = head.repeat(times);
    haystack.extend(expand(tail));
    haystack
}

fn names_a_property(pattern: &str) -> bool {
    pattern.contains("\\p") || pattern.contains("\\P")
}

fn compare(options: &Options, pattern: &str, hay: &[u8]) -> bool {
    let (ours, theirs) = match (options.ours(pattern), options.theirs(pattern)) {
        (Ok(ours), Ok(theirs)) => (ours, theirs),
        (Err(Error::CompiledTooBig(_)), _) | (_, Err(regex::Error::CompiledTooBig(_))) => {
            return false;
        }
        (Err(_), Err(_)) => return false,
        (Ok(_), Err(_)) if names_a_property(pattern) => return false,
        (ours, theirs) => panic!(
            "{pattern:?}: ours {:?}, regex {:?}",
            ours.err(),
            theirs.err()
        ),
    };

    let limit = MAX_SCANNED / hay.len().max(1);
    let spans: Vec<_> = theirs
        .find_iter(hay)
        .take(limit)
        .map(|m| (m.start(), m.end()))
        .collect();
    let found: Vec<_> = ours
        .find_iter(hay)
        .take(limit)
        .map(|m| (m.start(), m.end()))
        .collect();
    assert_eq!(found, spans, "find_iter of {pattern:?}");
    if spans.len() < limit {
        assert_eq!(
            ours.find_iter(hay).count(),
            spans.len(),
            "count of {pattern:?}"
        );
    }
    assert!(
        ours.split(hay)
            .take(limit)
            .eq(theirs.split(hay).take(limit)),
        "split of {pattern:?}"
    );
    if hay.len() <= MAX_REPLACED {
        let template: Vec<u8> = (0..theirs.captures_len())
            .flat_map(|group| format!("<${group}>").into_bytes())
            .collect();
        assert_eq!(
            ours.replacen(hay, limit, &template),
            theirs.replacen(hay, limit, &template),
            "replacen {limit} of {pattern:?}"
        );
    }

    let from = hay.len() / 4 * usize::from(options.lead >> 6);
    assert_eq!(
        ours.is_match(hay),
        theirs.is_match(hay),
        "is_match of {pattern:?}"
    );
    assert_eq!(
        ours.is_match_at(hay, from),
        theirs.is_match_at(hay, from),
        "is_match_at {from} of {pattern:?}"
    );
    assert_eq!(
        ours.shortest_match_at(hay, from).is_some(),
        theirs.is_match_at(hay, from),
        "shortest_match_at {from} of {pattern:?}"
    );
    assert_eq!(
        ours.find_at(hay, from).map(|m| m.range()),
        theirs.find_at(hay, from).map(|m| m.range()),
        "find_at {from} of {pattern:?}"
    );

    assert!(
        ours.capture_names().eq(theirs.capture_names()),
        "names of {pattern:?}"
    );
    assert_eq!(
        ours.static_captures_len(),
        theirs.static_captures_len(),
        "static_captures_len of {pattern:?}"
    );
    let mut groups = ours.capture_locations();
    let mut expected = theirs.capture_locations();
    assert_eq!(
        ours.captures_read_at(&mut groups, hay, from)
            .map(|m| m.range()),
        theirs
            .captures_read_at(&mut expected, hay, from)
            .map(|m| m.range()),
        "captures_read_at {from} of {pattern:?}"
    );
    for group in 0..theirs.captures_len() {
        assert_eq!(
            groups.get(group),
            expected.get(group),
            "group {group} of {pattern:?}"
        );
    }
    true
}

fn compare_sets(options: &Options, patterns: &[&str], hay: &[u8]) {
    let ours = RegexSetBuilder::new(patterns)
        .case_insensitive(options.flag(0))
        .dot_matches_new_line(options.flag(2))
        .unicode(!options.flag(5))
        .size_limit(SIZE_LIMIT)
        .dfa_size_limit(options.dfa_size_limit())
        .build();
    let theirs = bytes::RegexSetBuilder::new(patterns)
        .case_insensitive(options.flag(0))
        .dot_matches_new_line(options.flag(2))
        .unicode(!options.flag(5))
        .size_limit(SIZE_LIMIT)
        .dfa_size_limit(options.dfa_size_limit())
        .build();
    let (Ok(ours), Ok(theirs)) = (ours, theirs) else {
        return;
    };
    assert_eq!(
        ours.is_match(hay),
        theirs.is_match(hay),
        "is_match of {patterns:?}"
    );
    assert!(
        ours.matches(hay).iter().eq(theirs.matches(hay).iter()),
        "matches of {patterns:?}: ours {:?}, regex {:?}",
        ours.matches(hay).iter().collect::<Vec<_>>(),
        theirs.matches(hay).iter().collect::<Vec<_>>()
    );
}

fuzz_target!(|data: &[u8]| {
    let [flags, lead, rest @ ..] = data else {
        return;
    };
    let options = Options {
        flags: *flags,
        lead: *lead,
    };
    let mut fields: Vec<_> = rest.split(|byte| *byte == 0xff).collect();
    let hay = haystack(fields.pop().unwrap_or_default(), *lead);
    let patterns: Option<Vec<_>> = fields
        .iter()
        .take(4)
        .map(|field| {
            std::str::from_utf8(field)
                .ok()
                .filter(|pattern| pattern.len() <= MAX_PATTERN)
        })
        .collect();
    let Some(patterns) = patterns else {
        return;
    };
    let built = patterns
        .iter()
        .filter(|pattern| compare(&options, pattern, &hay))
        .count();
    if built == patterns.len() {
        compare_sets(&options, &patterns, &hay);
    }
});
