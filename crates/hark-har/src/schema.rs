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
}

const fn stored(name: &'static str, ty: FieldType) -> Field {
    Field {
        name,
        ty,
        source: Source::Stored,
    }
}

const fn size(name: &'static str) -> Field {
    Field {
        name,
        ty: FieldType::Number,
        source: Source::Size,
    }
}

const fn derived(name: &'static str, ty: FieldType, derived: Derived) -> Field {
    Field {
        name,
        ty,
        source: Source::Derived(derived),
    }
}

const COMMENT: Field = stored("comment", FieldType::String);
const NAME: Field = stored("name", FieldType::String);
const VALUE: Field = stored("value", FieldType::String);

const LOG: &[Field] = &[
    stored("version", FieldType::String),
    stored("creator", FieldType::Object(ObjectKind::Tool)),
    stored("browser", FieldType::Object(ObjectKind::Tool)),
    derived("pages", FieldType::Pages, Derived::LogPages),
    derived("entries", FieldType::Entries, Derived::LogEntries),
    COMMENT,
];

const TOOL: &[Field] = &[NAME, stored("version", FieldType::String), COMMENT];

const PAGE: &[Field] = &[
    stored("id", FieldType::String),
    stored("title", FieldType::String),
    stored("startedDateTime", FieldType::Time),
    stored("pageTimings", FieldType::Object(ObjectKind::PageTimings)),
    derived("entries", FieldType::Entries, Derived::PageEntries),
    derived(
        "document",
        FieldType::Object(ObjectKind::Entry),
        Derived::PageDocument,
    ),
    COMMENT,
];

const PAGE_TIMINGS: &[Field] = &[size("onContentLoad"), size("onLoad"), COMMENT];

const ENTRY: &[Field] = &[
    derived("index", FieldType::Number, Derived::Index),
    stored("pageref", FieldType::String),
    derived("page", FieldType::Object(ObjectKind::Page), Derived::Page),
    stored("startedDateTime", FieldType::Time),
    derived("endedDateTime", FieldType::Time, Derived::EndedDateTime),
    size("time"),
    stored("request", FieldType::Object(ObjectKind::Request)),
    stored("response", FieldType::Object(ObjectKind::Response)),
    stored("cache", FieldType::Object(ObjectKind::Cache)),
    stored("timings", FieldType::Object(ObjectKind::Timings)),
    Field {
        name: "serverIPAddress",
        ty: FieldType::String,
        source: Source::NonEmpty,
    },
    stored("connection", FieldType::String),
    derived("isThirdParty", FieldType::Bool, Derived::IsThirdParty),
    COMMENT,
];

const REQUEST: &[Field] = &[
    stored("method", FieldType::String),
    stored("url", FieldType::Url),
    stored("httpVersion", FieldType::String),
    stored("headers", FieldType::Named(NamedKind::Headers)),
    stored("cookies", FieldType::Named(NamedKind::Cookies)),
    stored("queryString", FieldType::Named(NamedKind::Query)),
    stored("postData", FieldType::Object(ObjectKind::PostData)),
    size("headersSize"),
    size("bodySize"),
    derived("mime", FieldType::String, Derived::RequestMime),
    derived("body", FieldType::Body, Derived::RequestBody),
    COMMENT,
];

const POST_DATA: &[Field] = &[
    stored("mimeType", FieldType::String),
    stored("text", FieldType::String),
    stored("params", FieldType::Named(NamedKind::Params)),
    COMMENT,
];

const RESPONSE: &[Field] = &[
    stored("status", FieldType::Number),
    stored("statusText", FieldType::String),
    stored("httpVersion", FieldType::String),
    stored("headers", FieldType::Named(NamedKind::Headers)),
    stored("cookies", FieldType::Named(NamedKind::Cookies)),
    stored("redirectURL", FieldType::Url),
    size("headersSize"),
    size("bodySize"),
    stored("content", FieldType::Object(ObjectKind::Content)),
    derived("mime", FieldType::String, Derived::ResponseMime),
    derived("body", FieldType::Body, Derived::ResponseBody),
    COMMENT,
];

const CONTENT: &[Field] = &[
    size("size"),
    // Not a `size`: a body that grew under compression saved a negative number of bytes.
    stored("compression", FieldType::Number),
    stored("mimeType", FieldType::String),
    stored("encoding", FieldType::String),
    stored("text", FieldType::String),
    COMMENT,
];

const CACHE: &[Field] = &[
    stored("beforeRequest", FieldType::Object(ObjectKind::CacheState)),
    stored("afterRequest", FieldType::Object(ObjectKind::CacheState)),
    COMMENT,
];

const CACHE_STATE: &[Field] = &[
    stored("expires", FieldType::Time),
    stored("lastAccess", FieldType::Time),
    stored("eTag", FieldType::String),
    stored("hitCount", FieldType::Number),
    COMMENT,
];

const TIMINGS: &[Field] = &[
    size("blocked"),
    size("dns"),
    size("connect"),
    size("ssl"),
    size("send"),
    size("wait"),
    size("receive"),
    COMMENT,
];

const NAME_VALUE: &[Field] = &[NAME, VALUE, COMMENT];

const COOKIE: &[Field] = &[
    NAME,
    VALUE,
    stored("path", FieldType::String),
    stored("domain", FieldType::String),
    stored("expires", FieldType::Time),
    stored("httpOnly", FieldType::Bool),
    stored("secure", FieldType::Bool),
    COMMENT,
];

const PARAM: &[Field] = &[
    NAME,
    VALUE,
    stored("fileName", FieldType::String),
    stored("contentType", FieldType::String),
    COMMENT,
];

const JWT: &[Field] = &[
    stored("header", FieldType::Dynamic),
    stored("payload", FieldType::Dynamic),
    stored("signature", FieldType::String),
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

/// The parts of a URL, by name.
pub const URL_PARTS: &[(&str, UrlPart, FieldType)] = &[
    ("scheme", UrlPart::Scheme, FieldType::String),
    ("userinfo", UrlPart::Userinfo, FieldType::String),
    ("host", UrlPart::Host, FieldType::String),
    ("site", UrlPart::Site, FieldType::String),
    ("port", UrlPart::Port, FieldType::Number),
    ("origin", UrlPart::Origin, FieldType::String),
    ("path", UrlPart::Path, FieldType::String),
    ("segments", UrlPart::Segments, FieldType::Strings),
    ("filename", UrlPart::Filename, FieldType::String),
    ("ext", UrlPart::Ext, FieldType::String),
    ("query", UrlPart::Query, FieldType::String),
    ("fragment", UrlPart::Fragment, FieldType::String),
    ("decoded", UrlPart::Decoded, FieldType::String),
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
pub const TIME_PARTS: &[(&str, TimePart, FieldType)] = &[
    ("epoch", TimePart::Epoch, FieldType::Number),
    ("hour", TimePart::Hour, FieldType::Number),
    ("weekday", TimePart::Weekday, FieldType::Number),
    ("date", TimePart::Date, FieldType::String),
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
pub const BODY_PARTS: &[(&str, BodyPart, FieldType)] = &[
    ("json", BodyPart::Json, FieldType::Dynamic),
    ("form", BodyPart::Form, FieldType::Named(NamedKind::Params)),
];
