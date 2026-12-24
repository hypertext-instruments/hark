//! Functions that answer a question.

use hark_har::url::parse_ip;
use std::net::IpAddr;

/// Whether `host` is `domain` or a subdomain of it.
pub(crate) fn in_domain(host: &[u8], domain: &[u8]) -> bool {
    let trim = |name: &[u8]| name.strip_suffix(b".").unwrap_or(name).to_ascii_lowercase();
    let (host, domain) = (trim(host), trim(domain));
    !domain.is_empty()
        && host
            .strip_suffix(domain.as_slice())
            .is_some_and(|rest| rest.is_empty() || rest.ends_with(b"."))
}

/// Whether an address is in a network such as `10.0.0.0/8`, or is the address given alone.
/// `None` if either is malformed.
pub(crate) fn in_cidr(address: &[u8], network: &[u8]) -> Option<bool> {
    let slash = network.iter().position(|&b| b == b'/');
    let (base, prefix) = match slash {
        Some(at) => (&network[..at], Some(&network[at + 1..])),
        None => (network, None),
    };
    let base = parse_ip(base)?;
    let mut address = parse_ip(address)?;
    if base.is_ipv4() {
        // `::ffff:10.0.0.1` is an IPv4 address.
        address = address.to_canonical();
    }
    let (address, base, width) = match (address, base) {
        (IpAddr::V4(a), IpAddr::V4(b)) => (u128::from(a.to_bits()), u128::from(b.to_bits()), 32),
        (IpAddr::V6(a), IpAddr::V6(b)) => (a.to_bits(), b.to_bits(), 128),
        _ => return Some(false),
    };
    let prefix = match prefix {
        Some(prefix) => std::str::from_utf8(prefix).ok()?.parse::<u32>().ok()?,
        None => width,
    };
    let host_bits = u32::checked_sub(width, prefix)?;
    // Shifting by the whole width is an overflow, and leaves nothing to compare.
    let network = |bits: u128| bits.checked_shr(host_bits).unwrap_or(0);
    Some(network(address) == network(base))
}

#[cfg(test)]
mod tests {
    use crate::functions::{assert_holds, assert_undefined, holds};

    #[test]
    fn domains_match_on_label_boundaries() {
        assert_holds(&[
            r#"in_domain("shop.example", "shop.example")"#,
            r#"in_domain("A.Shop.Example.", ["x.example", "shop.example"])"#,
        ]);
        for condition in [
            r#"in_domain("evilshop.example", "shop.example")"#,
            r#"in_domain("shop.example", "a.shop.example")"#,
            r#"in_domain("shop.example", [])"#,
            r#"in_domain("shop.example", "")"#,
        ] {
            assert_eq!(holds(condition), Some(false), "{condition}");
        }
        assert_undefined(&[r#"in_domain(request.url.host, "shop.example")"#]);
    }

    #[test]
    fn addresses_match_networks() {
        assert_holds(&[
            r#"in_cidr("10.1.2.3", "10.0.0.0/8")"#,
            r#"in_cidr("[2001:db8::1]", ["10.0.0.0/8", "2001:db8::/32"])"#,
            r#"in_cidr("::ffff:10.1.2.3", "10.0.0.0/8")"#,
            r#"in_cidr("10.1.2.3", "10.1.2.3")"#,
            r#"in_cidr("1.2.3.4", "0.0.0.0/0")"#,
            r#"in_cidr("::1", "::/0")"#,
        ]);
        assert_eq!(holds(r#"in_cidr("11.0.0.1", "10.0.0.0/8")"#), Some(false));
        assert_eq!(holds(r#"in_cidr("11.0.0.1", "::/0")"#), Some(false));
        assert_undefined(&[
            r#"in_cidr("nope", "10.0.0.0/8")"#,
            r#"in_cidr("10.0.0.1", "10.0.0.0/33")"#,
        ]);
    }
}
