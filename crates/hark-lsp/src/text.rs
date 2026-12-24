//! Converts byte offsets to the positions of the protocol, and finds what an edit changed.

use std::ops::Range;

use lsp_types::{Position, PositionEncodingKind};

/// What the protocol counts columns in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    Utf8,
    Utf16,
}

impl Encoding {
    /// The best of what the editor offers. Every editor knows UTF-16.
    pub(crate) fn choose(offered: Option<&[PositionEncodingKind]>) -> Self {
        if offered.is_some_and(|kinds| kinds.contains(&PositionEncodingKind::UTF8)) {
            Self::Utf8
        } else {
            Self::Utf16
        }
    }

    pub(crate) const fn kind(self) -> PositionEncodingKind {
        match self {
            Self::Utf8 => PositionEncodingKind::UTF8,
            Self::Utf16 => PositionEncodingKind::UTF16,
        }
    }
}

/// The position of a byte offset. A line ends with `\n`, `\r\n` or `\r`.
pub(crate) fn position(text: &str, offset: usize, encoding: Encoding) -> Position {
    let bytes = text.as_bytes();
    let mut offset = offset.min(bytes.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let mut line = 0;
    let mut start = 0;
    for (at, byte) in bytes[..offset].iter().enumerate() {
        if *byte == b'\n' || (*byte == b'\r' && bytes.get(at + 1) != Some(&b'\n')) {
            line += 1;
            start = at + 1;
        }
    }
    let before = &text[start..offset];
    let column = match encoding {
        Encoding::Utf8 => before.len(),
        Encoding::Utf16 => before.encode_utf16().count(),
    };
    Position {
        line,
        character: u32::try_from(column).unwrap_or(u32::MAX),
    }
}

/// The byte offset of a position. One behind the end of its line is at that end.
pub(crate) fn offset(text: &str, position: Position, encoding: Encoding) -> usize {
    let mut rest = text;
    for _ in 0..position.line {
        let Some(end) = rest.find(['\n', '\r']) else {
            return text.len();
        };
        let is_pair = rest[end..].starts_with("\r\n");
        rest = &rest[end + if is_pair { 2 } else { 1 }..];
    }
    let start = text.len() - rest.len();
    let line = rest.split(['\n', '\r']).next().unwrap_or_default();
    let mut left = usize::try_from(position.character).unwrap_or(usize::MAX);
    for (at, c) in line.char_indices() {
        let width = match encoding {
            Encoding::Utf8 => c.len_utf8(),
            Encoding::Utf16 => c.len_utf16(),
        };
        if left < width {
            return start + at;
        }
        left -= width;
    }
    start + line.len()
}

/// The lines that differ: where they are in `old`, and what replaces them. An editor keeps
/// the cursor and folds in lines that an edit leaves out.
pub(crate) fn difference<'a>(old: &str, new: &'a str) -> Option<(Range<usize>, &'a str)> {
    if old == new {
        return None;
    }
    let same = |(a, b): &(&str, &str)| a == b;
    let start: usize = old
        .split_inclusive('\n')
        .zip(new.split_inclusive('\n'))
        .take_while(same)
        .map(|(line, _)| line.len())
        .sum();
    let end: usize = old[start..]
        .split_inclusive('\n')
        .rev()
        .zip(new[start..].split_inclusive('\n').rev())
        .take_while(same)
        .map(|(line, _)| line.len())
        .sum();
    Some((start..old.len() - end, &new[start..new.len() - end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_count_in_the_agreed_unit() {
        let text = "a\r\n\"é😀\" x\rb\n";
        let at = |needle, encoding| {
            let position = position(text, text.find(needle).unwrap(), encoding);
            (position.line, position.character)
        };
        assert_eq!(at("x", Encoding::Utf8), (1, 9));
        assert_eq!(at("x", Encoding::Utf16), (1, 6));
        assert_eq!(at("b", Encoding::Utf8), (2, 0));
        assert_eq!(position(text, 999, Encoding::Utf8).line, 3);
    }

    #[test]
    fn positions_and_offsets_agree() {
        let text = "a\r\n\"é😀\" x\rb\n\nc";
        for encoding in [Encoding::Utf8, Encoding::Utf16] {
            for (at, _) in text.char_indices().filter(|(at, _)| *at != 2) {
                let position = position(text, at, encoding);
                assert_eq!(offset(text, position, encoding), at, "{encoding:?}");
            }
        }
        let far = |line, character| offset(text, Position { line, character }, Encoding::Utf8);
        assert_eq!(far(0, 99), 1);
        assert_eq!(far(99, 0), text.len());
        // In the middle of a character.
        assert_eq!(far(1, 2), 4);
    }

    #[test]
    fn an_edit_covers_only_the_lines_that_differ() {
        let cases = [
            ("a\nb\nc\n", "a\nB\nc\n"),
            ("a\nb\n", "a\nb\nc\n"),
            ("a\na\na\n", "a\na\n"),
            ("a", "a\n"),
            ("", "a\n"),
            ("a\r\nb\r\n", "a\nb\n"),
            ("x\n\n\ny\n", "x\n\ny\n"),
        ];
        for (old, new) in cases {
            let (range, text) = difference(old, new).unwrap();
            let edited = format!("{}{text}{}", &old[..range.start], &old[range.end..]);
            assert_eq!(edited, new);
        }
        let (range, text) = difference("a\nb\nc\n", "a\nB\nc\n").unwrap();
        assert_eq!((range, text), (2..4, "B\n"));
        assert_eq!(difference("a", "a"), None);
    }
}
