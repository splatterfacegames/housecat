//! Change values in a JSON document without rewriting the rest of it.
//!
//! A character card that another tool wrote has that tool's key order,
//! indentation, number spelling and escapes. Parsing it and serialising it
//! again keeps the values but not those bytes. This module finds where each
//! member of an object sits in the text, so a changed value can be put in
//! its place and every other byte left as it was.
//!
//! The scanner assumes the text already parsed as JSON; on anything else it
//! gives up (`None`) rather than guessing.

use std::ops::Range;

/// One `"key": value` of an object, as byte ranges into the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub key: String,
    /// The value, without the whitespace around it.
    pub value: Range<usize>,
}

/// Where an object and its members sit in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectSpans {
    /// The byte after the opening brace.
    pub inner_start: usize,
    /// The closing brace.
    pub close: usize,
    pub members: Vec<Member>,
}

impl ObjectSpans {
    pub fn members_named<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Member> + 'a {
        self.members.iter().filter(move |member| member.key == key)
    }

    /// Where a new member goes, and whether it needs a comma before it:
    /// straight after the last member, or after the opening brace.
    pub fn append_at(&self) -> (usize, bool) {
        match self.members.last() {
            Some(last) => (last.value.end, true),
            None => (self.inner_start, false),
        }
    }
}

fn skip_whitespace(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() && matches!(bytes[at], b' ' | b'\t' | b'\n' | b'\r') {
        at += 1;
    }
    at
}

/// The index after the string that starts at `at` (which must be a quote).
fn skip_string(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes.get(at) != Some(&b'"') {
        return None;
    }
    let mut index = at + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index + 1),
            _ => index += 1,
        }
    }
    None
}

/// The index after the value that starts at `at`.
fn skip_value(bytes: &[u8], at: usize) -> Option<usize> {
    match *bytes.get(at)? {
        b'"' => skip_string(bytes, at),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut index = at;
            while index < bytes.len() {
                match bytes[index] {
                    b'"' => {
                        index = skip_string(bytes, index)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(index + 1);
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
            None
        }
        _ => {
            // A number, true, false or null: up to the next delimiter.
            let mut index = at;
            while index < bytes.len() && !matches!(bytes[index], b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r') {
                index += 1;
            }
            (index > at).then_some(index)
        }
    }
}

/// The first byte of the document's value: past a byte order mark and any
/// whitespace.
pub fn document_start(text: &str) -> usize {
    let bom = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    skip_whitespace(text.as_bytes(), bom)
}

/// The members of the object whose opening brace is at `at`.
pub fn scan_object(text: &str, at: usize) -> Option<ObjectSpans> {
    let bytes = text.as_bytes();
    if bytes.get(at) != Some(&b'{') {
        return None;
    }
    let mut members = Vec::new();
    let mut index = skip_whitespace(bytes, at + 1);
    if bytes.get(index) == Some(&b'}') {
        return Some(ObjectSpans { inner_start: at + 1, close: index, members });
    }
    loop {
        let key_end = skip_string(bytes, index)?;
        let key: String = serde_json::from_str(text.get(index..key_end)?).ok()?;
        index = skip_whitespace(bytes, key_end);
        if bytes.get(index) != Some(&b':') {
            return None;
        }
        let value_start = skip_whitespace(bytes, index + 1);
        let value_end = skip_value(bytes, value_start)?;
        members.push(Member { key, value: value_start..value_end });
        index = skip_whitespace(bytes, value_end);
        match bytes.get(index)? {
            b',' => index = skip_whitespace(bytes, index + 1),
            b'}' => return Some(ObjectSpans { inner_start: at + 1, close: index, members }),
            _ => return None,
        }
    }
}

/// A replacement of `range` by `text`. An empty range is an insertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Splice {
    pub range: Range<usize>,
    pub text: String,
}

/// Apply `splices` to `source`. They must not overlap; insertions at the
/// same place keep the order they were given in.
pub fn apply(source: &str, mut splices: Vec<Splice>) -> Option<String> {
    // Stable, so equal starts keep their order; applied back to front.
    splices.sort_by_key(|splice| splice.range.start);
    let mut out = String::with_capacity(source.len() + splices.iter().map(|s| s.text.len()).sum::<usize>());
    let mut cursor = 0;
    for splice in &splices {
        if splice.range.start < cursor || splice.range.end > source.len() {
            return None;
        }
        out.push_str(source.get(cursor..splice.range.start)?);
        out.push_str(&splice.text);
        cursor = splice.range.end;
    }
    out.push_str(source.get(cursor..)?);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_are_found_whatever_the_layout() {
        let text = "\u{feff} {\r\n\t\"a\" : \"x, }\\\"\" ,\"b\":[1,{\"c\":\"]\"}],\n  \"n\": -1.50e3, \"t\":true,\"o\":{}\n}";
        let spans = scan_object(text, document_start(text)).unwrap();
        let found: Vec<(&str, &str)> =
            spans.members.iter().map(|m| (m.key.as_str(), &text[m.value.clone()])).collect();
        assert_eq!(
            found,
            [
                ("a", "\"x, }\\\"\""),
                ("b", "[1,{\"c\":\"]\"}]"),
                ("n", "-1.50e3"),
                ("t", "true"),
                ("o", "{}"),
            ]
        );
        assert_eq!(&text[spans.close..], "}");
    }

    #[test]
    fn an_escaped_key_is_read_as_the_key_it_names() {
        let text = r#"{"name":1}"#;
        let spans = scan_object(text, 0).unwrap();
        assert_eq!(spans.members[0].key, "name");
    }

    #[test]
    fn replacing_one_value_leaves_every_other_byte() {
        let text = "{\n    \"keep\": 1.0,\n    \"change\": \"old\",\n    \"after\": [ ]\n}\n";
        let spans = scan_object(text, 0).unwrap();
        let member = spans.members_named("change").next().unwrap();
        let out = apply(text, vec![Splice { range: member.value.clone(), text: "\"new\"".into() }]).unwrap();
        assert_eq!(out, text.replace("\"old\"", "\"new\""));
    }

    #[test]
    fn a_new_member_goes_after_the_last_one() {
        let text = "{ \"a\": 1 }";
        let (at, comma) = scan_object(text, 0).unwrap().append_at();
        assert!(comma);
        let out = apply(text, vec![Splice { range: at..at, text: ",\"b\":2".into() }]).unwrap();
        assert_eq!(out, "{ \"a\": 1,\"b\":2 }");

        let (at, comma) = scan_object("{}", 0).unwrap().append_at();
        assert!(!comma);
        assert_eq!(apply("{}", vec![Splice { range: at..at, text: "\"b\":2".into() }]).unwrap(), "{\"b\":2}");
    }

    #[test]
    fn text_that_is_not_an_object_is_refused() {
        assert!(scan_object("[1]", 0).is_none());
        assert!(scan_object("{\"a\" 1}", 0).is_none());
        assert!(scan_object("{\"a\": \"unterminated}", 0).is_none());
    }
}
