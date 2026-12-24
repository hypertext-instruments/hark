//! Converts between the URIs of the protocol and the paths of the compiler, which have `/`
//! between their parts on every system.

use std::fmt::Write as _;
use std::str::FromStr as _;

use lsp_types::Uri;

/// The path of a `file:` URI on this computer.
pub(crate) fn to_path(uri: &Uri) -> Option<String> {
    let path = uri.as_str().strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    if !path.starts_with('/') {
        return None;
    }
    let path = decode(path)?;
    // `/c:/rules` on Windows.
    match path.as_bytes() {
        [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => Some(format!(
            "{}{}",
            drive.to_ascii_uppercase() as char,
            &path[2..]
        )),
        _ => Some(path),
    }
}

/// The `file:` URI of an absolute path.
pub(crate) fn from_path(path: &str) -> Option<Uri> {
    let mut uri = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            write!(uri, "%{byte:02X}").ok()?;
        }
    }
    Uri::from_str(&uri).ok()
}

/// Whether a path does not depend on a current directory.
pub(crate) fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || matches!(path.as_bytes(), [_, b':', b'/', ..])
}

fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let mut digit = || char::from(rest.next()?).to_digit(16);
            bytes.push(u8::try_from(digit()? * 16 + digit()?).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(uri: &str) -> Option<String> {
        to_path(&uri.parse().unwrap())
    }

    #[test]
    fn paths_survive_a_round_trip() {
        for name in ["/rules/a.hark", "/my rules/é#1?%20.hark", "C:/rules/a.hark"] {
            assert_eq!(to_path(&from_path(name).unwrap()).as_deref(), Some(name));
        }
    }

    #[test]
    fn editors_write_uris_in_different_ways() {
        assert_eq!(path("file:///c%3A/a%20b.hark").unwrap(), "C:/a b.hark");
        assert_eq!(path("file://localhost/a.hark").unwrap(), "/a.hark");
        assert_eq!(path("untitled:Untitled-1"), None);
        assert_eq!(path("file://server/share/a.hark"), None);
        assert_eq!(path("file:///%FF"), None);
    }
}
