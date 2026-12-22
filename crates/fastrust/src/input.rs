//! Request models. The plain extractors deserialize; their `Validated*` counterparts
//! also run [`validator::Validate`] before the handler is called.

use axum::{
    extract::{
        FromRequest, FromRequestParts, RawPathParams, Request, path::ErrorKind,
        rejection::PathRejection,
    },
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use schemars::JsonSchema;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{collections::BTreeMap, error::Error, fmt, ops::Deref};
use validator::{Validate, ValidationErrors, ValidationErrorsKind};

use crate::{ApiInput, ApiOutput, OperationDoc, Schemas};
#[cfg(feature = "coerce")]
pub mod coerce;
mod json_objects;
#[cfg(feature = "multipart")]
mod uploads;
#[cfg(feature = "multipart")]
pub use uploads::{FileField, MultipartForm, MultipartModel, UploadFile};

/// A wire name or array index in an invalid input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Location {
    Name(String),
    Index(usize),
}

impl From<&str> for Location {
    fn from(s: &str) -> Self {
        Self::Name(s.to_owned())
    }
}

/// One error at a location such as `["body", "items", 0, "price"]`.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Issue {
    pub loc: Vec<Location>,
    pub msg: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Public constraint bounds, never the rejected input.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "BTreeMap<String, Value>")]
    pub ctx: Option<BTreeMap<String, Value>>,
}

/// Structured request rejection. Use [`Self::status`] to distinguish a validation
/// failure (422) from a body size or media type rejection (413 or 415).
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RequestError {
    #[serde(skip)]
    status: StatusCode,
    pub detail: Vec<Issue>,
}

impl RequestError {
    pub(crate) fn issues(detail: Vec<Issue>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            detail,
        }
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }

    fn one(status: StatusCode, loc: Vec<Location>, kind: &str, msg: impl Into<String>) -> Self {
        Self {
            status,
            detail: vec![Issue {
                loc,
                msg: msg.into(),
                kind: kind.to_owned(),
                ctx: None,
            }],
        }
    }

    fn invalid(source: &str, kind: &str, msg: impl Into<String>) -> Self {
        Self::one(
            StatusCode::UNPROCESSABLE_ENTITY,
            vec![source.into()],
            kind,
            msg,
        )
    }

    fn transport(status: StatusCode) -> Self {
        let (kind, msg) = match status {
            StatusCode::PAYLOAD_TOO_LARGE => {
                ("body_too_large", "Request body exceeds its size limit")
            }
            StatusCode::UNSUPPORTED_MEDIA_TYPE => {
                ("media_type", "Unsupported request content type")
            }
            _ => ("request_body", "Could not read the request body"),
        };
        Self::one(status, vec!["body".into()], kind, msg)
    }
}

impl IntoResponse for RequestError {
    fn into_response(self) -> Response {
        let mut response = (self.status, axum::Json(&self)).into_response();
        response.extensions_mut().insert(self);
        response
    }
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "request failed ({}): {} issue(s)",
            self.status,
            self.detail.len()
        )
    }
}
impl Error for RequestError {}

impl ApiOutput for RequestError {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.validation_error();
    }
}

fn serde_loc<E>(source: &str, err: &serde_path_to_error::Error<E>) -> Vec<Location> {
    use serde_path_to_error::Segment;
    let mut loc = vec![source.into()];
    loc.extend(err.path().iter().filter_map(|segment| match segment {
        Segment::Seq { index } => Some(Location::Index(*index)),
        Segment::Map { key } => Some(key.as_str().into()),
        Segment::Enum { variant } => Some(variant.as_str().into()),
        Segment::Unknown => None,
    }));
    loc
}

