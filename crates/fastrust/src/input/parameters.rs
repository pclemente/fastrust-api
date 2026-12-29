//! Extract parameters from request parts without consuming the body.

use axum::{
    extract::{FromRequestParts, RawPathParams, path::ErrorKind, rejection::PathRejection},
    http::{StatusCode, header, request::Parts},
};
use serde::de::DeserializeOwned;

use super::{Cookie, Header, Location, Path, Query, RequestError, decode};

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
                loc.extend(rejected_capture(err, parts, state).await);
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

async fn rejected_capture<S: Send + Sync>(
    err: PathRejection,
    parts: &mut Parts,
    state: &S,
) -> Option<Location> {
    let PathRejection::FailedToDeserializePathParams(err) = err else {
        return None;
    };
    let index = match err.into_kind() {
        ErrorKind::ParseErrorAtKey { key, .. }
        | ErrorKind::InvalidUtf8InPathParam { key }
        | ErrorKind::DeserializeError { key, .. } => return Some(Location::Name(key)),
        ErrorKind::ParseErrorAtIndex { index, .. } => Some(index),
        ErrorKind::ParseError { .. } | ErrorKind::Message(_) => None,
        _ => return None,
    };
    let raw = RawPathParams::from_request_parts(parts, state).await.ok()?;
    let mut captures = raw.iter();
    if let Some(index) = index {
        return captures.nth(index).map(|(key, _)| key.into());
    }
    // An unknown enum variant can arrive as a message with no key or index.
    // A single capture is unambiguous. Never infer a name from the error text.
    let (key, _) = captures.next()?;
    captures.next().is_none().then(|| key.into())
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
