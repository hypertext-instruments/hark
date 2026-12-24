//! Every field a rule can name, and its type.
//!
//! Names and types follow the [HAR format draft](https://webperfwg.org/specs/HAR/Overview.html).
//! Fields whose names start with an underscore are not listed: they exist on every object
//! and are always dynamic.

/// The type of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldType {
    /// True or false.
    Bool,

    /// An integer or a double.
    Number,

    /// A sequence of bytes.
    String,

    /// A list of strings.
    Strings,

    /// A string with URL parts.
    Url,

    /// A point in time.
    Time,

    /// A string with `.json` and `.form`.
    Body,

    /// A list of name and value items.
    Named(NamedKind),

    /// A list of entries.
    Entries,

    /// A list of pages.
    Pages,

    /// An object with fields of its own.
    Object(ObjectKind),

    /// Known only at run time.
    Dynamic,
}

/// The kinds of named list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedKind {
    /// Headers, whose names ignore case.
    Headers,

    /// Cookies.
    Cookies,

    /// Query string items.
    Query,

    /// Form parameters.
    Params,
}

impl NamedKind {
    /// The kind of object the list holds.
    #[must_use]
    pub const fn item(self) -> ObjectKind {
        match self {
            Self::Headers => ObjectKind::Header,
            Self::Cookies => ObjectKind::Cookie,
            Self::Query => ObjectKind::QueryItem,
            Self::Params => ObjectKind::Param,
        }
    }

    /// Whether two names are the same name in this kind of list.
    #[must_use]
    pub fn same_name(self, a: &[u8], b: &[u8]) -> bool {
        match self {
            Self::Headers => a.eq_ignore_ascii_case(b),
            _ => a == b,
        }
    }
}

/// The kinds of object that have a fixed set of fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    /// `log`
    Log,

    /// `log.creator` and `log.browser`
    Tool,

    /// An item of `log.pages`.
    Page,

    /// `page.pageTimings`
    PageTimings,

    /// An item of `log.entries`.
    Entry,

    /// `request`
    Request,

    /// `request.postData`
    PostData,

    /// `response`
    Response,

    /// `response.content`
    Content,

    /// `cache`
    Cache,

    /// `cache.beforeRequest` and `cache.afterRequest`
    CacheState,

    /// `timings`
    Timings,

    /// A header.
    Header,

    /// A cookie.
    Cookie,

    /// A query string item.
    QueryItem,

    /// A form parameter.
    Param,

    /// A decoded JSON Web Token.
    Jwt,
}

impl ObjectKind {
    /// What to call one of these in a message.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Log => "log",
            Self::Tool => "creator or browser",
            Self::Page => "page",
            Self::PageTimings => "pageTimings",
            Self::Entry => "entry",
            Self::Request => "request",
            Self::PostData => "postData",
            Self::Response => "response",
            Self::Content => "content",
            Self::Cache => "cache",
            Self::CacheState => "cache state",
            Self::Timings => "timings",
            Self::Header => "header",
            Self::Cookie => "cookie",
            Self::QueryItem => "query string item",
            Self::Param => "form parameter",
            Self::Jwt => "JSON Web Token",
        }
    }
}

/// Where a field's value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// Stored in the file under the field's name.
    Stored,

    /// Stored, with `-1` standing for "not available".
    Size,

    /// Stored, with an empty string standing for "not available".
    NonEmpty,

    /// Computed by HARK.
    Derived(Derived),
}

/// The fields that HARK computes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Derived {
    /// An entry's position in the file.
    Index,

    /// The page an entry belongs to.
    Page,

    /// An entry's start plus its `time`.
    EndedDateTime,

    /// Whether an entry went to another site than its page's document.
    IsThirdParty,

    /// The request body's MIME type, without parameters.
    RequestMime,

    /// The request body.
    RequestBody,

    /// The response body's MIME type, without parameters.
    ResponseMime,

    /// The decoded response body.
    ResponseBody,

    /// The entries of a page.
    PageEntries,

    /// The entry that loaded a page's HTML.
    PageDocument,

    /// Every entry of the file.
    LogEntries,

    /// Every page of the file.
    LogPages,
}

/// One field of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Field {
    /// The field's name.
    pub name: &'static str,

    /// The field's type.
    pub ty: FieldType,

    /// Where its value comes from.
    pub source: Source,

    /// What it is, in Markdown, for editors.
    pub doc: &'static str,
}