fn serde_issue<E: fmt::Display>(source: &str, err: &serde_path_to_error::Error<E>) -> RequestError {
    let mut loc = serde_loc(source, err);
    let message = err.inner().to_string();
    // A missing field has no value for serde_path_to_error to visit.
    let (kind, msg) = if let Some(name) = quoted_field(&message, "missing field `") {
        loc.push(name.into());
        ("missing", "Field required")
    } else if let Some(name) = quoted_field(&message, "unknown field `") {
        if loc.last() != Some(&Location::from(name)) {
            loc.push(name.into());
        }
        ("extra_forbidden", "Extra inputs are not permitted")
    } else if let Some(name) = quoted_field(&message, "duplicate field `") {
        if loc.last() != Some(&Location::from(name)) {
            loc.push(name.into());
        }
        ("duplicate", "Field was supplied more than once")
    } else {
        // A Serde error may quote passwords, tokens, or entire input values.
        let expected = message
            .rsplit_once(", expected ")
            .map(|(_, tail)| tail.split(" at line ").next().unwrap_or(tail));
        match expected {
            Some(s) if s.starts_with("struct ") => (
                "model_attributes_type",
                "Input should be a valid dictionary or object to extract fields from",
            ),
            Some("a string" | "string") => ("string_type", "Input should be a valid string"),
            Some(
                "u8" | "u16" | "u32" | "u64" | "u128" | "i8" | "i16" | "i32" | "i64" | "i128"
                | "usize" | "isize",
            ) => ("int_type", "Input should be a valid integer"),
            Some("a boolean") => ("bool_type", "Input should be a valid boolean"),
            Some("a sequence") => ("list_type", "Input should be a valid list"),
            Some("a map") => ("dict_type", "Input should be a valid dictionary"),
            _ if source != "body" && message == "invalid digit found in string" => (
                "int_parsing",
                "Input should be a valid integer, unable to parse string as an integer",
            ),
            _ => ("value_error", "Value does not match the field type"),
        }
    };
    RequestError::one(StatusCode::UNPROCESSABLE_ENTITY, loc, kind, msg)
}

fn quoted_field<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.strip_prefix(prefix)?.split_once('`').map(|(key, _)| key)
}

fn json_location(data: &[u8], err: &serde_json::Error) -> usize {
    // Serde reports a 1-based byte column within a line. FastAPI reports a
    // 0-based character offset into the entire body. EOF is past the final byte.
    let start = data
        .split_inclusive(|b| *b == b'\n')
        .take(err.line().saturating_sub(1))
        .map(<[u8]>::len)
        .sum::<usize>();
    let byte = if err.is_eof() {
        data.len()
    } else {
        (start + err.column().saturating_sub(1)).min(data.len())
    };
    data[..byte].iter().filter(|b| (**b & 0xc0) != 0x80).count()
}

fn invalid_json(data: &[u8], err: &serde_json::Error) -> RequestError {
    RequestError::one(
        StatusCode::UNPROCESSABLE_ENTITY,
        vec!["body".into(), Location::Index(json_location(data, err))],
        "json_invalid",
        "JSON decode error",
    )
}

fn decode_json<T: DeserializeOwned>(data: &[u8]) -> Result<T, RequestError> {
    let mut decoder = serde_json::Deserializer::from_slice(data);
    match serde_path_to_error::deserialize(json_objects::Objects(&mut decoder)) {
        Ok(value) => {
            decoder.end().map_err(|e| invalid_json(data, &e))?;
            Ok(value)
        }
        Err(err) if err.inner().is_data() => {
            // A model can reject a field before the parser reaches a malformed
            // tail. FastAPI checks JSON syntax first. Recheck only on this cold path.
            if let Err(syntax) = serde_json::from_slice::<serde::de::IgnoredAny>(data) {
                return Err(invalid_json(data, &syntax));
            }
            Err(serde_issue("body", &err))
        }
        Err(err) => Err(invalid_json(data, err.inner())),
    }
}

async fn read_json<T: DeserializeOwned, S: Send + Sync>(
    req: Request,
    state: &S,
) -> Result<Option<T>, RequestError> {
    let json = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse::<mime::Mime>().ok())
        .is_some_and(|m| {
            m.type_() == mime::APPLICATION
                && (m.subtype() == mime::JSON || m.suffix() == Some(mime::JSON))
        });
    let bytes = bytes::Bytes::from_request(req, state)
        .await
        .map_err(|e| RequestError::transport(e.status()))?;
    if bytes.is_empty() {
        return Ok(None);
    }
    if !json {
        return Err(RequestError::transport(StatusCode::UNSUPPORTED_MEDIA_TYPE));
    }
    decode_json(&bytes).map(Some)
}

