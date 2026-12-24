//! Splits a URL as it was recorded.
//!
//! Nothing is normalized beyond what a part's description says, because rules match the
//! bytes that were sent.

use std::net::IpAddr;

/// The parts of a URL. A part that is absent is empty or `None`; only `userinfo`, `query`
/// and `fragment` are never `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Url<'a> {
    raw: &'a [u8],
    scheme: Option<&'a [u8]>,
    userinfo: &'a [u8],
    host: Option<&'a [u8]>,
    port: Port,
    path: &'a [u8],
    query: &'a [u8],
    fragment: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Port {
    Default,
    Explicit(u16),
    Invalid,
}

impl<'a> Url<'a> {
    /// Splits `raw`. Text that is not a URL gives a value with few parts, not an error.
    #[must_use]
    pub fn parse(raw: &'a [u8]) -> Self {
        let (rest, fragment) = split_at_byte(raw, |b| b == b'#');
        let (rest, query) = split_at_byte(rest, |b| b == b'?');
        let (scheme, rest) = split_scheme(rest);
        let (authority, path) = match rest.strip_prefix(b"//") {
            Some(rest) => {
                let end = rest.iter().position(|&b| b == b'/').unwrap_or(rest.len());
                (Some(&rest[..end]), &rest[end..])
            }
            None => (None, rest),
        };
        let (userinfo, host_port) =
            authority.map_or((&[][..], &[][..]), |authority| {
                match authority.iter().rposition(|&b| b == b'@') {
                    Some(at) => (&authority[..at], &authority[at + 1..]),
                    None => (&[][..], authority),
                }
            });
        let (host, port) = split_port(host_port);
        let host = host.strip_suffix(b".").unwrap_or(host);
        Self {
            raw,
            scheme,
            userinfo,
            host: (!host.is_empty()).then_some(host),
            port,
            path,
            query,
            fragment,
        }
    }

    /// The scheme, in lower case.
    #[must_use]
    pub fn scheme(&self) -> Option<Vec<u8>> {
        self.scheme.map(<[u8]>::to_ascii_lowercase)
    }

    /// What comes before `@`.
    #[must_use]
    pub const fn userinfo(&self) -> &'a [u8] {
        self.userinfo
    }

    /// The host, in lower case and without a trailing dot. IPv6 addresses keep their
    /// brackets.
    #[must_use]
    pub fn host(&self) -> Option<Vec<u8>> {
        self.host.map(<[u8]>::to_ascii_lowercase)
    }

    /// The registrable domain of the host, from the Public Suffix List. An address, or a
    /// host with no registrable domain such as `localhost`, is its own site.
    #[must_use]
    pub fn site(&self) -> Option<Vec<u8>> {
        let host = self.host()?;
        if host.starts_with(b"[") || parse_ip(&host).is_some() {
            return Some(host);
        }
        let site = psl::domain(&host).map(|domain| domain.as_bytes().to_vec());
        Some(site.unwrap_or(host))
    }

    /// The port, or the scheme's default.
    #[must_use]
    pub fn port(&self) -> Option<u16> {
        match self.port {
            Port::Explicit(port) => Some(port),
            Port::Default => self.host.and_then(|_| self.default_port()),
            Port::Invalid => None,
        }
    }

    /// The scheme, host, and port unless it is the default.
    #[must_use]
    pub fn origin(&self) -> Option<Vec<u8>> {
        let mut origin = self.scheme()?;
        origin.extend_from_slice(b"://");
        origin.extend_from_slice(&self.host()?);
        let port = self.port();
        if port != self.default_port() {
            origin.extend_from_slice(format!(":{}", port?).as_bytes());
        }
        Some(origin)
    }

    /// The path. A URL with a host and nothing after it has the path `/`.
    #[must_use]
    pub const fn path(&self) -> &'a [u8] {
        if self.path.is_empty() && self.host.is_some() {
            b"/"
        } else {
            self.path
        }
    }

    /// The parts of the path between slashes, leaving out empty ones.
    pub fn segments(&self) -> impl Iterator<Item = &'a [u8]> + use<'a> {
        self.path
            .split(|&b| b == b'/')
            .filter(|segment| !segment.is_empty())
    }

    /// What follows the last slash of the path.
    #[must_use]
    pub fn filename(&self) -> &'a [u8] {
        let start = self.path.iter().rposition(|&b| b == b'/');
        &self.path[start.map_or(0, |at| at + 1)..]
    }

    /// What follows the last dot of the file name, in lower case.
    #[must_use]
    pub fn ext(&self) -> Vec<u8> {
        let name = self.filename();
        name.iter()
            .rposition(|&b| b == b'.')
            .map_or_else(Vec::new, |at| name[at + 1..].to_ascii_lowercase())
    }

    /// What follows `?`.
    #[must_use]
    pub const fn query(&self) -> &'a [u8] {
        self.query
    }

    /// What follows `#`.
    #[must_use]
    pub const fn fragment(&self) -> &'a [u8] {
        self.fragment
    }

    /// The whole URL, percent-decoded once.
    #[must_use]
    pub fn decoded(&self) -> Vec<u8> {
        percent_decode(self.raw)
    }

    fn default_port(&self) -> Option<u16> {
        match self.scheme()?.as_slice() {
            b"http" | b"ws" => Some(80),
            b"https" | b"wss" => Some(443),
            b"ftp" => Some(21),
            _ => None,
        }
    }
}

