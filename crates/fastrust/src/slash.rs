//! Slash normalization on the fallback path only. Registering synthetic routes
//! would let a static redirect shadow a real dynamic handler.
use std::{collections::HashSet, sync::Arc};

use axum::{
    Router,
    extract::OriginalUri,
    http::{HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};

fn toggle(path: &str) -> String {
    path.strip_suffix('/')
        .map_or_else(|| format!("{path}/"), str::to_owned)
}

pub(crate) fn with_redirects(router: Router, paths: HashSet<String>) -> Router {
    let mut matcher = matchit::Router::new();
    for path in paths {
        matcher
            .insert(path, ())
            .expect("axum already checked these route patterns");
    }
    let matcher = Arc::new(matcher);
    router.fallback(move |uri: Uri, OriginalUri(original): OriginalUri| {
        let matcher = Arc::clone(&matcher);
        async move { redirect_if_known(&matcher, &uri, &original) }
    })
}

fn redirect_if_known(matcher: &matchit::Router<()>, uri: &Uri, original: &Uri) -> Response {
    // Never trust Host, forwarded headers, or a request target that a browser
    // could interpret as a scheme-relative URL. Preserve an outer axum mount.
    let local = uri.path();
    let full = original.path();
    if local == "/"
        || !full.starts_with('/')
        || full.starts_with("//")
        || full.contains('\\')
        || matcher.at(&toggle(local)).is_err()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut location = toggle(full);
    if let Some(query) = original.query() {
        location.push('?');
        location.push_str(query);
    }
    let Ok(location) = HeaderValue::from_str(&location) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        StatusCode::TEMPORARY_REDIRECT,
        [(header::LOCATION, location)],
    )
        .into_response()
}