fn validate<T: Validate>(value: T, source: &str) -> Result<T, RequestError> {
    value.validate().map_err(|errors| {
        let mut detail = Vec::new();
        collect_issues(errors, &mut vec![source.into()], &mut detail);
        RequestError {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            detail,
        }
    })?;
    Ok(value)
}

fn public_rule(
    err: &validator::ValidationError,
) -> (String, String, Option<BTreeMap<String, Value>>) {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let value = err.params.get("value");
    if err.code == "range"
        && let Some(value) = value
    {
        // Preserve integer precision when comparing u64/i64 constraints.
        let integer = |v: &Value| {
            v.as_i64()
                .map(i128::from)
                .or_else(|| v.as_u64().map(i128::from))
        };
        for (key, kind, label, ctx) in [
            (
                "min",
                "greater_than_equal",
                "greater than or equal to",
                "ge",
            ),
            ("max", "less_than_equal", "less than or equal to", "le"),
            ("exclusive_min", "greater_than", "greater than", "gt"),
            ("exclusive_max", "less_than", "less than", "lt"),
        ] {
            let Some(bound) = err.params.get(key) else {
                continue;
            };
            let ord = match (integer(value), integer(bound)) {
                (Some(x), Some(y)) => Some(x.cmp(&y)),
                _ => value
                    .as_f64()
                    .zip(bound.as_f64())
                    .and_then(|(x, y)| x.partial_cmp(&y)),
            };
            if matches!(
                (key, ord),
                ("min", Some(Less))
                    | ("max", Some(Greater))
                    | ("exclusive_min", Some(Less | Equal))
                    | ("exclusive_max", Some(Greater | Equal))
            ) {
                return (
                    kind.into(),
                    format!("Input should be {label} {bound}"),
                    Some(BTreeMap::from([(ctx.to_owned(), bound.clone())])),
                );
            }
        }
    }
    if err.code == "length"
        && let Some(s) = value.and_then(Value::as_str)
    {
        let len = s.chars().count() as u64;
        for (key, short) in [
            ("min", true),
            ("max", false),
            (
                "equal",
                len < err.params.get("equal").and_then(Value::as_u64).unwrap_or(0),
            ),
        ] {
            let Some(n) = err.params.get(key).and_then(Value::as_u64) else {
                continue;
            };
            if (short && len < n) || (!short && len > n) {
                let (code, relation, ctx) = if short {
                    ("string_too_short", "at least", "min_length")
                } else {
                    ("string_too_long", "at most", "max_length")
                };
                return (
                    code.into(),
                    format!(
                        "String should have {relation} {n} character{}",
                        if n == 1 { "" } else { "s" }
                    ),
                    Some(BTreeMap::from([(ctx.to_owned(), Value::from(n))])),
                );
            }
        }
    }
    let msg = match err.code.as_ref() {
        "email" => "Invalid email address".into(),
        "url" => "Invalid URL".into(),
        code => format!("Failed validation: {code}"),
    };
    (err.code.to_string(), msg, None)
}

fn collect_issues(errors: ValidationErrors, path: &mut Vec<Location>, out: &mut Vec<Issue>) {
    let mut fields: Vec<_> = errors.into_errors().into_iter().collect();
    fields.sort_by(|a, b| a.0.cmp(&b.0));
    for (field, kind) in fields {
        // Validate uses a private sentinel as the field name for a root collection.
        let collection_root =
            field == "_tmp_validator" && matches!(&kind, ValidationErrorsKind::List(_));
        if !collection_root {
            path.push(field.as_ref().into());
        }
        match kind {
            ValidationErrorsKind::Field(errors) => {
                for err in errors {
                    let (kind, msg, ctx) = public_rule(&err);
                    out.push(Issue {
                        loc: path.clone(),
                        msg: err.message.map(|s| s.into_owned()).unwrap_or(msg),
                        kind,
                        ctx,
                    });
                }
            }
            ValidationErrorsKind::Struct(errors) => collect_issues(*errors, path, out),
            ValidationErrorsKind::List(list) => {
                for (index, errors) in list {
                    path.push(Location::Index(index));
                    collect_issues(*errors, path, out);
                    path.pop();
                }
            }
        }
        if !collection_root {
            path.pop();
        }
    }
}