const fn stored(name: &'static str, ty: FieldType, doc: &'static str) -> Field {
    Field {
        name,
        ty,
        source: Source::Stored,
        doc,
    }
}

const fn size(name: &'static str, doc: &'static str) -> Field {
    Field {
        name,
        ty: FieldType::Number,
        source: Source::Size,
        doc,
    }
}

const fn derived(name: &'static str, ty: FieldType, derived: Derived, doc: &'static str) -> Field {
    Field {
        name,
        ty,
        source: Source::Derived(derived),
        doc,
    }
}

const COMMENT: Field = stored(
    "comment",
    FieldType::String,
    "A note by the tool or a person.",
);
const NAME: Field = stored("name", FieldType::String, "The name.");
const VALUE: Field = stored("value", FieldType::String, "The value.");

const LOG: &[Field] = &[
    stored(
        "version",
        FieldType::String,
        "The version of the HAR format.",
    ),
    stored(
        "creator",
        FieldType::Object(ObjectKind::Tool),
        "The tool that wrote the file.",
    ),
    stored(
        "browser",
        FieldType::Object(ObjectKind::Tool),
        "The browser that was recorded.",
    ),
    derived(
        "pages",
        FieldType::Pages,
        Derived::LogPages,
        "Every page of the file.",
    ),
    derived(
        "entries",
        FieldType::Entries,
        Derived::LogEntries,
        "Every entry of the file.",
    ),
    COMMENT,
];

const TOOL: &[Field] = &[
    NAME,
    stored("version", FieldType::String, "The version."),
    COMMENT,
];

const PAGE: &[Field] = &[
    stored(
        "id",
        FieldType::String,
        "What `pageref` of its entries says.",
    ),
    stored("title", FieldType::String, "The title of the page."),
    stored(
        "startedDateTime",
        FieldType::Time,
        "When the page began to load.",
    ),
    stored(
        "pageTimings",
        FieldType::Object(ObjectKind::PageTimings),
        "How long the page took to load.",
    ),
    derived(
        "entries",
        FieldType::Entries,
        Derived::PageEntries,
        "The entries of the page.",
    ),
    derived(
        "document",
        FieldType::Object(ObjectKind::Entry),
        Derived::PageDocument,
        "The entry that loaded the page's HTML.",
    ),
    COMMENT,
];

const PAGE_TIMINGS: &[Field] = &[
    size(
        "onContentLoad",
        "Milliseconds from the page's start until its content was loaded.",
    ),
    size(
        "onLoad",
        "Milliseconds from the page's start until the page was loaded.",
    ),
    COMMENT,
];

const ENTRY: &[Field] = &[
    derived(
        "index",
        FieldType::Number,
        Derived::Index,
        "The entry's position in the file, from 0.",
    ),
    stored(
        "pageref",
        FieldType::String,
        "The `id` of the page that the entry belongs to.",
    ),
    derived(
        "page",
        FieldType::Object(ObjectKind::Page),
        Derived::Page,
        "The page that the entry belongs to.",
    ),
    stored(
        "startedDateTime",
        FieldType::Time,
        "When the request started.",
    ),
    derived(
        "endedDateTime",
        FieldType::Time,
        Derived::EndedDateTime,
        "When the response ended: `startedDateTime` plus `time`.",
    ),
    size("time", "Total elapsed time in milliseconds."),
    stored(
        "request",
        FieldType::Object(ObjectKind::Request),
        "What was sent.",
    ),
    stored(
        "response",
        FieldType::Object(ObjectKind::Response),
        "What came back.",
    ),
    stored(
        "cache",
        FieldType::Object(ObjectKind::Cache),
        "The cached copy, before and after the request.",
    ),
    stored(
        "timings",
        FieldType::Object(ObjectKind::Timings),
        "How long each phase took.",
    ),
    Field {
        name: "serverIPAddress",
        ty: FieldType::String,
        source: Source::NonEmpty,
        doc: "The IP address of the server.",
    },
    stored(
        "connection",
        FieldType::String,
        "The ID of the connection, such as its port.",
    ),
    derived(
        "isThirdParty",
        FieldType::Bool,
        Derived::IsThirdParty,
        "Whether it went to another site than its page. `undefined` without a page.",
    ),
    COMMENT,
];

