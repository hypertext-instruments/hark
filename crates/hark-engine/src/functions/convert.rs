//! Functions that turn one kind of value into another.

use std::sync::Arc;

use hark_har::body::base64_decode;
use hark_har::json::{self, Json, JsonError, JsonMap};
use hark_har::schema::ObjectKind;

use crate::value::{Object, Value};

/// The first JSON Web Token in the text: three parts joined by dots, of which the first
/// two are Base64 forms of JSON objects.
pub(crate) fn jwt(text: &[u8], max_nesting: usize) -> Result<Value, JsonError> {
    let is_token = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
    let decode = |part: &[u8]| -> Result<Option<Json>, JsonError> {
        // Every JSON object starts with `{`, which always gives this letter.
        if part.first() != Some(&b'e') {
            return Ok(None);
        }
        let Some(bytes) = base64_decode(part) else {
            return Ok(None);
        };
        match json::parse(&bytes, max_nesting) {
            Ok(json @ Json::Object(_)) => Ok(Some(json)),
            Err(error @ JsonError::TooDeep(_)) => Err(error),
            Ok(_) | Err(JsonError::Invalid(_)) => Ok(None),
        }
    };
    for run in text.split(|b| !is_token(b)) {
        let parts: Vec<&[u8]> = run.split(|&b| b == b'.').collect();
        for window in parts.windows(3) {
            let [header, payload, signature] = window else {
                continue;
            };
            let Some(header) = decode(header)? else {
                continue;
            };
            let Some(payload) = decode(payload)? else {
                continue;
            };
            let mut map = JsonMap::with_capacity(3);
            map.insert("header".into(), header);
            map.insert("payload".into(), payload);
            map.insert("signature".into(), Json::Str((*signature).into()));
            return Ok(Value::Object(Object {
                kind: ObjectKind::Jwt,
                owner: 0,
                map: Arc::new(map),
            }));
        }
    }
    Ok(Value::Undefined)
}

#[cfg(test)]
mod tests {
    use crate::functions::{assert_holds, assert_undefined};

    #[test]
    fn strings_convert() {
        assert_holds(&[
            r#"url("https://Shop.Example/a?b#c").host == "shop.example""#,
            r#"json("{\"a\": [1, {\"b\": null}]}").a[0] == 1"#,
            r#"datetime("2026-03-01T01:00:00+01:00") == datetime("2026-03-01T00:00:00Z")"#,
            r#"datetime("2026-03-01").epoch == 1772323200000"#,
            r#"datetime("2026-03-01T23:15:00-05:00").hour == 23"#,
            r#"datetime("2026-03-01").weekday == 7"#,
            r#"datetime("2026-03-01").date == "2026-03-01""#,
            r#"urldecode("a%20b%2") == "a b%2""#,
            r#"base64decode("_-8") == base64decode("/+8=")"#,
            r#"lower("ÀB") == "Àb""#,
        ]);
        assert_undefined(&[
            r#"json("{")"#,
            r#"json("null")"#,
            r#"json("{\"a\": 1}").b"#,
            r#"base64decode("a")"#,
            r#"url("null").host"#,
            r#"urldecode(comment)"#,
        ]);
    }

    #[test]
    fn tokens_are_found_in_text() {
        // {"alg":"none"} and {"sub":"1"}
        let token = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIxIn0.";
        assert_holds(&[
            &format!(r#"jwt("Bearer {token}").header.alg == "none""#),
            &format!(r#"jwt("a.b.{token}sig; x").payload.sub == "1""#),
            &format!(r#"jwt("a.b.{token}sig; x").signature == "sig""#),
            &format!(r#"jwt("{token}").signature == """#),
        ]);
        assert_undefined(&[
            r#"jwt("a.b.c")"#,
            r#"jwt("eyJhbGciOiJub25lIn0")"#,
            r#"jwt("")"#,
        ]);
    }
}