macro_rules! model {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, Default)]
        pub struct $name<T>(pub T);
        impl<T> Deref for $name<T> {
            type Target = T;
            fn deref(&self) -> &T {
                &self.0
            }
        }
    };
}
model!(
    Json,
    "A JSON request or response. Deserializes inputs without running custom validation rules."
);
model!(
    ValidatedJson,
    "Runs the model's validator rules on requests or responses. Invalid output returns a generic 500."
);
model!(
    Form,
    "A URL-encoded form. Repeated keys can be deserialized into a vector."
);
model!(ValidatedForm, "A URL-encoded form with model validation.");
model!(
    Query,
    "Named query parameters, including repeated keys for vector fields."
);
model!(
    ValidatedQuery,
    "Named query parameters with model validation."
);
model!(Path, "A scalar, tuple, or struct of named path parameters.");
model!(ValidatedPath, "Path parameters with model validation.");
model!(
    Header,
    "Headers as a named struct. Use lowercase wire names, e.g. #[serde(rename = \"x-request-id\")]."
);
model!(
    ValidatedHeader,
    "Headers as a named struct with model validation."
);
model!(
    Cookie,
    "Request cookies as a named struct. Values are not URL-decoded."
);
model!(
    ValidatedCookie,
    "Request cookies as a named struct with model validation."
);

#[derive(Clone, Copy)]
pub(crate) struct JsonFailure;

fn invalid_response() -> Response {
    let mut response = (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!({"detail":"Internal server error"})),
    )
        .into_response();
    response.extensions_mut().insert(JsonFailure);
    response
}

fn json_response<T: Serialize>(value: T) -> Response {
    let response = axum::Json(value).into_response();
    // User-supplied serializers can include private values in their errors.
    if response.status().is_server_error() {
        invalid_response()
    } else {
        response
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        json_response(self.0)
    }
}
impl<T: JsonSchema> ApiOutput for Json<T> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        op.json_response::<T>(schemas);
    }
}

impl<T: Serialize + Validate> IntoResponse for ValidatedJson<T> {
    fn into_response(self) -> Response {
        if self.0.validate().is_err() {
            return invalid_response();
        }
        json_response(self.0)
    }
}
impl<T: JsonSchema + Validate> ApiOutput for ValidatedJson<T> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        op.json_response::<T>(schemas);
        op.response(500, "Response validation or serialization failed", "application/json",
            serde_json::json!({"type":"object","required":["detail"],"properties":{"detail":{"type":"string"}}}));
    }
}
impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Json<T> {
    type Rejection = RequestError;
    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        read_json(req, state)
            .await?
            .map(Self)
            .ok_or_else(|| RequestError::invalid("body", "missing", "Field required"))
    }
}