const REQUEST: &[Field] = &[
    stored("method", FieldType::String, "The method, such as `GET`."),
    stored(
        "url",
        FieldType::Url,
        "The URL. Works as a string, and has parts such as `.host`.",
    ),
    stored("httpVersion", FieldType::String, "The version of HTTP."),
    stored(
        "headers",
        FieldType::Named(NamedKind::Headers),
        "The headers. Names ignore case.",
    ),
    stored(
        "cookies",
        FieldType::Named(NamedKind::Cookies),
        "The cookies sent.",
    ),
    stored(
        "queryString",
        FieldType::Named(NamedKind::Query),
        "The parameters in the URL.",
    ),
    stored(
        "postData",
        FieldType::Object(ObjectKind::PostData),
        "The body, as it is stored.",
    ),
    size("headersSize", "Bytes in the headers."),
    size("bodySize", "Bytes in the body."),
    derived(
        "mime",
        FieldType::String,
        Derived::RequestMime,
        "The body's MIME type, in lower case and without parameters.",
    ),
    derived(
        "body",
        FieldType::Body,
        Derived::RequestBody,
        "The body. Works as a string, and has `.json` and `.form`.",
    ),
    COMMENT,
];

const POST_DATA: &[Field] = &[
    stored(
        "mimeType",
        FieldType::String,
        "The MIME type, as it is stored.",
    ),
    stored("text", FieldType::String, "The body, as it is stored."),
    stored(
        "params",
        FieldType::Named(NamedKind::Params),
        "The parameters of a form.",
    ),
    COMMENT,
];

const RESPONSE: &[Field] = &[
    stored(
        "status",
        FieldType::Number,
        "The status code, such as `404`.",
    ),
    stored(
        "statusText",
        FieldType::String,
        "The text after the status code.",
    ),
    stored("httpVersion", FieldType::String, "The version of HTTP."),
    stored(
        "headers",
        FieldType::Named(NamedKind::Headers),
        "The headers. Names ignore case.",
    ),
    stored(
        "cookies",
        FieldType::Named(NamedKind::Cookies),
        "The cookies set.",
    ),
    stored(
        "redirectURL",
        FieldType::Url,
        "Where a redirect leads. Works as a string, and has parts such as `.host`.",
    ),
    size("headersSize", "Bytes in the headers."),
    size("bodySize", "Bytes in the body on the wire."),
    stored(
        "content",
        FieldType::Object(ObjectKind::Content),
        "The body, as it is stored.",
    ),
    derived(
        "mime",
        FieldType::String,
        Derived::ResponseMime,
        "The body's MIME type, in lower case and without parameters.",
    ),
    derived(
        "body",
        FieldType::Body,
        Derived::ResponseBody,
        "The decoded body. Works as a string, and has `.json` and `.form`.",
    ),
    COMMENT,
];

const CONTENT: &[Field] = &[
    size("size", "Bytes in the body after decompression."),
    // Not a `size`: a body that grew under compression saved a negative number of bytes.
    stored(
        "compression",
        FieldType::Number,
        "Bytes that compression saved.",
    ),
    stored(
        "mimeType",
        FieldType::String,
        "The MIME type, as it is stored.",
    ),
    stored(
        "encoding",
        FieldType::String,
        "How `text` is encoded, such as `base64`.",
    ),
    stored(
        "text",
        FieldType::String,
        "The body, as it is stored. `response.body` is decoded.",
    ),
    COMMENT,
];

const CACHE: &[Field] = &[
    stored(
        "beforeRequest",
        FieldType::Object(ObjectKind::CacheState),
        "The cached copy before the request.",
    ),
    stored(
        "afterRequest",
        FieldType::Object(ObjectKind::CacheState),
        "The cached copy after the request.",
    ),
    COMMENT,
];

const CACHE_STATE: &[Field] = &[
    stored("expires", FieldType::Time, "When the copy expires."),
    stored(
        "lastAccess",
        FieldType::Time,
        "When the copy was last used.",
    ),
    stored("eTag", FieldType::String, "The copy's `ETag`."),
    stored(
        "hitCount",
        FieldType::Number,
        "How often the copy was used.",
    ),
    COMMENT,
];

