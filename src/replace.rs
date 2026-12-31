use std::borrow::Cow;

use haymdall::memchr;

use super::Captures;

/// What [`Regex::replace`](crate::Regex::replace) and its other forms write
/// in place of a match.
///
/// Byte strings are templates, whose references to groups
/// [`Captures::expand`] replaces. [`NoExpand`] writes a byte string as it is.
/// A closure takes the [`Captures`] of the match and returns the bytes to
/// write.
pub trait Replacer {
    /// Appends what replaces the match of `caps` to `dst`.
    fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Vec<u8>);

    /// The bytes that replace every match, if they depend on no match. The
    /// search then leaves the groups out.
    fn no_expansion(&mut self) -> Option<Cow<'_, [u8]>> {
        None
    }

    /// A replacer that borrows this one, so that several calls can use it.
    fn by_ref(&mut self) -> ReplacerRef<'_, Self> {
        ReplacerRef(self)
    }
}

macro_rules! template {
    ($([$($generics:tt)*] $text:ty),+ $(,)?) => {
        $(
            impl<$($generics)*> Replacer for $text {
                fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Vec<u8>) {
                    caps.expand(AsRef::<[u8]>::as_ref(self), dst);
                }

                fn no_expansion(&mut self) -> Option<Cow<'_, [u8]>> {
                    let text = AsRef::<[u8]>::as_ref(self);
                    memchr(b'$', text).is_none().then_some(Cow::Borrowed(text))
                }
            }
        )+
    };
}

template!(
    [] &[u8],
    [const N: usize] &[u8; N],
    [const N: usize] [u8; N],
    [] Vec<u8>,
    [] &Vec<u8>,
    [] Cow<'_, [u8]>,
    [] &Cow<'_, [u8]>,
);

impl<F, T> Replacer for F
where
    F: FnMut(&Captures<'_>) -> T,
    T: AsRef<[u8]>,
{
    fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Vec<u8>) {
        dst.extend_from_slice(self(caps).as_ref());
    }
}

/// The replacer of [`Replacer::by_ref`].
#[derive(Debug)]
pub struct ReplacerRef<'a, R: ?Sized>(&'a mut R);

impl<R: Replacer + ?Sized> Replacer for ReplacerRef<'_, R> {
    fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Vec<u8>) {
        self.0.replace_append(caps, dst);
    }

    fn no_expansion(&mut self) -> Option<Cow<'_, [u8]>> {
        self.0.no_expansion()
    }
}

/// A replacer that writes its bytes as they are, `$` included.
#[derive(Clone, Debug)]
pub struct NoExpand<'s>(pub &'s [u8]);

impl Replacer for NoExpand<'_> {
    fn replace_append(&mut self, _: &Captures<'_>, dst: &mut Vec<u8>) {
        dst.extend_from_slice(self.0);
    }

    fn no_expansion(&mut self) -> Option<Cow<'_, [u8]>> {
        Some(Cow::Borrowed(self.0))
    }
}

/// [`Captures::expand`].
pub(crate) fn expand(caps: &Captures<'_>, mut template: &[u8], dst: &mut Vec<u8>) {
    while let Some(at) = memchr(b'$', template) {
        dst.extend_from_slice(&template[..at]);
        template = &template[at + 1..];
        if let Some(rest) = template.strip_prefix(b"$") {
            dst.push(b'$');
            template = rest;
        } else if let Some((group, rest)) = reference(template) {
            let found = match group.parse() {
                Ok(i) => caps.get(i),
                Err(_) => caps.name(group),
            };
            if let Some(m) = found {
                dst.extend_from_slice(m.as_bytes());
            }
            template = rest;
        } else {
            dst.push(b'$');
        }
    }
    dst.extend_from_slice(template);
}

/// The name or the number of the group that `text` refers to right after a
/// `$`, and what follows it.
fn reference(text: &[u8]) -> Option<(&str, &[u8])> {
    let (group, rest) = if let Some(braced) = text.strip_prefix(b"{") {
        let end = memchr(b'}', braced)?;
        (&braced[..end], &braced[end + 1..])
    } else {
        let end = text
            .iter()
            .position(|&b| !b.is_ascii_alphanumeric() && b != b'_')
            .unwrap_or(text.len());
        if end == 0 {
            return None;
        }
        text.split_at(end)
    };
    Some((std::str::from_utf8(group).ok()?, rest))
}