fn decode<T: DeserializeOwned>(source: &str, bytes: &[u8]) -> Result<T, RequestError> {
    serde_path_to_error::deserialize(serde_html_form::Deserializer::from_bytes(bytes))
        .map_err(|e| serde_issue(source, &e))
}

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Form<T> {
    type Rejection = RequestError;
    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        #[cfg(feature = "multipart")]
        if uploads::is_multipart(req.headers()) {
            let (text, _) = uploads::read(req, state, &[]).await?;
            return decode("body", text.as_bytes()).map(Self);
        }
        // A form always describes a request body. A query string belongs to Query<T>,
        // including on GET, where axum's RawForm would read from the URL instead.
        let urlencoded = req.headers().get(header::CONTENT_TYPE).map(|header| {
            header
                .to_str()
                .ok()
                .and_then(|value| value.parse::<mime::Mime>().ok())
                .is_some_and(|m| m.essence_str() == mime::APPLICATION_WWW_FORM_URLENCODED.as_ref())
        });
        if urlencoded == Some(false) {
            return Err(RequestError::transport(StatusCode::UNSUPPORTED_MEDIA_TYPE));
        }
        let bytes = bytes::Bytes::from_request(req, state)
            .await
            .map_err(|e| RequestError::transport(e.status()))?;
        if urlencoded.is_none() && !bytes.is_empty() {
            return Err(RequestError::transport(StatusCode::UNSUPPORTED_MEDIA_TYPE));
        }
        decode("body", &bytes).map(Self)
    }
}

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Query<T> {
    type Rejection = RequestError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        decode("query", parts.uri.query().unwrap_or_default().as_bytes()).map(Self)
    }
}
impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Path<T> {
    type Rejection = RequestError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match axum::extract::Path::<T>::from_request_parts(parts, state).await {
            Ok(path) => Ok(Self(path.0)),
            Err(err) if err.status().is_server_error() => Err(RequestError::one(
                StatusCode::INTERNAL_SERVER_ERROR,
                vec!["path".into()],
                "path_configuration",
                "Invalid path parameter configuration",
            )),
            Err(err) => {
                let mut loc = vec!["path".into()];
                if let PathRejection::FailedToDeserializePathParams(err) = err {
                    match err.into_kind() {
                        ErrorKind::ParseErrorAtKey { key, .. }
                        | ErrorKind::InvalidUtf8InPathParam { key }
                        | ErrorKind::DeserializeError { key, .. } => loc.push(Location::Name(key)),
                        kind @ (ErrorKind::ParseErrorAtIndex { .. }
                        | ErrorKind::ParseError { .. }) => {
                            let i = if let ErrorKind::ParseErrorAtIndex { index, .. } = kind {
                                index
                            } else {
                                0
                            };
                            if let Ok(raw) = RawPathParams::from_request_parts(parts, state).await
                                && let Some((name, _)) = raw.iter().nth(i)
                            {
                                loc.push(name.into());
                            }
                        }
                        _ => {}
                    }
                }
                Err(RequestError::one(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    loc,
                    "path_value",
                    "Invalid path parameter",
                ))
            }
        }
    }
}

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Header<T> {
    type Rejection = RequestError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let mut pairs = form_urlencoded::Serializer::new(String::new());
        for (key, value) in &parts.headers {
            if let Ok(s) = value.to_str() {
                pairs.append_pair(key.as_str(), s);
            }
        }
        decode("header", pairs.finish().as_bytes()).map(Self)
    }
}

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Cookie<T> {
    type Rejection = RequestError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let mut pairs = form_urlencoded::Serializer::new(String::new());
        for line in parts.headers.get_all(header::COOKIE) {
            let line = line.to_str().map_err(|_| {
                RequestError::invalid("cookie", "cookie_invalid", "Invalid cookie header")
            })?;
            for cookie in cookie::Cookie::split_parse(line) {
                let c = cookie.map_err(|_| {
                    RequestError::invalid("cookie", "cookie_invalid", "Invalid cookie header")
                })?;
                pairs.append_pair(c.name(), c.value_trimmed());
            }
        }
        decode("cookie", pairs.finish().as_bytes()).map(Self)
    }
}

macro_rules! validated {
    (parts: $wrapper:ident, $base:ident, $source:literal) => {
        impl<S: Send + Sync, T: DeserializeOwned + Validate + Send> FromRequestParts<S>
            for $wrapper<T>
        {
            type Rejection = RequestError;
            async fn from_request_parts(
                parts: &mut Parts,
                state: &S,
            ) -> Result<Self, Self::Rejection> {
                let $base(value) = $base::from_request_parts(parts, state).await?;
                validate(value, $source).map(Self)
            }
        }
    };
    (body: $wrapper:ident, $base:ident) => {
        impl<S: Send + Sync, T: DeserializeOwned + Validate + Send> FromRequest<S> for $wrapper<T> {
            type Rejection = RequestError;
            async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
                let $base(value) = $base::from_request(req, state).await?;
                validate(value, "body").map(Self)
            }
        }
    };
}
validated!(parts: ValidatedQuery, Query, "query");
validated!(parts: ValidatedPath, Path, "path");
validated!(parts: ValidatedHeader, Header, "header");
validated!(parts: ValidatedCookie, Cookie, "cookie");
validated!(body: ValidatedJson, Json);
validated!(body: ValidatedForm, Form);

