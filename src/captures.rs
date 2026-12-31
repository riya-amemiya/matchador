use std::fmt;
use std::ops::{Index, Range};
use std::sync::Arc;

use super::{CaptureLocations, Guard, Inner, Match, Matches, replace};

/// The groups of one match, from [`Regex::captures`](crate::Regex::captures)
/// and [`Regex::captures_iter`](crate::Regex::captures_iter). Group 0 is the
/// whole match.
///
/// `caps[1]` and `caps["name"]` are the bytes of a group, and panic when the
/// regex has no such group or the group took no part in the match.
pub struct Captures<'h> {
    hay: &'h [u8],
    pub(crate) locs: CaptureLocations,
    names: Arc<[Option<String>]>,
    static_len: Option<usize>,
}

impl<'h> Captures<'h> {
    pub(crate) fn empty(inner: &Inner, hay: &'h [u8]) -> Captures<'h> {
        Captures {
            hay,
            locs: CaptureLocations(vec![None; inner.nfa.slots]),
            names: Arc::clone(&inner.names),
            static_len: inner.static_len,
        }
    }

    pub(crate) fn of(guard: &mut Guard<'_>, found: Match<'h>) -> Captures<'h> {
        let inner = guard.inner;
        let mut caps = Captures::empty(inner, found.hay);
        inner.groups(guard, found, &mut caps.locs.0);
        caps
    }

    /// Group `i`, if it took part in the match.
    #[must_use]
    pub fn get(&self, i: usize) -> Option<Match<'h>> {
        let (start, end) = self.locs.get(i)?;
        Some(Match {
            hay: self.hay,
            start,
            end,
        })
    }

    /// The whole match.
    #[must_use]
    pub fn get_match(&self) -> Match<'h> {
        self.get(0).expect("group 0 is in every match")
    }

    /// The group called `name`, if it took part in the match.
    #[must_use]
    pub fn name(&self, name: &str) -> Option<Match<'h>> {
        let i = self
            .names
            .iter()
            .position(|group| group.as_deref() == Some(name))?;
        self.get(i)
    }

    /// The bytes of the whole match and of the `N` groups after it that took
    /// part in the match.
    ///
    /// It panics unless
    /// [`Regex::static_captures_len`](crate::Regex::static_captures_len) is
    /// `Some(N + 1)`.
    #[must_use]
    pub fn extract<const N: usize>(&self) -> (&'h [u8], [&'h [u8]; N]) {
        let len = self
            .static_len
            .expect("number of capture groups can vary in a match")
            - 1;
        assert_eq!(N, len, "asked for {N} groups, but must ask for {len}");
        let mut found = self.iter().flatten().skip(1);
        let groups = [(); N].map(|()| found.next().expect("too few matching groups").as_bytes());
        (self.get_match().as_bytes(), groups)
    }

    /// Appends `replacement` to `dst`, with each reference to a group in it
    /// replaced by the bytes of that group.
    ///
    /// `$name` refers to a group by its name or its number and takes the
    /// longest run of ASCII letters, digits, and `_`, so `$1a` is the group
    /// called `1a`, and `${1}a` is group 1 followed by `a`. A reference to a
    /// group that does not exist or took no part in the match is replaced by
    /// nothing, and `$$` by one `$`.
    pub fn expand(&self, replacement: &[u8], dst: &mut Vec<u8>) {
        replace::expand(self, replacement, dst);
    }

    /// The groups in order, `None` for each that took no part in the match.
    #[must_use]
    pub fn iter<'c>(&'c self) -> SubCaptureMatches<'c, 'h> {
        SubCaptureMatches {
            caps: self,
            groups: 0..self.len(),
        }
    }

    /// The number of groups, the whole match included.
    #[must_use]
    pub fn len(&self) -> usize {
        self.locs.len()
    }

    /// Whether there are no groups, which never holds.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.locs.is_empty()
    }
}

impl fmt::Debug for Captures<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Captures").field(&Groups(self)).finish()
    }
}

struct Groups<'c, 'h>(&'c Captures<'h>);

impl fmt::Debug for Groups<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut map = f.debug_map();
        for (i, (name, group)) in self.0.names.iter().zip(self.0).enumerate() {
            let key = name
                .as_ref()
                .map_or_else(|| i.to_string(), |name| format!("{i}/{name:?}"));
            map.key(&format_args!("{key}"));
            match group {
                Some(m) => map.value(&format_args!(
                    "{}..{}/{:?}",
                    m.start,
                    m.end,
                    Text(m.as_bytes())
                )),
                None => map.value(&None::<()>),
            };
        }
        map.finish()
    }
}

struct Text<'h>(&'h [u8]);

impl fmt::Debug for Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"")?;
        for chunk in self.0.utf8_chunks() {
            for c in chunk.valid().chars() {
                if matches!(c, '\x01'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x19' | '\x7f') {
                    write!(f, "\\x{:02x}", u32::from(c))?;
                } else {
                    write!(f, "{}", c.escape_debug())?;
                }
            }
            for byte in chunk.invalid() {
                write!(f, "\\x{byte:02x}")?;
            }
        }
        f.write_str("\"")
    }
}

impl Index<usize> for Captures<'_> {
    type Output = [u8];

    fn index(&self, i: usize) -> &[u8] {
        self.get(i)
            .unwrap_or_else(|| panic!("no group at index '{i}'"))
            .as_bytes()
    }
}

impl Index<&str> for Captures<'_> {
    type Output = [u8];

    fn index(&self, name: &str) -> &[u8] {
        self.name(name)
            .unwrap_or_else(|| panic!("no group named '{name}'"))
            .as_bytes()
    }
}

impl<'c, 'h> IntoIterator for &'c Captures<'h> {
    type Item = Option<Match<'h>>;
    type IntoIter = SubCaptureMatches<'c, 'h>;

    fn into_iter(self) -> SubCaptureMatches<'c, 'h> {
        self.iter()
    }
}

/// The iterator of [`Captures::iter`].
#[derive(Clone, Debug)]
pub struct SubCaptureMatches<'c, 'h> {
    caps: &'c Captures<'h>,
    groups: Range<usize>,
}

impl<'h> Iterator for SubCaptureMatches<'_, 'h> {
    type Item = Option<Match<'h>>;

    fn next(&mut self) -> Option<Option<Match<'h>>> {
        self.groups.next().map(|i| self.caps.get(i))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.groups.size_hint()
    }
}

impl ExactSizeIterator for SubCaptureMatches<'_, '_> {}

/// The iterator of [`Regex::captures_iter`](crate::Regex::captures_iter).
pub struct CaptureMatches<'r, 'h>(pub(crate) Matches<'r, 'h>);

impl<'h> Iterator for CaptureMatches<'_, 'h> {
    type Item = Captures<'h>;

    fn next(&mut self) -> Option<Captures<'h>> {
        let found = self.0.next()?;
        Some(Captures::of(&mut self.0.guard, found))
    }

    fn count(self) -> usize {
        self.0.count()
    }
}
