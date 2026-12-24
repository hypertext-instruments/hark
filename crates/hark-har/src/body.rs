//! The decoded view of request and response bodies.

use std::sync::Arc;

use base64::Engine as _;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use encoding_rs::{Encoding, REPLACEMENT, UTF_8};

use crate::json::{Json, JsonMap};
use crate::url::percent_decode;
use crate::{Text, model};

const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Decodes Base64 in either alphabet, with or without padding, ignoring whitespace.
#[must_use]
pub fn base64_decode(text: &[u8]) -> Option<Vec<u8>> {
    let standard: Vec<u8> = text
        .iter()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|&b| match b {
            b'-' => b'+',
            b'_' => b'/',
            b => b,
        })
        .collect();
    LENIENT.decode(standard).ok()
}

/// A MIME type in lower case, without parameters.
#[must_use]
pub fn mime_essence(mime: &[u8]) -> Vec<u8> {
    let end = mime.iter().position(|&b| b == b';').unwrap_or(mime.len());
    mime[..end].trim_ascii().to_ascii_lowercase()
}

/// The encoding named by a MIME type's `charset`, if it is known and is not UTF-8.
fn declared_charset(mime: &[u8]) -> Option<&'static Encoding> {
    let label = mime.split(|&b| b == b';').skip(1).find_map(|parameter| {
        let equals = parameter.iter().position(|&b| b == b'=')?;
        let name = parameter[..equals].trim_ascii();
        name.eq_ignore_ascii_case(b"charset")
            .then(|| parameter[equals + 1..].trim_ascii())
    })?;
    let label = label
        .strip_prefix(b"\"")
        .and_then(|label| label.strip_suffix(b"\""))
        .unwrap_or(label);
    // `REPLACEMENT` stands for encodings that are recognized only to be refused.
    Encoding::for_label(label).filter(|&encoding| encoding != UTF_8 && encoding != REPLACEMENT)
}

/// The decoded response body, given `response.content`.
///
/// # Errors
///
/// Returns a message for the user when the stored body cannot be decoded.
pub(crate) fn response_body(content: &JsonMap) -> Result<Option<Text>, &'static str> {
    let Some(text) = content.get("text").and_then(Json::as_str) else {
        return Ok(None);
    };
    let is_base64 = content
        .get("encoding")
        .and_then(Json::as_str)
        .is_some_and(|encoding| encoding.eq_ignore_ascii_case(b"base64"));
    if !is_base64 {
        // A JSON string is Unicode already, whatever charset the response declared.
        return Ok(Some(Arc::clone(text)));
    }
    let bytes = base64_decode(text).ok_or("response body is not valid Base64")?;
    let charset = content
        .get("mimeType")
        .and_then(Json::as_str)
        .and_then(|mime| declared_charset(mime));
    Ok(Some(match charset {
        Some(charset) => {
            let (text, _) = charset.decode_with_bom_removal(&bytes);
            text.as_bytes().into()
        }
        None => bytes.into(),
    }))
}

/// The request body, given `request.postData`.
pub(crate) fn request_body(post_data: &JsonMap) -> Option<Text> {
    if let Some(text) = post_data.get("text").and_then(Json::as_str) {
        return Some(Arc::clone(text));
    }
    let params = post_data.get("params")?.as_array()?;
    let mut body = Vec::new();
    for param in params.iter().filter_map(Json::as_object) {
        if !body.is_empty() {
            body.push(b'&');
        }
        form_encode(model::member(param, "name"), &mut body);
        body.push(b'=');
        form_encode(model::member(param, "value"), &mut body);
    }
    Some(body.into())
}

/// Appends `text` as `application/x-www-form-urlencoded`.
fn form_encode(text: &[u8], out: &mut Vec<u8>) {
    for &b in text {
        match b {
            b' ' => out.push(b'+'),
            b if b.is_ascii_alphanumeric() || b"*-._".contains(&b) => out.push(b),
            b => out.extend_from_slice(format!("%{b:02X}").as_bytes()),
        }
    }
}

/// Parses `application/x-www-form-urlencoded` text into name and value items.
#[must_use]
pub fn parse_form(text: &[u8]) -> Vec<Json> {
    let decode = |part: &[u8]| {
        let spaced: Vec<u8> = part
            .iter()
            .map(|&b| if b == b'+' { b' ' } else { b })
            .collect();
        Json::Str(percent_decode(&spaced).into())
    };
    text.split(|&b| b == b'&')
        .filter(|item| !item.is_empty())
        .map(|item| {
            let equals = item.iter().position(|&b| b == b'=');
            let (name, value) = equals.map_or((item, &[][..]), |at| (&item[..at], &item[at + 1..]));
            let mut map = JsonMap::with_capacity(2);
            map.insert("name".into(), decode(name));
            map.insert("value".into(), decode(value));
            Json::Object(Arc::new(map))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn object(text: &str) -> Arc<JsonMap> {
        Arc::clone(parse(text.as_bytes(), 8).unwrap().as_object().unwrap())
    }

    fn body(text: &str) -> Result<Option<Text>, &'static str> {
        response_body(&object(text))
    }

    #[test]
    fn base64_is_lenient() {
        for text in ["_-8=", "/+8", "/ +\n8="] {
            assert_eq!(
                base64_decode(text.as_bytes()).unwrap(),
                [0xff, 0xef],
                "{text}"
            );
        }
        assert!(base64_decode(b"a").is_none());
        assert!(base64_decode(b"@@@@").is_none());
    }

    #[test]
    fn response_bodies_are_decoded_once() {
        assert_eq!(body("{}"), Ok(None));
        assert_eq!(body(r#"{"text": "aGk="}"#), Ok(Some(b"aGk="[..].into())));
        assert_eq!(
            body(r#"{"text": "aGk=", "encoding": "base64"}"#),
            Ok(Some(b"hi"[..].into()))
        );
        assert!(body(r#"{"text": "%", "encoding": "base64"}"#).is_err());
    }

    #[test]
    fn declared_charsets_apply_to_bytes_only() {
        let latin = r#"{"text": "6Q==", "encoding": "base64", "mimeType": "text/html; Charset=\"ISO-8859-1\""}"#;
        assert_eq!(body(latin), Ok(Some("é".as_bytes().into())));
        let unknown = latin.replace("ISO-8859-1", "nonsense");
        assert_eq!(body(&unknown), Ok(Some(b"\xe9"[..].into())));
        let plain = r#"{"text": "é", "mimeType": "text/html; charset=iso-8859-1"}"#;
        assert_eq!(body(plain), Ok(Some("é".as_bytes().into())));
    }

    #[test]
    fn request_bodies_fall_back_to_params() {
        let params = r#"{"params": [{"name": "a b", "value": "é&"}, {"name": "c"}]}"#;
        let body = request_body(&object(params)).unwrap();
        assert_eq!(&*body, b"a+b=%C3%A9%26&c=");
        let form = parse_form(&body);
        assert_eq!(form[0].as_object().unwrap()["value"], Json::from("é&"));
        assert_eq!(request_body(&object("{}")), None);
    }
}