macro_rules! input_docs {
    (body: $method:ident; $($wrapper:ident),+) => { $(
        impl<T: JsonSchema> ApiInput for $wrapper<T> {
            fn describe_input(_: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
                op.$method::<T>(schemas);
                op.validation_error();
                op.json_error::<RequestError>(413, "Request body too large", schemas);
                op.json_error::<RequestError>(415, "Unsupported media type", schemas);
            }
        }
    )+ };
    (params: $loc:literal; $($wrapper:ident),+) => { $(
        impl<T: JsonSchema> ApiInput for $wrapper<T> {
            fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
                op.parameters::<T>($loc, name, schemas);
                op.validation_error();
            }
        }
    )+ };
}
input_docs!(body: json_body; Json, ValidatedJson);
input_docs!(body: form_body; Form, ValidatedForm);
input_docs!(params: "path"; Path, ValidatedPath);
input_docs!(params: "query"; Query, ValidatedQuery);
input_docs!(params: "header"; Header, ValidatedHeader);
input_docs!(params: "cookie"; Cookie, ValidatedCookie);

impl<S: Send + Sync, T: DeserializeOwned> axum::extract::OptionalFromRequest<S> for Json<T> {
    type Rejection = RequestError;
    async fn from_request(req: Request, state: &S) -> Result<Option<Self>, RequestError> {
        Ok(read_json::<Option<T>, S>(req, state)
            .await?
            .flatten()
            .map(Self))
    }
}

impl<S: Send + Sync, T: DeserializeOwned + Validate> axum::extract::OptionalFromRequest<S>
    for ValidatedJson<T>
{
    type Rejection = RequestError;
    async fn from_request(req: Request, state: &S) -> Result<Option<Self>, RequestError> {
        <Json<T> as axum::extract::OptionalFromRequest<S>>::from_request(req, state)
            .await?
            .map(|Json(value)| validate(value, "body").map(Self))
            .transpose()
    }
}

/// A partial-update field. Use `#[serde(default, skip_serializing_if = "PatchField::is_missing")]`
/// to distinguish an omitted key from an explicit JSON null.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PatchField<T> {
    #[default]
    Missing,
    Null,
    Value(T),
}
impl<T> PatchField<T> {
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// Apply a partial update to a nullable field.
    pub fn apply(self, target: &mut Option<T>) {
        match self {
            Self::Missing => {}
            Self::Null => *target = None,
            Self::Value(value) => *target = Some(value),
        }
    }
}
impl<'de, T: serde::Deserialize<'de>> serde::Deserialize<'de> for PatchField<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<T>::deserialize(deserializer).map(|value| value.map_or(Self::Null, Self::Value))
    }
}
impl<T: Serialize> Serialize for PatchField<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Missing | Self::Null => serializer.serialize_none(),
            Self::Value(value) => value.serialize(serializer),
        }
    }
}
impl<T: JsonSchema> JsonSchema for PatchField<T> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> std::borrow::Cow<'static, str> {
        Option::<T>::schema_name()
    }
    fn schema_id() -> std::borrow::Cow<'static, str> {
        Option::<T>::schema_id()
    }
    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        Option::<T>::json_schema(generator)
    }
}
impl<T: Validate> Validate for PatchField<T> {
    fn validate(&self) -> Result<(), ValidationErrors> {
        match self {
            Self::Value(value) => value.validate(),
            Self::Missing | Self::Null => Ok(()),
        }
    }
}

#[cfg(feature = "model-types")]
/// Common wire types with Serde parsing and OpenAPI formats. Enable the
/// `model-types` feature, or enable Schemars' individual integrations directly.
pub mod model_types {
    pub use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
    pub use url::Url;
    pub use uuid::Uuid;
}