const TIMINGS: &[Field] = &[
    size("blocked", "Milliseconds waiting for a connection."),
    size("dns", "Milliseconds looking up the host name."),
    size(
        "connect",
        "Milliseconds opening the connection, with `ssl`.",
    ),
    size(
        "ssl",
        "Milliseconds in the TLS handshake. `connect` includes them.",
    ),
    size("send", "Milliseconds sending the request."),
    size("wait", "Milliseconds waiting for the first byte."),
    size("receive", "Milliseconds reading the response."),
    COMMENT,
];

const NAME_VALUE: &[Field] = &[NAME, VALUE, COMMENT];

const COOKIE: &[Field] = &[
    NAME,
    VALUE,
    stored(
        "path",
        FieldType::String,
        "The path that the cookie is for.",
    ),
    stored(
        "domain",
        FieldType::String,
        "The domain that the cookie is for.",
    ),
    stored("expires", FieldType::Time, "When the cookie expires."),
    stored(
        "httpOnly",
        FieldType::Bool,
        "Whether scripts cannot read the cookie. Often missing, so test `c.httpOnly ?? false`.",
    ),
    stored(
        "secure",
        FieldType::Bool,
        "Whether the cookie is only sent over HTTPS. Often missing, so test `c.secure ?? false`.",
    ),
    COMMENT,
];

const PARAM: &[Field] = &[
    NAME,
    VALUE,
    stored(
        "fileName",
        FieldType::String,
        "The name of an uploaded file.",
    ),
    stored(
        "contentType",
        FieldType::String,
        "The MIME type of an uploaded file.",
    ),
    COMMENT,
];

const JWT: &[Field] = &[
    stored("header", FieldType::Dynamic, "The header, as JSON."),
    stored("payload", FieldType::Dynamic, "The claims, as JSON."),
    stored(
        "signature",
        FieldType::String,
        "The signature, still encoded. It is **not** verified.",
    ),
];

/// The fields of a kind of object.
#[must_use]
pub const fn fields(kind: ObjectKind) -> &'static [Field] {
    match kind {
        ObjectKind::Log => LOG,
        ObjectKind::Tool => TOOL,
        ObjectKind::Page => PAGE,
        ObjectKind::PageTimings => PAGE_TIMINGS,
        ObjectKind::Entry => ENTRY,
        ObjectKind::Request => REQUEST,
        ObjectKind::PostData => POST_DATA,
        ObjectKind::Response => RESPONSE,
        ObjectKind::Content => CONTENT,
        ObjectKind::Cache => CACHE,
        ObjectKind::CacheState => CACHE_STATE,
        ObjectKind::Timings => TIMINGS,
        ObjectKind::Header | ObjectKind::QueryItem => NAME_VALUE,
        ObjectKind::Cookie => COOKIE,
        ObjectKind::Param => PARAM,
        ObjectKind::Jwt => JWT,
    }
}

/// Finds a field by name.
#[must_use]
pub fn field(kind: ObjectKind, name: &str) -> Option<&'static Field> {
    fields(kind).iter().find(|field| field.name == name)
}

/// Whether `-1` in a vendor field of this object means "not available".
#[must_use]
pub fn vendor_is_size(kind: ObjectKind, name: &str) -> bool {
    matches!(kind, ObjectKind::Timings | ObjectKind::PageTimings) || name == "_transferSize"
}

/// A part of a URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(
    missing_docs,
    reason = "each is described on the method of the same name of `Url`"
)]
pub enum UrlPart {
    Scheme,
    Userinfo,
    Host,
    Site,
    Port,
    Origin,
    Path,
    Segments,
    Filename,
    Ext,
    Query,
    Fragment,
    Decoded,
}

/// A part of a value: its name, what it is, its type, and a description like
/// [`Field::doc`].
pub type Part<P> = (&'static str, P, FieldType, &'static str);