/// Splits at the first byte that `is_separator`, leaving that byte out of both halves.
fn split_at_byte(text: &[u8], is_separator: impl Fn(u8) -> bool) -> (&[u8], &[u8]) {
    match text.iter().position(|&b| is_separator(b)) {
        Some(at) => (&text[..at], &text[at + 1..]),
        None => (text, &[]),
    }
}

fn split_scheme(text: &[u8]) -> (Option<&[u8]>, &[u8]) {
    let is_scheme = |scheme: &[u8]| {
        scheme.first().is_some_and(u8::is_ascii_alphabetic)
            && scheme
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b))
    };
    match text.iter().position(|&b| b == b':') {
        Some(at) if is_scheme(&text[..at]) => (Some(&text[..at]), &text[at + 1..]),
        _ => (None, text),
    }
}

fn split_port(host_port: &[u8]) -> (&[u8], Port) {
    // The colons inside an IPv6 address are not port separators.
    let from = host_port.iter().rposition(|&b| b == b']').unwrap_or(0);
    let Some(colon) = host_port[from..].iter().position(|&b| b == b':') else {
        return (host_port, Port::Default);
    };
    let (host, port) = host_port.split_at(from + colon);
    let port = match &port[1..] {
        [] => Port::Default,
        digits if digits.iter().all(u8::is_ascii_digit) => std::str::from_utf8(digits)
            .ok()
            .and_then(|digits| digits.parse().ok())
            .map_or(Port::Invalid, Port::Explicit),
        _ => Port::Invalid,
    };
    (host, port)
}

/// Parses an IP address, with or without brackets.
#[must_use]
pub fn parse_ip(text: &[u8]) -> Option<IpAddr> {
    let text = std::str::from_utf8(text).ok()?;
    let inner = text
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'));
    inner.unwrap_or(text).parse().ok()
}

/// Replaces each `%XX` with the byte it stands for. Any other `%` is kept.
#[must_use]
pub fn percent_decode(text: &[u8]) -> Vec<u8> {
    let digit = |at: usize| {
        let digit = char::from(*text.get(at)?).to_digit(16)?;
        u8::try_from(digit).ok()
    };
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if text[at] == b'%' {
            if let (Some(high), Some(low)) = (digit(at + 1), digit(at + 2)) {
                out.push(high << 4 | low);
                at += 3;
                continue;
            }
        }
        out.push(text[at]);
        at += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: Option<Vec<u8>>) -> Option<String> {
        bytes.map(|bytes| String::from_utf8(bytes).unwrap())
    }

    #[test]
    fn splits_the_example_in_the_spec() {
        let url = Url::parse(b"https://api.shop.example:8443/v1/app.js?to=%2Fhome");
        assert_eq!(text(url.scheme()).unwrap(), "https");
        assert_eq!(url.userinfo(), b"");
        assert_eq!(text(url.host()).unwrap(), "api.shop.example");
        assert_eq!(text(url.site()).unwrap(), "shop.example");
        assert_eq!(url.port(), Some(8443));
        assert_eq!(text(url.origin()).unwrap(), "https://api.shop.example:8443");
        assert_eq!(url.path(), b"/v1/app.js");
        assert_eq!(url.segments().collect::<Vec<_>>(), [&b"v1"[..], b"app.js"]);
        assert_eq!(url.filename(), b"app.js");
        assert_eq!(url.ext(), b"js");
        assert_eq!(url.query(), b"to=%2Fhome");
        assert_eq!(url.fragment(), b"");
        assert_eq!(
            url.decoded(),
            b"https://api.shop.example:8443/v1/app.js?to=/home"
        );
    }

    #[test]
    fn hosts_are_normalized() {
        let url = Url::parse(b"HTTPS://user:p@ss@WWW.Example.CO.UK.:443");
        assert_eq!(url.userinfo(), b"user:p@ss");
        assert_eq!(text(url.host()).unwrap(), "www.example.co.uk");
        assert_eq!(text(url.site()).unwrap(), "example.co.uk");
        assert_eq!(text(url.origin()).unwrap(), "https://www.example.co.uk");
        assert_eq!(url.path(), b"/");
    }

    #[test]
    fn addresses_and_bare_names_are_their_own_site() {
        for (url, site) in [
            ("http://10.0.0.1:80/", "10.0.0.1"),
            ("http://[::1]:8080/", "[::1]"),
            ("http://localhost/", "localhost"),
            ("https://co.uk/", "co.uk"),
        ] {
            assert_eq!(text(Url::parse(url.as_bytes()).site()).unwrap(), site);
        }
        assert_eq!(Url::parse(b"http://[::1]:8080/").port(), Some(8080));
    }

    #[test]
    fn missing_parts_are_absent() {
        let relative = Url::parse(b"/home?x#y");
        assert_eq!((relative.scheme(), relative.host()), (None, None));
        assert_eq!((relative.port(), relative.origin()), (None, None));
        assert_eq!(
            (relative.path(), relative.query()),
            (&b"/home"[..], &b"x"[..])
        );
        assert_eq!(Url::parse(b"").path(), b"");
        assert_eq!(Url::parse(b"data:text/plain,a/b").host(), None);
        assert_eq!(Url::parse(b"http://a:99999/").port(), None);
        assert_eq!(Url::parse(b"http://a:99999/").origin(), None);
        assert_eq!(Url::parse(b"foo://a:7/").port(), Some(7));
        assert_eq!(
            text(Url::parse(b"//cdn.example/x").host()).unwrap(),
            "cdn.example"
        );
    }

    #[test]
    fn percent_decoding_keeps_what_is_not_an_escape() {
        assert_eq!(percent_decode(b"%41%zz%4%25%"), b"A%zz%4%%");
    }
}
