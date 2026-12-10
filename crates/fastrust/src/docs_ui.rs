//! Offline documentation with paths relative to the mount point.
use axum::{
    Router,
    http::{HeaderName, header},
    response::{Html, IntoResponse},
    routing::get,
};
use bytes::Bytes;
use serde_json::{Map, Value};

pub(crate) const SWAGGER_ASSETS: &[&str] = &[
    "/_fastrust/swagger-init.js",
    "/_fastrust/oauth2-redirect.html",
    "/_fastrust/oauth2-redirect.js",
    "/_fastrust/swagger-ui.css",
    "/_fastrust/swagger-ui-bundle.js",
];
pub(crate) const REDOC_ASSET: &str = "/_fastrust/redoc.standalone.js";

const SWAGGER_INIT: &str = r##"const config=document.getElementById("swagger-ui").dataset;const settings=JSON.parse(document.getElementById("swagger-options").textContent);SwaggerUIBundle({deepLinking:true,...settings,url:config.schema,dom_id:"#swagger-ui",oauth2RedirectUrl:new URL(config.oauth,document.baseURI).href,validatorUrl:null,queryConfigEnabled:false});"##;

// Paths have been validated as static, unreserved URL characters. Build relative
// links so an external proxy prefix need not be known to the application.
fn relative(from: &str, to: &str) -> String {
    let depth = from[1..].bytes().filter(|&b| b == b'/').count();
    let prefix = if depth == 0 {
        "./".into()
    } else {
        "../".repeat(depth)
    };
    format!("{prefix}{}", &to[1..])
}

fn swagger_page(url: &str, schema: &str, parameters: &Map<String, Value>) -> String {
    // This is an inert JSON script element, not executable code. Escaping the
    // opening angle bracket prevents an option value from ending the element.
    let options = serde_json::to_string(parameters)
        .expect("serialize Swagger UI options")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    let assets = relative(url, "/_fastrust");
    let schema = relative(url, schema);
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>API documentation · Swagger UI</title><link rel="stylesheet" href="{assets}/swagger-ui.css"></head>
<body><div id="swagger-ui" data-schema="{schema}" data-oauth="{assets}/oauth2-redirect.html"></div>
<script type="application/json" id="swagger-options">{options}</script><script src="{assets}/swagger-ui-bundle.js"></script><script src="{assets}/swagger-init.js"></script></body></html>"#
    )
}

fn redoc_page(url: &str, schema: &str) -> String {
    let bundle = relative(url, "/_fastrust/redoc.standalone.js");
    let schema = relative(url, schema);
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>API reference · ReDoc</title><style>body {{margin:0}}</style></head>
<body><redoc spec-url="{schema}" disable-google-font></redoc><script src="{bundle}"></script></body></html>"#
    )
}

fn compressed(media_type: &'static str, body: &'static [u8]) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, media_type),
            (header::CONTENT_ENCODING, "gzip"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
            (HeaderName::from_static("x-content-type-options"), "nosniff"),
        ],
        body,
    )
}

fn page(router: Router, path: &str, html: String) -> Router {
    let bytes = Bytes::from(html);
    router.route(
        path,
        get(move || {
            let page = Html(bytes.clone());
            async move { page }
        }),
    )
}

pub(crate) fn attach(
    mut router: Router,
    openapi: &str,
    swagger: Option<&str>,
    redoc: Option<&str>,
    parameters: &Map<String, Value>,
) -> Router {
    if let Some(path) = swagger {
        router = page(router, path, swagger_page(path, openapi, parameters))
            .route(
                "/_fastrust/swagger-init.js",
                get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], SWAGGER_INIT) }),
            )
            .route(
                "/_fastrust/oauth2-redirect.html",
                get(|| async { Html(include_str!("../assets/oauth2-redirect.html")) }),
            )
            .route(
                "/_fastrust/oauth2-redirect.js",
                get(|| async {
                    compressed(
                        "text/javascript",
                        include_bytes!("../assets/oauth2-redirect.js.gz"),
                    )
                }),
            )
            .route(
                "/_fastrust/swagger-ui.css",
                get(|| async {
                    compressed("text/css", include_bytes!("../assets/swagger-ui.css.gz"))
                }),
            )
            .route(
                "/_fastrust/swagger-ui-bundle.js",
                get(|| async {
                    compressed(
                        "text/javascript",
                        include_bytes!("../assets/swagger-ui-bundle.js.gz"),
                    )
                }),
            );
    }
    if let Some(path) = redoc {
        router = page(router, path, redoc_page(path, openapi)).route(
            "/_fastrust/redoc.standalone.js",
            get(|| async {
                compressed(
                    "text/javascript",
                    include_bytes!("../assets/redoc.standalone.js.gz"),
                )
            }),
        );
    }
    router
}
