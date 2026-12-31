use std::sync::OnceLock;

use runicode::charset::{CaseMode, CharSet};
use runicode::{self as ucd, BinaryProperty, CategoryGroup, GeneralCategory, Property, Script};

pub(crate) const MAX: u32 = 0x10_ffff;

const FOLD: CaseMode = CaseMode {
    unicode: true,
    restrict: false,
    turkish: false,
    max: MAX,
};

fn category(category: GeneralCategory) -> Vec<(u32, u32)> {
    ucd::property_ranges(Property::GeneralCategory(category))
}

fn binary(property: BinaryProperty) -> Vec<(u32, u32)> {
    ucd::property_ranges(Property::Binary(property))
}

fn union(parts: &[Vec<(u32, u32)>]) -> Vec<(u32, u32)> {
    CharSet::from_ranges(parts.concat()).ranges().to_vec()
}

pub(crate) fn digit() -> &'static [(u32, u32)] {
    static SET: OnceLock<Vec<(u32, u32)>> = OnceLock::new();
    SET.get_or_init(|| category(GeneralCategory::DecimalNumber))
}

pub(crate) fn space() -> &'static [(u32, u32)] {
    static SET: OnceLock<Vec<(u32, u32)>> = OnceLock::new();
    SET.get_or_init(|| binary(BinaryProperty::WhiteSpace))
}

pub(crate) fn word() -> &'static [(u32, u32)] {
    static SET: OnceLock<Vec<(u32, u32)>> = OnceLock::new();
    SET.get_or_init(|| {
        union(&[
            binary(BinaryProperty::Alphabetic),
            ucd::property_ranges(Property::CategoryGroup(CategoryGroup::Mark)),
            category(GeneralCategory::DecimalNumber),
            category(GeneralCategory::ConnectorPunctuation),
            binary(BinaryProperty::JoinControl),
        ])
    })
}

pub(crate) fn is_word_char(c: u32) -> bool {
    if c < 0x80 {
        return (c as u8).is_ascii_alphanumeric() || c == u32::from(b'_');
    }
    let set = word();
    let idx = set.partition_point(|r| r.1 < c);
    set.get(idx).is_some_and(|r| r.0 <= c)
}

fn normalize(text: &str) -> String {
    let bytes = text.as_bytes();
    let prefixed = bytes.len() >= 2 && bytes[..2].eq_ignore_ascii_case(b"is");
    let mut name: String = bytes[if prefixed { 2 } else { 0 }..]
        .iter()
        .filter(|b| b.is_ascii() && !matches!(b, b' ' | b'_' | b'-'))
        .map(|b| char::from(b.to_ascii_lowercase()))
        .collect();
    if prefixed && name == "c" {
        name.insert_str(0, "is");
    }
    name
}

fn general_category(name: &str) -> Option<Vec<(u32, u32)>> {
    match name {
        "any" => Some(vec![(0, MAX)]),
        "assigned" => Some(negate(&category(GeneralCategory::Unassigned), MAX)),
        "ascii" => Some(vec![(0, 0x7f)]),
        _ => valued("gc", name),
    }
}

fn script_extensions(name: &str) -> Option<Vec<(u32, u32)>> {
    let property = ucd::lookup_property_value(b"scx", name.as_bytes())?;
    let mut set = ucd::property_ranges(property);
    if let Property::ScriptExtensions(script @ (Script::Common | Script::Inherited)) = property {
        let listed = |c: u32| {
            let list = ucd::script_extensions(c);
            list.is_empty() || list.contains(&script)
        };
        let mut kept = Vec::new();
        for (lo, hi) in set {
            let mut c = lo;
            while c <= hi {
                if listed(c) {
                    let first = c;
                    while c < hi && listed(c + 1) {
                        c += 1;
                    }
                    kept.push((first, c));
                }
                c += 1;
            }
        }
        set = kept;
    }
    Some(set)
}

fn valued(key: &str, value: &str) -> Option<Vec<(u32, u32)>> {
    ucd::lookup_property_value(key.as_bytes(), value.as_bytes()).map(ucd::property_ranges)
}

fn by_value(key: &str, value: &str) -> Option<Vec<(u32, u32)>> {
    match key {
        "gc" | "generalcategory" => general_category(value),
        "scx" | "scriptextensions" => script_extensions(value),
        _ => valued(key, value),
    }
}

pub(crate) fn property(text: &str) -> Option<Vec<(u32, u32)>> {
    let (key, value, negated) = if let Some((k, v)) = text.split_once("!=") {
        (Some(k), v, true)
    } else if let Some((k, v)) = text.split_once(['=', ':']) {
        (Some(k), v, false)
    } else {
        (None, text, false)
    };
    let value = normalize(value);
    let set = match key {
        None => general_category(&value)
            .or_else(|| valued("sc", &value))
            .or_else(|| ucd::lookup_binary_property(value.as_bytes()).map(binary))?,
        Some(key) => by_value(&normalize(key), &value)?,
    };
    Some(if negated { negate(&set, MAX) } else { set })
}

pub(crate) fn fold(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    CharSet::from_ranges(ranges.to_vec())
        .case_closure(FOLD)
        .ranges()
        .to_vec()
}

pub(crate) fn fold_ascii(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut out = ranges.to_vec();
    for &(lo, hi) in ranges {
        let (a, b) = (lo.max(u32::from(b'a')), hi.min(u32::from(b'z')));
        if a <= b {
            out.push((a - 32, b - 32));
        }
        let (a, b) = (lo.max(u32::from(b'A')), hi.min(u32::from(b'Z')));
        if a <= b {
            out.push((a + 32, b + 32));
        }
    }
    normalize_ranges(out)
}

pub(crate) fn normalize_ranges(ranges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    CharSet::from_ranges(ranges).ranges().to_vec()
}

pub(crate) fn negate(ranges: &[(u32, u32)], max: u32) -> Vec<(u32, u32)> {
    CharSet::from_ranges(ranges.to_vec())
        .negate(max)
        .ranges()
        .to_vec()
}

pub(crate) fn intersect(a: &[(u32, u32)], b: &[(u32, u32)]) -> Vec<(u32, u32)> {
    CharSet::from_ranges(a.to_vec())
        .intersect(&CharSet::from_ranges(b.to_vec()))
        .ranges()
        .to_vec()
}

pub(crate) fn subtract(a: &[(u32, u32)], b: &[(u32, u32)], max: u32) -> Vec<(u32, u32)> {
    CharSet::from_ranges(a.to_vec())
        .subtract(&CharSet::from_ranges(b.to_vec()), max)
        .ranges()
        .to_vec()
}

pub(crate) fn symmetric_difference(
    a: &[(u32, u32)],
    b: &[(u32, u32)],
    max: u32,
) -> Vec<(u32, u32)> {
    CharSet::from_ranges(a.to_vec())
        .xor(&CharSet::from_ranges(b.to_vec()), max)
        .ranges()
        .to_vec()
}