/// The parts of a URL, by name.
pub const URL_PARTS: &[Part<UrlPart>] = &[
    (
        "scheme",
        UrlPart::Scheme,
        FieldType::String,
        "The scheme, such as `https`.",
    ),
    (
        "userinfo",
        UrlPart::Userinfo,
        FieldType::String,
        "The user name and password, or empty.",
    ),
    (
        "host",
        UrlPart::Host,
        FieldType::String,
        "The host, in lower case and without a trailing dot.",
    ),
    (
        "site",
        UrlPart::Site,
        FieldType::String,
        "The registrable domain: `shop.example` for `api.shop.example`.",
    ),
    (
        "port",
        UrlPart::Port,
        FieldType::Number,
        "The port, or the scheme's default.",
    ),
    (
        "origin",
        UrlPart::Origin,
        FieldType::String,
        "The scheme, host and port.",
    ),
    (
        "path",
        UrlPart::Path,
        FieldType::String,
        "The path, such as `/v1/app.js`.",
    ),
    (
        "segments",
        UrlPart::Segments,
        FieldType::Strings,
        "The parts of the path between slashes.",
    ),
    (
        "filename",
        UrlPart::Filename,
        FieldType::String,
        "The last part of the path.",
    ),
    (
        "ext",
        UrlPart::Ext,
        FieldType::String,
        "The extension of the file name, in lower case and without a dot.",
    ),
    (
        "query",
        UrlPart::Query,
        FieldType::String,
        "The query string, without `?`.",
    ),
    (
        "fragment",
        UrlPart::Fragment,
        FieldType::String,
        "What follows `#`.",
    ),
    (
        "decoded",
        UrlPart::Decoded,
        FieldType::String,
        "The whole URL, percent-decoded once.",
    ),
];

/// A part of a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimePart {
    /// Milliseconds since 1970.
    Epoch,

    /// 0 to 23.
    Hour,

    /// 1 for Monday to 7 for Sunday.
    Weekday,

    /// `YYYY-MM-DD`
    Date,
}

/// The parts of a time, by name.
pub const TIME_PARTS: &[Part<TimePart>] = &[
    (
        "epoch",
        TimePart::Epoch,
        FieldType::Number,
        "Milliseconds since 1970.",
    ),
    (
        "hour",
        TimePart::Hour,
        FieldType::Number,
        "The hour, 0 to 23, in the timestamp's own offset.",
    ),
    (
        "weekday",
        TimePart::Weekday,
        FieldType::Number,
        "1 for Monday to 7 for Sunday.",
    ),
    (
        "date",
        TimePart::Date,
        FieldType::String,
        "The date, such as `2026-03-01`.",
    ),
];

/// A structured view of a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyPart {
    /// The body as JSON.
    Json,

    /// The body as a form.
    Form,
}

/// The structured views of a body, by name.
pub const BODY_PARTS: &[Part<BodyPart>] = &[
    (
        "json",
        BodyPart::Json,
        FieldType::Dynamic,
        "The body as JSON, or `undefined` if it is not.",
    ),
    (
        "form",
        BodyPart::Form,
        FieldType::Named(NamedKind::Params),
        "The body as a form, looked up like `queryString`.",
    ),
];

/// Some fields that Chrome adds, for editors to suggest: the object, the name, and a
/// description like [`Field::doc`].
pub const VENDOR_FIELDS: &[(ObjectKind, &str, &str)] = &[
    (
        ObjectKind::Entry,
        "_resourceType",
        "Chrome: the type of the resource, such as `script`.",
    ),
    (
        ObjectKind::Entry,
        "_initiator",
        "Chrome: what made the request, with `type`, `url`, `lineNumber` and `stack`.",
    ),
    (
        ObjectKind::Entry,
        "_priority",
        "Chrome: the priority, such as `High`.",
    ),
    (
        ObjectKind::Entry,
        "_fromCache",
        "Chrome: `memory` or `disk`, if it came from a cache.",
    ),
    (
        ObjectKind::Entry,
        "_connectionId",
        "Chrome: the ID of the connection.",
    ),
    (
        ObjectKind::Entry,
        "_webSocketMessages",
        "The WebSocket messages, each with `type`, `time`, `opcode` and `data`.",
    ),
    (
        ObjectKind::Response,
        "_transferSize",
        "Chrome: bytes transferred.",
    ),
    (
        ObjectKind::Response,
        "_error",
        "Chrome: why the request failed.",
    ),
    (
        ObjectKind::Response,
        "_fetchedViaServiceWorker",
        "Chrome: whether a service worker answered.",
    ),
    (
        ObjectKind::Timings,
        "_blocked_queueing",
        "Chrome: milliseconds spent in a queue.",
    ),
];
